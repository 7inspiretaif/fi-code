use crate::agent::checkpoints::snapshot_before_tool;
use crate::agent::permissions::{
    evaluate_plugin_tool_permission, evaluate_tool_permission, PermissionDecision,
};
use crate::ai::streaming::{ApprovalRequestEvent, ToolExecutionEvent};
use crate::config::{AgentMode, PermissionLevel};
use crate::database::{Database, TaskPlanRecord, TaskPlanStep, ToolLogRecord};
use crate::error::{AppError, AppResult};
use crate::plugins::{execute_plugin_tool, ActivePluginTool};
use crate::project::rag::tool_semantic_search_sync;
use crate::project::resolve_workspace_path;
use crate::tools::code_intelligence::{
    tool_analyze_errors, tool_detect_project_type, tool_find_references, tool_find_symbol,
    tool_get_project_structure, tool_inspect_dependencies,
};
use crate::tools::filesystem::{
    preview_tool_diff, tool_create_file, tool_delete_file, tool_edit_file, tool_list_files,
    tool_move_file, tool_read_file, tool_search_files, tool_search_in_files, tool_write_file,
};
use crate::tools::git::{
    tool_git_branch, tool_git_commit, tool_git_diff, tool_git_log, tool_git_status,
};
use crate::tools::pty::{tool_read_active_terminal, PtySessionManager};
use crate::tools::terminal::{
    tool_execute_command, tool_inspect_command_output, tool_run_build, tool_run_tests,
    LastCommandStore,
};
use crate::tools::web::{tool_fetch_webpage, tool_web_search};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub category: String,
    pub description: String,
    pub mutating: bool,
    pub parameters: Value,
    pub required: Vec<String>,
}

pub type ApprovalWaiterMap = Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>;

#[derive(Clone)]
pub struct ToolExecutionContext {
    pub workspace_root: Option<PathBuf>,
    pub conversation_id: String,
    pub mode: AgentMode,
    pub permission_level: PermissionLevel,
    pub web_browsing_enabled: bool,
    pub plugin_tools: Vec<ActivePluginTool>,
    pub db: Database,
    pub last_cmd_store: LastCommandStore,
    pub pty_manager: PtySessionManager,
    pub pending_approvals: ApprovalWaiterMap,
    pub active_checkpoint_id: Option<String>,
    pub app_handle: Option<AppHandle>,
}

pub struct ToolRegistry {
    tools: Vec<ToolDefinition>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: build_tool_definitions(),
        }
    }

    pub fn definitions_for_context(
        &self,
        mode: &AgentMode,
        has_workspace: bool,
        web_browsing_enabled: bool,
    ) -> Vec<&ToolDefinition> {
        self.tools
            .iter()
            .filter(|t| mode.allows_writes() || !t.mutating)
            .filter(|t| web_browsing_enabled || t.category != "web")
            .filter(|t| has_workspace || t.category == "web" || t.category == "planning")
            .collect()
    }

    pub fn ollama_tools_json_with_plugins(
        &self,
        mode: &AgentMode,
        has_workspace: bool,
        web_browsing_enabled: bool,
        plugin_tools: &[ActivePluginTool],
    ) -> Vec<Value> {
        let mut defs: Vec<&ToolDefinition> =
            self.definitions_for_context(mode, has_workspace, web_browsing_enabled);
        for pt in plugin_tools {
            if mode.allows_writes() || !pt.definition.mutating {
                if !defs.iter().any(|d| d.name == pt.definition.name) {
                    defs.push(&pt.definition);
                }
            }
        }
        defs.into_iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.parameters
                    }
                })
            })
            .collect()
    }

    pub fn ollama_tools_json(
        &self,
        mode: &AgentMode,
        has_workspace: bool,
        web_browsing_enabled: bool,
    ) -> Vec<Value> {
        self.ollama_tools_json_with_plugins(mode, has_workspace, web_browsing_enabled, &[])
    }

    pub fn fallback_prompt_catalog_with_plugins(
        &self,
        mode: &AgentMode,
        has_workspace: bool,
        web_browsing_enabled: bool,
        plugin_tools: &[ActivePluginTool],
    ) -> String {
        let mut defs: Vec<&ToolDefinition> =
            self.definitions_for_context(mode, has_workspace, web_browsing_enabled);
        for pt in plugin_tools {
            if mode.allows_writes() || !pt.definition.mutating {
                if !defs.iter().any(|d| d.name == pt.definition.name) {
                    defs.push(&pt.definition);
                }
            }
        }
        let mut out = String::from("### Available Tools\n");
        for t in defs {
            out.push_str(&format!(
                "- **{}** [{}]: {}\n  Parameters JSON Schema: {}\n",
                t.name,
                t.category,
                t.description,
                serde_json::to_string(&t.parameters).unwrap_or_default()
            ));
        }
        out
    }

    pub fn fallback_prompt_catalog(
        &self,
        mode: &AgentMode,
        has_workspace: bool,
        web_browsing_enabled: bool,
    ) -> String {
        self.fallback_prompt_catalog_with_plugins(mode, has_workspace, web_browsing_enabled, &[])
    }

    pub fn validate_call_with_plugins(
        &self,
        name: &str,
        args: &Value,
        plugin_tools: &[ActivePluginTool],
    ) -> AppResult<()> {
        let def = self
            .tools
            .iter()
            .find(|t| t.name == name)
            .or_else(|| plugin_tools.iter().find(|pt| pt.definition.name == name).map(|pt| &pt.definition))
            .ok_or_else(|| AppError::Validation(format!("Unknown tool '{name}'")))?;

        let obj = args.as_object().ok_or_else(|| {
            AppError::Validation(format!("Tool '{name}' arguments must be a JSON object"))
        })?;

        for req in &def.required {
            if !obj.contains_key(req) || obj.get(req).map(|v| v.is_null()).unwrap_or(true) {
                return Err(AppError::Validation(format!(
                    "Tool '{name}' missing required parameter '{req}'"
                )));
            }
        }
        Ok(())
    }

    pub fn validate_call(&self, name: &str, args: &Value) -> AppResult<()> {
        self.validate_call_with_plugins(name, args, &[])
    }

    pub async fn execute(
        &self,
        ctx: &ToolExecutionContext,
        tool_call_id: &str,
        tool_name: &str,
        args: &Value,
    ) -> AppResult<Value> {
        self.validate_call_with_plugins(tool_name, args, &ctx.plugin_tools)?;

        if !ctx.web_browsing_enabled && matches!(tool_name, "web_search" | "fetch_webpage") {
            return Err(AppError::PermissionDenied(
                "Web browsing is disabled in Settings.".to_string(),
            ));
        }

        // Check whether target file exists (for overwrite permission evaluation)
        let file_exists = ctx
            .workspace_root
            .as_deref()
            .and_then(|root| {
                args.get("path")
                    .and_then(|v| v.as_str())
                    .and_then(|p| resolve_workspace_path(root, p).ok())
            })
            .map(|p| p.exists())
            .unwrap_or(false);

        let diff_preview = ctx
            .workspace_root
            .as_deref()
            .and_then(|root| preview_tool_diff(root, tool_name, args));

        let is_builtin = self.tools.iter().any(|t| t.name == tool_name);
        let decision = if is_builtin {
            evaluate_tool_permission(
                tool_name,
                args,
                &ctx.mode,
                &ctx.permission_level,
                file_exists,
            )
        } else if let Some(pt) = ctx
            .plugin_tools
            .iter()
            .find(|p| p.definition.name == tool_name)
        {
            evaluate_plugin_tool_permission(
                tool_name,
                &pt.plugin_id,
                pt.definition.mutating,
                &ctx.mode,
                &ctx.permission_level,
            )
        } else {
            PermissionDecision::Deny {
                reason: format!("Unknown tool '{tool_name}'"),
            }
        };

        let approved_by = match decision {
            PermissionDecision::Deny { reason } => {
                self.emit_tool_event(
                    ctx,
                    tool_call_id,
                    tool_name,
                    args,
                    "denied",
                    Some(json!({ "error": reason })),
                    None,
                    diff_preview.clone(),
                );
                self.log_tool(
                    ctx,
                    tool_name,
                    args,
                    &json!({ "error": reason }),
                    false,
                    0,
                    "denied_by_mode",
                );
                return Err(AppError::PermissionDenied(reason));
            }
            PermissionDecision::RequireApproval { reason, risk_level } => {
                self.emit_tool_event(
                    ctx,
                    tool_call_id,
                    tool_name,
                    args,
                    "pending_approval",
                    None,
                    None,
                    diff_preview.clone(),
                );
                let approved = self
                    .request_user_approval(ctx, tool_name, &reason, &risk_level, args, diff_preview.clone())
                    .await?;
                if !approved {
                    let msg = format!("User denied permission to execute '{tool_name}'.");
                    self.emit_tool_event(
                        ctx,
                        tool_call_id,
                        tool_name,
                        args,
                        "denied",
                        Some(json!({ "error": msg })),
                        None,
                        diff_preview,
                    );
                    self.log_tool(
                        ctx,
                        tool_name,
                        args,
                        &json!({ "error": msg }),
                        false,
                        0,
                        "denied_by_user",
                    );
                    return Err(AppError::PermissionDenied(msg));
                }
                "user"
            }
            PermissionDecision::Allow => "policy",
        };

        self.emit_tool_event(
            ctx,
            tool_call_id,
            tool_name,
            args,
            "running",
            None,
            None,
            diff_preview.clone(),
        );

        let started = Instant::now();
        if let (Some(cp_id), Some(root)) = (
            ctx.active_checkpoint_id.as_deref(),
            ctx.workspace_root.as_deref(),
        ) {
            if matches!(
                tool_name,
                "write_file" | "create_file" | "edit_file" | "delete_file" | "move_file"
            ) {
                snapshot_before_tool(&ctx.db, cp_id, root, tool_name, args);
            }
        }
        let res = self.dispatch(ctx, tool_name, args).await;
        let duration_ms = started.elapsed().as_millis() as u64;

        match res {
            Ok(val) => {
                self.emit_tool_event(
                    ctx,
                    tool_call_id,
                    tool_name,
                    args,
                    "succeeded",
                    Some(val.clone()),
                    Some(duration_ms),
                    diff_preview,
                );
                self.log_tool(ctx, tool_name, args, &val, true, duration_ms as i64, approved_by);
                Ok(val)
            }
            Err(err) => {
                let err_val = json!({ "error": err.to_string() });
                self.emit_tool_event(
                    ctx,
                    tool_call_id,
                    tool_name,
                    args,
                    "failed",
                    Some(err_val.clone()),
                    Some(duration_ms),
                    diff_preview,
                );
                self.log_tool(ctx, tool_name, args, &err_val, false, duration_ms as i64, approved_by);
                Err(err)
            }
        }
    }

    async fn dispatch(&self, ctx: &ToolExecutionContext, name: &str, args: &Value) -> AppResult<Value> {
        let require_root = || -> AppResult<&std::path::Path> {
            ctx.workspace_root.as_deref().ok_or_else(|| {
                AppError::NotFound(
                    "No project workspace is currently open. Ask the user to open a workspace folder first."
                        .to_string(),
                )
            })
        };

        match name {
            // Web Browsing
            "web_search" => tool_web_search(args).await,
            "fetch_webpage" => tool_fetch_webpage(args).await,

            // Filesystem
            "list_files" => tool_list_files(require_root()?, args),
            "read_file" => tool_read_file(require_root()?, args),
            "write_file" => tool_write_file(require_root()?, args),
            "edit_file" => tool_edit_file(require_root()?, args),
            "create_file" => tool_create_file(require_root()?, args),
            "delete_file" => tool_delete_file(require_root()?, args),
            "search_files" => tool_search_files(require_root()?, args),
            "search_in_files" => tool_search_in_files(require_root()?, args),
            "move_file" => tool_move_file(require_root()?, args),

            // Terminal
            "execute_command" => tool_execute_command(require_root()?, args, &ctx.last_cmd_store).await,
            "run_build" => tool_run_build(require_root()?, args, &ctx.last_cmd_store).await,
            "run_tests" => tool_run_tests(require_root()?, args, &ctx.last_cmd_store).await,
            "inspect_command_output" => tool_inspect_command_output(args, &ctx.last_cmd_store).await,
            "read_active_terminal" => tool_read_active_terminal(&ctx.pty_manager, args),
            "semantic_search" => {
                let root = ctx
                    .workspace_root
                    .as_deref()
                    .ok_or_else(|| AppError::Validation("No active workspace".into()))?;
                tool_semantic_search_sync(&ctx.db, root, args)
            }

            // Code intelligence
            "get_project_structure" => tool_get_project_structure(require_root()?, args),
            "detect_project_type" => tool_detect_project_type(require_root()?),
            "inspect_dependencies" => tool_inspect_dependencies(require_root()?),
            "find_symbol" => tool_find_symbol(require_root()?, args),
            "find_references" => tool_find_references(require_root()?, args),
            "analyze_errors" => tool_analyze_errors(args, &ctx.last_cmd_store).await,

            // Git
            "git_status" => tool_git_status(require_root()?).await,
            "git_diff" => tool_git_diff(require_root()?, args).await,
            "git_log" => tool_git_log(require_root()?, args).await,
            "git_branch" => tool_git_branch(require_root()?, args).await,
            "git_commit" => tool_git_commit(require_root()?, args).await,

            // Planning
            "update_task_plan" => {
                let title = args
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Execution Plan")
                    .to_string();
                let steps_raw = args
                    .get("steps")
                    .and_then(|v| v.as_array())
                    .ok_or_else(|| AppError::Validation("update_task_plan requires 'steps' array".into()))?;
                let mut steps = Vec::new();
                for (i, s) in steps_raw.iter().enumerate() {
                    let st = s.get("title").and_then(|v| v.as_str()).unwrap_or("Step").to_string();
                    let status = s.get("status").and_then(|v| v.as_str()).unwrap_or("pending").to_string();
                    let detail = s.get("detail").and_then(|v| v.as_str()).map(|x| x.to_string());
                    steps.push(TaskPlanStep {
                        id: format!("step-{}", i + 1),
                        title: st,
                        status,
                        detail,
                    });
                }
                let plan = TaskPlanRecord {
                    id: ctx.conversation_id.clone(),
                    conversation_id: ctx.conversation_id.clone(),
                    title,
                    steps,
                    updated_at: Utc::now().to_rfc3339(),
                };
                ctx.db.upsert_task_plan(&plan)?;
                if let Some(app) = &ctx.app_handle {
                    let _ = app.emit("task_plan_updated", &plan);
                }
                Ok(json!({ "updated": true, "plan": plan }))
            }

            other => {
                if let Some(pt) = ctx.plugin_tools.iter().find(|p| p.definition.name == other) {
                    execute_plugin_tool(pt, ctx.workspace_root.as_deref(), args).await
                } else {
                    Err(AppError::Validation(format!("Unhandled tool '{other}'")))
                }
            }
        }
    }

    async fn request_user_approval(
        &self,
        ctx: &ToolExecutionContext,
        tool_name: &str,
        reason: &str,
        risk_level: &str,
        args: &Value,
        diff_preview: Option<String>,
    ) -> AppResult<bool> {
        let Some(app) = &ctx.app_handle else {
            return Ok(false);
        };
        let approval_id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel::<bool>();
        {
            let mut map = ctx
                .pending_approvals
                .lock()
                .map_err(|_| AppError::Other("Approval map lock poisoned".into()))?;
            map.insert(approval_id.clone(), tx);
        }

        let _ = app.emit(
            "approval_requested",
            ApprovalRequestEvent {
                approval_id: approval_id.clone(),
                conversation_id: ctx.conversation_id.clone(),
                tool_name: tool_name.to_string(),
                reason: reason.to_string(),
                risk_level: risk_level.to_string(),
                arguments: args.clone(),
                diff_preview,
            },
        );

        match rx.await {
            Ok(decision) => Ok(decision),
            Err(_) => Ok(false),
        }
    }

    fn emit_tool_event(
        &self,
        ctx: &ToolExecutionContext,
        tool_call_id: &str,
        tool_name: &str,
        args: &Value,
        status: &str,
        result: Option<Value>,
        duration_ms: Option<u64>,
        diff_preview: Option<String>,
    ) {
        if let Some(app) = &ctx.app_handle {
            let _ = app.emit(
                "tool_execution_event",
                ToolExecutionEvent {
                    conversation_id: ctx.conversation_id.clone(),
                    tool_call_id: tool_call_id.to_string(),
                    tool_name: tool_name.to_string(),
                    arguments: args.clone(),
                    status: status.to_string(),
                    result,
                    duration_ms,
                    diff_preview,
                },
            );
        }
    }

    fn log_tool(
        &self,
        ctx: &ToolExecutionContext,
        tool_name: &str,
        args: &Value,
        result: &Value,
        success: bool,
        duration_ms: i64,
        approved_by: &str,
    ) {
        let _ = ctx.db.add_tool_log(&ToolLogRecord {
            id: Uuid::new_v4().to_string(),
            conversation_id: ctx.conversation_id.clone(),
            message_id: None,
            tool_name: tool_name.to_string(),
            arguments_json: serde_json::to_string(args).unwrap_or_default(),
            result_json: serde_json::to_string(result).unwrap_or_default(),
            success,
            duration_ms,
            approved_by: approved_by.to_string(),
            created_at: Utc::now().to_rfc3339(),
        });
    }
}

fn def(
    name: &str,
    category: &str,
    description: &str,
    mutating: bool,
    properties: Value,
    required: Vec<&str>,
) -> ToolDefinition {
    ToolDefinition {
        name: name.to_string(),
        category: category.to_string(),
        description: description.to_string(),
        mutating,
        parameters: json!({
            "type": "object",
            "properties": properties,
            "required": required
        }),
        required: required.into_iter().map(String::from).collect(),
    }
}

fn build_tool_definitions() -> Vec<ToolDefinition> {
    vec![
        // Filesystem
        def(
            "list_files",
            "filesystem",
            "List directory tree inside the workspace (ignores .git, node_modules, target).",
            false,
            json!({
                "path": { "type": "string", "description": "Relative directory path (default '.')." },
                "max_depth": { "type": "integer", "description": "Max traversal depth (default 3)." }
            }),
            vec![],
        ),
        def(
            "read_file",
            "filesystem",
            "Read lines from a file in the workspace with line numbers.",
            false,
            json!({
                "path": { "type": "string", "description": "Relative file path." },
                "start_line": { "type": "integer", "description": "1-based start line (default 1)." },
                "end_line": { "type": "integer", "description": "1-based inclusive end line." }
            }),
            vec!["path"],
        ),
        def(
            "write_file",
            "filesystem",
            "Write full content to a file (creates parents or overwrites existing file).",
            true,
            json!({
                "path": { "type": "string", "description": "Relative file path." },
                "content": { "type": "string", "description": "Full file content to write." }
            }),
            vec!["path", "content"],
        ),
        def(
            "create_file",
            "filesystem",
            "Create a new file (fails if the file already exists).",
            true,
            json!({
                "path": { "type": "string", "description": "Relative file path." },
                "content": { "type": "string", "description": "Initial file content." }
            }),
            vec!["path"],
        ),
        def(
            "edit_file",
            "filesystem",
            "Apply targeted text replacement(s) to an existing file.",
            true,
            json!({
                "path": { "type": "string", "description": "Relative file path." },
                "old_text": { "type": "string", "description": "Exact existing snippet to replace." },
                "new_text": { "type": "string", "description": "Replacement text." },
                "replace_all": { "type": "boolean", "description": "Replace all occurrences if true." },
                "edits": {
                    "type": "array",
                    "description": "Optional list of {old_text, new_text} edits applied sequentially.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "old_text": { "type": "string" },
                            "new_text": { "type": "string" }
                        }
                    }
                }
            }),
            vec!["path"],
        ),
        def(
            "delete_file",
            "filesystem",
            "Delete a file or directory inside the workspace (requires user confirmation).",
            true,
            json!({
                "path": { "type": "string", "description": "Relative path to delete." }
            }),
            vec!["path"],
        ),
        def(
            "move_file",
            "filesystem",
            "Move or rename a file or directory inside the workspace.",
            true,
            json!({
                "from": { "type": "string", "description": "Source relative path." },
                "to": { "type": "string", "description": "Destination relative path." }
            }),
            vec!["from", "to"],
        ),
        def(
            "search_files",
            "filesystem",
            "Find files matching a glob or substring pattern in their relative path.",
            false,
            json!({
                "pattern": { "type": "string", "description": "Glob (e.g. '*.rs') or substring." },
                "path": { "type": "string", "description": "Base directory (default '.')." }
            }),
            vec!["pattern"],
        ),
        def(
            "search_in_files",
            "filesystem",
            "Search text or regex pattern inside workspace source files.",
            false,
            json!({
                "query": { "type": "string", "description": "Substring or regex to search for." },
                "path": { "type": "string", "description": "Base directory (default '.')." },
                "is_regex": { "type": "boolean", "description": "Treat query as regex." },
                "case_sensitive": { "type": "boolean", "description": "Case-sensitive match." }
            }),
            vec!["query"],
        ),

        // Terminal
        def(
            "execute_command",
            "terminal",
            "Execute a shell command in the workspace directory.",
            true,
            json!({
                "command": { "type": "string", "description": "Command string to run." },
                "timeout_secs": { "type": "integer", "description": "Timeout in seconds (default 60)." }
            }),
            vec!["command"],
        ),
        def(
            "run_build",
            "terminal",
            "Run the project's build/check command (auto-detected or custom).",
            true,
            json!({
                "command": { "type": "string", "description": "Optional custom build command override." }
            }),
            vec![],
        ),
        def(
            "run_tests",
            "terminal",
            "Run the project's test suite (auto-detected or custom).",
            true,
            json!({
                "command": { "type": "string", "description": "Optional custom test command override." }
            }),
            vec![],
        ),
        def(
            "inspect_command_output",
            "terminal",
            "Inspect sliced or filtered stdout/stderr from the most recent command execution.",
            false,
            json!({
                "stream": { "type": "string", "enum": ["stdout", "stderr", "both"] },
                "start_line": { "type": "integer" },
                "limit": { "type": "integer" },
                "filter": { "type": "string" }
            }),
            vec![]
        ),
        def(
            "read_active_terminal",
            "terminal",
            "Read recent output from the user's active interactive PTY terminal tab.",
            false,
            json!({
                "session_id": { "type": "string", "description": "Optional PTY session ID; defaults to active tab." },
                "tail_lines": { "type": "integer", "description": "Number of trailing lines to read (default 100)." }
            }),
            vec![],
        ),
        def(
            "semantic_search",
            "code_intelligence",
            "Search the workspace code index semantically (with keyword fallback) for relevant chunks of code.",
            false,
            json!({
                "query": { "type": "string", "description": "Natural language or symbol query to search for." },
                "top_k": { "type": "integer", "description": "Max results to return (default 8)." }
            }),
            vec!["query"],
        ),

        // Code Intelligence
        def(
            "get_project_structure",
            "code_intelligence",
            "Get project metadata, ecosystem summary, and directory tree.",
            false,
            json!({
                "max_depth": { "type": "integer", "description": "Max tree depth (default 4)." }
            }),
            vec![],
        ),
        def(
            "detect_project_type",
            "code_intelligence",
            "Detect language/framework ecosystems and AGENTS.md presence.",
            false,
            json!({}),
            vec![],
        ),
        def(
            "inspect_dependencies",
            "code_intelligence",
            "Inspect dependencies and scripts from Cargo.toml, package.json, pyproject.toml, go.mod, etc.",
            false,
            json!({}),
            vec![],
        ),
        def(
            "find_symbol",
            "code_intelligence",
            "Find function, struct, class, interface, trait, or type definitions via tree-sitter AST.",
            false,
            json!({
                "symbol": { "type": "string", "description": "Symbol name or substring." },
                "exact": { "type": "boolean", "description": "Require exact name match." }
            }),
            vec!["symbol"],
        ),
        def(
            "find_references",
            "code_intelligence",
            "Find whole-word references to a symbol across the workspace.",
            false,
            json!({
                "symbol": { "type": "string", "description": "Exact symbol identifier." }
            }),
            vec!["symbol"],
        ),
        def(
            "analyze_errors",
            "code_intelligence",
            "Parse compiler/test errors into structured file/line/message diagnostics.",
            false,
            json!({
                "output": { "type": "string", "description": "Optional error text; defaults to last command output." }
            }),
            vec![],
        ),

        // Git
        def("git_status", "git", "Show git branch and working tree status.", false, json!({}), vec![]),
        def(
            "git_diff",
            "git",
            "Show git diff (unstaged or staged, optionally scoped to a file).",
            false,
            json!({
                "staged": { "type": "boolean" },
                "path": { "type": "string" }
            }),
            vec![],
        ),
        def(
            "git_log",
            "git",
            "Show recent git commit history.",
            false,
            json!({
                "limit": { "type": "integer", "description": "Number of commits (default 15)." }
            }),
            vec![],
        ),
        def(
            "git_branch",
            "git",
            "List, create, or switch git branches.",
            true,
            json!({
                "action": { "type": "string", "enum": ["list", "create", "switch"] },
                "name": { "type": "string" }
            }),
            vec![],
        ),
        def(
            "git_commit",
            "git",
            "Stage files and create a git commit.",
            true,
            json!({
                "message": { "type": "string", "description": "Commit message." },
                "stage_all": { "type": "boolean" },
                "files": { "type": "array", "items": { "type": "string" } }
            }),
            vec!["message"],
        ),

        // Planning
        def(
            "update_task_plan",
            "planning",
            "Create or update the structured task execution plan shown to the user.",
            false,
            json!({
                "title": { "type": "string" },
                "steps": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "title": { "type": "string" },
                            "status": { "type": "string", "enum": ["pending", "in_progress", "completed", "failed", "skipped"] },
                            "detail": { "type": "string" }
                        },
                        "required": ["title", "status"]
                    }
                }
            }),
            vec!["title", "steps"],
        ),

        // Web Browsing
        def(
            "web_search",
            "web",
            "Search the web for documentation, error solutions, libraries, or current technical info.",
            false,
            json!({
                "query": { "type": "string", "description": "Search query string." },
                "max_results": { "type": "integer", "description": "Max search results (1-10, default 6)." }
            }),
            vec!["query"],
        ),
        def(
            "fetch_webpage",
            "web",
            "Fetch and extract readable text and links from a web page URL.",
            false,
            json!({
                "url": { "type": "string", "description": "HTTP or HTTPS URL to fetch." },
                "start_offset": { "type": "integer", "description": "Character offset for pagination (default 0)." },
                "max_chars": { "type": "integer", "description": "Maximum characters to return (default 14000)." }
            }),
            vec!["url"],
        ),
    ]
}
