use crate::agent::permissions::redact_secrets;
use crate::error::{AppError, AppResult};
use crate::project::detect_ecosystems;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandOutputRecord {
    pub command: String,
    pub working_dir: String,
    pub exit_code: i32,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}

pub type LastCommandStore = Arc<RwLock<Option<CommandOutputRecord>>>;

pub async fn run_shell_command(
    workspace_root: &Path,
    command: &str,
    timeout_secs: u64,
    store: &LastCommandStore,
) -> AppResult<CommandOutputRecord> {
    let start = Instant::now();

    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", command]);
        c.creation_flags(0x08000000); // CREATE_NO_WINDOW
        c
    };

    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };

    cmd.current_dir(workspace_root);

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs.clamp(5, 300)), cmd.output())
        .await
        .map_err(|_| {
            AppError::Other(format!(
                "Command timed out after {timeout_secs}s: {command}"
            ))
        })??;

    let stdout = redact_secrets(&String::from_utf8_lossy(&output.stdout));
    let stderr = redact_secrets(&String::from_utf8_lossy(&output.stderr));
    let exit_code = output.status.code().unwrap_or(-1);
    let duration_ms = start.elapsed().as_millis() as u64;

    let record = CommandOutputRecord {
        command: command.to_string(),
        working_dir: workspace_root.to_string_lossy().to_string(),
        exit_code,
        success: output.status.success(),
        stdout,
        stderr,
        duration_ms,
    };

    *store.write().await = Some(record.clone());
    Ok(record)
}

pub fn format_command_summary(rec: &CommandOutputRecord) -> Value {
    let truncate = |s: &str| -> String {
        let lines: Vec<&str> = s.lines().collect();
        if lines.len() <= 120 {
            s.to_string()
        } else {
            let head = lines[..40].join("\n");
            let tail = lines[lines.len() - 70..].join("\n");
            format!(
                "{head}\n\n... ({} lines omitted — use inspect_command_output to view full output) ...\n\n{tail}",
                lines.len() - 110
            )
        }
    };

    json!({
        "command": rec.command,
        "exit_code": rec.exit_code,
        "success": rec.success,
        "duration_ms": rec.duration_ms,
        "stdout": truncate(&rec.stdout),
        "stderr": truncate(&rec.stderr),
        "stdout_lines": rec.stdout.lines().count(),
        "stderr_lines": rec.stderr.lines().count()
    })
}

pub async fn tool_execute_command(
    workspace_root: &Path,
    args: &Value,
    store: &LastCommandStore,
) -> AppResult<Value> {
    let command = args
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("execute_command requires 'command'".to_string()))?;
    let timeout = args.get("timeout_secs").and_then(|v| v.as_u64()).unwrap_or(60);
    let rec = run_shell_command(workspace_root, command, timeout, store).await?;
    Ok(format_command_summary(&rec))
}

pub async fn tool_run_build(
    workspace_root: &Path,
    args: &Value,
    store: &LastCommandStore,
) -> AppResult<Value> {
    let cmd = if let Some(custom) = args.get("command").and_then(|v| v.as_str()) {
        custom.to_string()
    } else {
        detect_build_command(workspace_root)?
    };
    let rec = run_shell_command(workspace_root, &cmd, 180, store).await?;
    Ok(format_command_summary(&rec))
}

pub async fn tool_run_tests(
    workspace_root: &Path,
    args: &Value,
    store: &LastCommandStore,
) -> AppResult<Value> {
    let cmd = if let Some(custom) = args.get("command").and_then(|v| v.as_str()) {
        custom.to_string()
    } else {
        detect_test_command(workspace_root)?
    };
    let rec = run_shell_command(workspace_root, &cmd, 180, store).await?;
    Ok(format_command_summary(&rec))
}

pub async fn tool_inspect_command_output(
    args: &Value,
    store: &LastCommandStore,
) -> AppResult<Value> {
    let guard = store.read().await;
    let rec = guard
        .as_ref()
        .ok_or_else(|| AppError::NotFound("No previous command output recorded yet".to_string()))?;

    let stream = args.get("stream").and_then(|v| v.as_str()).unwrap_or("both");
    let start_line = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1).max(1) as usize;
    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(150).min(500) as usize;
    let filter = args.get("filter").and_then(|v| v.as_str()).map(|s| s.to_lowercase());

    let slice_text = |text: &str| -> Vec<String> {
        text.lines()
            .enumerate()
            .filter(|(_, line)| {
                filter
                    .as_ref()
                    .map(|f| line.to_lowercase().contains(f))
                    .unwrap_or(true)
            })
            .skip(start_line - 1)
            .take(limit)
            .map(|(idx, line)| format!("{:>5} | {line}", idx + 1))
            .collect()
    };

    Ok(json!({
        "command": rec.command,
        "exit_code": rec.exit_code,
        "success": rec.success,
        "stdout": if stream == "stderr" { vec![] } else { slice_text(&rec.stdout) },
        "stderr": if stream == "stdout" { vec![] } else { slice_text(&rec.stderr) },
    }))
}

fn detect_build_command(root: &Path) -> AppResult<String> {
    if root.join("src-tauri/Cargo.toml").exists() {
        return Ok("npm run build; if ($?) { Set-Location src-tauri; cargo check }".to_string());
    }
    if root.join("Cargo.toml").exists() {
        return Ok("cargo build".to_string());
    }
    if root.join("package.json").exists() {
        return Ok("npm run build".to_string());
    }
    if root.join("go.mod").exists() {
        return Ok("go build ./...".to_string());
    }
    if root.join("pyproject.toml").exists() {
        return Ok("python -m compileall .".to_string());
    }
    let (ptype, _) = detect_ecosystems(root);
    Err(AppError::Validation(format!(
        "Could not infer build command for workspace type '{ptype}'. Pass explicit 'command' parameter."
    )))
}

fn detect_test_command(root: &Path) -> AppResult<String> {
    if root.join("src-tauri/Cargo.toml").exists() {
        return Ok("Set-Location src-tauri; cargo test".to_string());
    }
    if root.join("Cargo.toml").exists() {
        return Ok("cargo test".to_string());
    }
    if root.join("package.json").exists() {
        return Ok("npm test".to_string());
    }
    if root.join("go.mod").exists() {
        return Ok("go test ./...".to_string());
    }
    if root.join("pyproject.toml").exists() || root.join("requirements.txt").exists() {
        return Ok("pytest".to_string());
    }
    Err(AppError::Validation(
        "Could not infer test command for this project. Pass explicit 'command' parameter.".to_string(),
    ))
}
