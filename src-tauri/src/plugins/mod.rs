pub mod builtin_skills;

use crate::agent::permissions::redact_secrets;
use crate::database::Database;
use crate::error::{AppError, AppResult};
use crate::tools::registry::ToolDefinition;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    Tool,
    Skill,
    Hybrid,
}

impl Default for PluginKind {
    fn default() -> Self {
        Self::Skill
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginToolManifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub mutating: bool,
    #[serde(default = "default_params_schema")]
    pub parameters: Value,
    #[serde(default)]
    pub cli_command: Option<String>,
    #[serde(default)]
    pub cli_args: Vec<String>,
}

fn default_params_schema() -> Value {
    json!({
        "type": "object",
        "properties": {},
        "required": []
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub kind: PluginKind,
    #[serde(default)]
    pub mcp_server: Option<McpServerConfig>,
    #[serde(default)]
    pub tools: Vec<PluginToolManifest>,
    #[serde(default)]
    pub skills: Vec<String>,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadedSkillDoc {
    pub file_name: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPlugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: Option<String>,
    pub kind: PluginKind,
    pub scope: String,        // "global" | "workspace"
    pub install_path: String,
    pub enabled_global: bool,
    pub enabled_project: Option<bool>,
    pub effective_enabled: bool,
    pub mcp_server: Option<McpServerConfig>,
    pub tools: Vec<PluginToolManifest>,
    pub skill_docs: Vec<LoadedSkillDoc>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ActivePluginTool {
    pub plugin_id: String,
    pub plugin_dir: PathBuf,
    pub mcp_server: Option<McpServerConfig>,
    pub manifest: PluginToolManifest,
    pub definition: ToolDefinition,
}

pub fn global_plugins_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("fi-code")
        .join("plugins")
}

pub fn workspace_plugins_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join(".ficode").join("plugins")
}

fn validate_plugin_id(id: &str) -> AppResult<()> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err(AppError::Validation(format!(
            "Invalid plugin id '{id}'. Use 1-64 alphanumeric, '-', or '_' characters."
        )));
    }
    Ok(())
}

pub fn discover_plugins(
    db: &Database,
    workspace_root: Option<&Path>,
    project_id: Option<&str>,
) -> AppResult<Vec<DiscoveredPlugin>> {
    let states = db.list_plugin_states().unwrap_or_default();
    let mut results = builtin_skills::load_builtin_skills(&states, project_id);

    let mut roots: Vec<(String, PathBuf)> = vec![("global".to_string(), global_plugins_dir())];
    if let Some(ws) = workspace_root {
        roots.push(("workspace".to_string(), workspace_plugins_dir(ws)));
    }

    for (scope_kind, dir) in roots {
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            if let Some(plugin) = load_single_plugin(&p, &scope_kind, &states, project_id) {
                results.push(plugin);
            }
        }
    }

    results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(results)
}

fn load_single_plugin(
    plugin_dir: &Path,
    scope_kind: &str,
    states: &[crate::database::PluginStateRecord],
    project_id: Option<&str>,
) -> Option<DiscoveredPlugin> {
    let manifest_path = plugin_dir.join("plugin.json");
    if !manifest_path.is_file() {
        return None;
    }

    let install_path = plugin_dir.to_string_lossy().to_string();
    let raw = match std::fs::read_to_string(&manifest_path) {
        Ok(s) => s,
        Err(e) => {
            return Some(DiscoveredPlugin {
                id: plugin_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("invalid")
                    .to_string(),
                name: "Invalid Plugin".to_string(),
                version: "0.0.0".to_string(),
                description: String::new(),
                author: None,
                kind: PluginKind::Skill,
                scope: scope_kind.to_string(),
                install_path,
                enabled_global: false,
                enabled_project: None,
                effective_enabled: false,
                mcp_server: None,
                tools: vec![],
                skill_docs: vec![],
                error: Some(format!("Failed reading plugin.json: {e}")),
            });
        }
    };

    let manifest: PluginManifest = match serde_json::from_str(&raw) {
        Ok(m) => m,
        Err(e) => {
            return Some(DiscoveredPlugin {
                id: plugin_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("invalid")
                    .to_string(),
                name: "Malformed plugin.json".to_string(),
                version: "0.0.0".to_string(),
                description: String::new(),
                author: None,
                kind: PluginKind::Skill,
                scope: scope_kind.to_string(),
                install_path,
                enabled_global: false,
                enabled_project: None,
                effective_enabled: false,
                mcp_server: None,
                tools: vec![],
                skill_docs: vec![],
                error: Some(format!("Invalid plugin.json: {e}")),
            });
        }
    };

    // Load skill / rule markdown documents safely inside plugin_dir
    let mut skill_files = manifest.skills.clone();
    if skill_files.is_empty() {
        for default_name in ["SKILL.md", "rules.md", "RULES.md"] {
            if plugin_dir.join(default_name).is_file() {
                skill_files.push(default_name.to_string());
            }
        }
    }

    let mut skill_docs = Vec::new();
    let dir_canon = plugin_dir.canonicalize().unwrap_or_else(|_| plugin_dir.to_path_buf());
    for rel in skill_files {
        let candidate = dir_canon.join(&rel);
        if let Ok(canon) = candidate.canonicalize() {
            if canon.starts_with(&dir_canon) && canon.is_file() {
                if let Ok(content) = std::fs::read_to_string(&canon) {
                    skill_docs.push(LoadedSkillDoc {
                        file_name: rel,
                        content: content.chars().take(12_000).collect(),
                    });
                }
            }
        }
    }

    let enabled_global = states
        .iter()
        .find(|s| s.plugin_id == manifest.id && s.scope == "global")
        .map(|s| s.enabled)
        .unwrap_or(true);

    let enabled_project = project_id.and_then(|pid| {
        states
            .iter()
            .find(|s| s.plugin_id == manifest.id && s.scope == pid)
            .map(|s| s.enabled)
    });

    let effective_enabled = enabled_project.unwrap_or(enabled_global);

    Some(DiscoveredPlugin {
        id: manifest.id,
        name: manifest.name,
        version: manifest.version,
        description: manifest.description,
        author: manifest.author,
        kind: manifest.kind,
        scope: scope_kind.to_string(),
        install_path,
        enabled_global,
        enabled_project,
        effective_enabled,
        mcp_server: manifest.mcp_server,
        tools: manifest.tools,
        skill_docs,
        error: None,
    })
}

pub fn collect_active_plugin_tools(
    db: &Database,
    workspace_root: Option<&Path>,
    project_id: Option<&str>,
) -> Vec<ActivePluginTool> {
    let Ok(plugins) = discover_plugins(db, workspace_root, project_id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in plugins {
        if !p.effective_enabled || p.error.is_some() {
            continue;
        }
        let plugin_dir = PathBuf::from(&p.install_path);
        for t in p.tools {
            let required = t
                .parameters
                .get("required")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();

            let definition = ToolDefinition {
                name: t.name.clone(),
                category: format!("plugin:{}", p.id),
                description: if t.description.is_empty() {
                    format!("Plugin '{}' tool '{}'", p.name, t.name)
                } else {
                    format!("[Plugin: {}] {}", p.name, t.description)
                },
                mutating: t.mutating,
                parameters: t.parameters.clone(),
                required,
            };

            out.push(ActivePluginTool {
                plugin_id: p.id.clone(),
                plugin_dir: plugin_dir.clone(),
                mcp_server: p.mcp_server.clone(),
                manifest: t,
                definition,
            });
        }
    }
    out
}

pub fn collect_active_skill_prompts(
    db: &Database,
    workspace_root: Option<&Path>,
    project_id: Option<&str>,
) -> Vec<(String, String)> {
    let Ok(plugins) = discover_plugins(db, workspace_root, project_id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in plugins {
        if !p.effective_enabled || p.error.is_some() || p.skill_docs.is_empty() {
            continue;
        }
        let combined = p
            .skill_docs
            .iter()
            .map(|d| format!("### {} ({})\n{}", p.name, d.file_name, d.content))
            .collect::<Vec<_>>()
            .join("\n\n");
        out.push((p.name, combined));
    }
    out
}

pub fn install_plugin_from_folder(
    db: &Database,
    source_dir: &Path,
    scope: &str,
    workspace_root: Option<&Path>,
) -> AppResult<DiscoveredPlugin> {
    if !source_dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "Plugin source folder does not exist: {}",
            source_dir.display()
        )));
    }
    let manifest_path = source_dir.join("plugin.json");
    if !manifest_path.is_file() {
        return Err(AppError::Validation(
            "Plugin folder must contain a valid plugin.json manifest.".to_string(),
        ));
    }
    let raw = std::fs::read_to_string(&manifest_path)?;
    let manifest: PluginManifest = serde_json::from_str(&raw)
        .map_err(|e| AppError::Validation(format!("Invalid plugin.json: {e}")))?;
    validate_plugin_id(&manifest.id)?;

    let target_parent = match scope {
        "workspace" => {
            let ws = workspace_root.ok_or_else(|| {
                AppError::Validation("Open a workspace before installing a workspace-scoped plugin.".into())
            })?;
            workspace_plugins_dir(ws)
        }
        _ => global_plugins_dir(),
    };
    std::fs::create_dir_all(&target_parent)?;

    let dest = target_parent.join(&manifest.id);
    if dest.exists() {
        std::fs::remove_dir_all(&dest)?;
    }
    copy_dir_recursive(source_dir, &dest)?;

    let dest_str = dest.to_string_lossy().to_string();
    db.set_plugin_state(&manifest.id, "global", true, &dest_str)?;

    let all = discover_plugins(db, workspace_root, None)?;
    all.into_iter()
        .find(|p| p.id == manifest.id && p.install_path == dest_str)
        .ok_or_else(|| AppError::Other("Plugin installed but could not be reloaded.".into()))
}

pub fn uninstall_plugin(
    db: &Database,
    plugin_id: &str,
    install_path: &str,
) -> AppResult<()> {
    if install_path.starts_with("builtin://") || plugin_id.starts_with("builtin-") {
        return Err(AppError::Validation(
            "Built-in skills cannot be uninstalled; toggle them off instead.".to_string(),
        ));
    }
    validate_plugin_id(plugin_id)?;
    let path = PathBuf::from(install_path);
    if path.is_dir() && path.join("plugin.json").is_file() {
        std::fs::remove_dir_all(&path)?;
    }
    db.delete_plugin_states(plugin_id)?;
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == ".git" || name_str == "target" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Discovers tools from a plugin's MCP stdio server (`tools/list`) if configured.
pub async fn sync_mcp_plugin_tools(
    plugin_dir: &Path,
    server: &McpServerConfig,
) -> AppResult<Vec<PluginToolManifest>> {
    let mut cmd = Command::new(&server.command);
    cmd.args(&server.args)
        .current_dir(plugin_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (k, v) in &server.env {
        cmd.env(k, v);
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Other(format!("Failed to start MCP server '{}': {e}", server.command)))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| AppError::Other("MCP stdin unavailable".into()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Other("MCP stdout unavailable".into()))?;
    let mut reader = BufReader::new(stdout).lines();

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "fi-code", "version": "0.1.0" }
        }
    });
    stdin
        .write_all(format!("{}\n", init_req).as_bytes())
        .await?;
    let _ = read_jsonrpc_response(&mut reader, 1, Duration::from_secs(8)).await?;

    let notif = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    stdin.write_all(format!("{}\n", notif).as_bytes()).await?;

    let list_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });
    stdin
        .write_all(format!("{}\n", list_req).as_bytes())
        .await?;
    let list_resp = read_jsonrpc_response(&mut reader, 2, Duration::from_secs(8)).await?;
    let _ = child.kill().await;

    let tools_arr = list_resp
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(|t| t.as_array())
        .cloned()
        .unwrap_or_default();

    let mut tools = Vec::new();
    for item in tools_arr {
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let parameters = item
            .get("inputSchema")
            .cloned()
            .unwrap_or_else(default_params_schema);
        let mutating = item
            .get("annotations")
            .and_then(|a| a.get("readOnlyHint"))
            .and_then(|v| v.as_bool())
            .map(|ro| !ro)
            .unwrap_or(false);
        tools.push(PluginToolManifest {
            name: name.to_string(),
            description,
            mutating,
            parameters,
            cli_command: None,
            cli_args: vec![],
        });
    }

    Ok(tools)
}

/// Executes an active plugin tool via either CLI wrapper or MCP stdio JSON-RPC `tools/call`.
pub async fn execute_plugin_tool(
    tool: &ActivePluginTool,
    workspace_root: Option<&Path>,
    args: &Value,
) -> AppResult<Value> {
    if let Some(cli_cmd) = &tool.manifest.cli_command {
        return execute_cli_plugin_tool(tool, cli_cmd, workspace_root, args).await;
    }
    if let Some(server) = &tool.mcp_server {
        return execute_mcp_plugin_tool(tool, server, args).await;
    }
    Err(AppError::Validation(format!(
        "Plugin tool '{}' has neither cli_command nor mcp_server configured.",
        tool.manifest.name
    )))
}

async fn execute_cli_plugin_tool(
    tool: &ActivePluginTool,
    cli_cmd: &str,
    workspace_root: Option<&Path>,
    args: &Value,
) -> AppResult<Value> {
    let cwd = workspace_root.unwrap_or(&tool.plugin_dir);
    let mut cmd = Command::new(cli_cmd);
    let resolved_args: Vec<String> = tool
        .manifest
        .cli_args
        .iter()
        .map(|arg_tpl| interpolate_arg(arg_tpl, args))
        .collect();
    cmd.args(&resolved_args)
        .current_dir(cwd)
        .env("FICODE_PLUGIN_DIR", &tool.plugin_dir)
        .env("FICODE_TOOL_NAME", &tool.manifest.name)
        .env("FICODE_TOOL_ARGS", serde_json::to_string(args)?)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Other(format!("Failed running plugin CLI '{cli_cmd}': {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        let payload = serde_json::to_vec(args)?;
        let _ = stdin.write_all(&payload).await;
    }

    let output = tokio::time::timeout(Duration::from_secs(45), child.wait_with_output())
        .await
        .map_err(|_| AppError::Other(format!("Plugin tool '{}' timed out", tool.manifest.name)))??;

    let stdout = redact_secrets(&String::from_utf8_lossy(&output.stdout));
    let stderr = redact_secrets(&String::from_utf8_lossy(&output.stderr));

    if !output.status.success() {
        return Err(AppError::Other(format!(
            "Plugin tool '{}' exited with code {:?}: {}",
            tool.manifest.name,
            output.status.code(),
            if stderr.is_empty() { &stdout } else { &stderr }
        )));
    }

    if let Ok(parsed) = serde_json::from_str::<Value>(stdout.trim()) {
        return Ok(parsed);
    }

    Ok(json!({
        "plugin": tool.plugin_id,
        "tool": tool.manifest.name,
        "output": stdout,
        "stderr": stderr
    }))
}

async fn execute_mcp_plugin_tool(
    tool: &ActivePluginTool,
    server: &McpServerConfig,
    args: &Value,
) -> AppResult<Value> {
    let mut cmd = Command::new(&server.command);
    cmd.args(&server.args)
        .current_dir(&tool.plugin_dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (k, v) in &server.env {
        cmd.env(k, v);
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let mut child = cmd.spawn().map_err(|e| {
        AppError::Other(format!(
            "Failed spawning MCP server '{}' for plugin '{}': {e}",
            server.command, tool.plugin_id
        ))
    })?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| AppError::Other("MCP stdin unavailable".into()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Other("MCP stdout unavailable".into()))?;
    let mut reader = BufReader::new(stdout).lines();

    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "fi-code", "version": "0.1.0" }
        }
    });
    stdin
        .write_all(format!("{}\n", init_req).as_bytes())
        .await?;
    let _ = read_jsonrpc_response(&mut reader, 1, Duration::from_secs(10)).await?;

    let notif = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    stdin.write_all(format!("{}\n", notif).as_bytes()).await?;

    let call_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": tool.manifest.name,
            "arguments": args
        }
    });
    stdin
        .write_all(format!("{}\n", call_req).as_bytes())
        .await?;
    let call_resp = read_jsonrpc_response(&mut reader, 2, Duration::from_secs(30)).await?;
    let _ = child.kill().await;

    if let Some(err) = call_resp.get("error") {
        return Err(AppError::Other(format!("MCP tool error: {err}")));
    }

    let result = call_resp.get("result").cloned().unwrap_or(Value::Null);
    if result.get("isError").and_then(|v| v.as_bool()) == Some(true) {
        return Err(AppError::Other(format!("MCP tool returned error: {result}")));
    }
    Ok(result)
}

async fn read_jsonrpc_response(
    reader: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    expected_id: u64,
    timeout: Duration,
) -> AppResult<Value> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return Err(AppError::Other("Timed out waiting for MCP JSON-RPC response".into()));
        }
        let next = tokio::time::timeout(deadline - now, reader.next_line())
            .await
            .map_err(|_| AppError::Other("Timed out reading MCP response".into()))??;
        let Some(line) = next else {
            return Err(AppError::Other("MCP server closed stdout unexpectedly".into()));
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            if val.get("id").and_then(|v| v.as_u64()) == Some(expected_id) {
                return Ok(val);
            }
        }
    }
}

fn interpolate_arg(template: &str, args: &Value) -> String {
    let mut out = template.to_string();
    if let Some(map) = args.as_object() {
        for (k, v) in map {
            let placeholder = format!("{{{{{k}}}}}");
            if out.contains(&placeholder) {
                let rep = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                out = out.replace(&placeholder, &rep);
            }
        }
    }
    out
}
