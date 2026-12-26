use crate::database::Database;
use crate::error::{AppError, AppResult};
use crate::project::{resolve_workspace_path, to_rel_slash};
use crate::tools::filesystem::unified_diff;
use serde_json::Value;
use std::path::Path;

/// Records the pre-modification state of target file(s) for mutating filesystem tools.
/// Uses `INSERT OR IGNORE` in SQLite so the earliest state in a turn is preserved.
pub fn snapshot_before_tool(
    db: &Database,
    checkpoint_id: &str,
    workspace_root: &Path,
    tool_name: &str,
    args: &Value,
) {
    match tool_name {
        "write_file" | "create_file" | "edit_file" | "delete_file" => {
            if let Some(p) = args.get("path").and_then(|v| v.as_str()) {
                capture_single_path(db, checkpoint_id, workspace_root, p);
            }
        }
        "move_file" => {
            if let Some(from) = args
                .get("from")
                .or_else(|| args.get("source"))
                .and_then(|v| v.as_str())
            {
                capture_single_path(db, checkpoint_id, workspace_root, from);
            }
            if let Some(to) = args
                .get("to")
                .or_else(|| args.get("destination"))
                .and_then(|v| v.as_str())
            {
                capture_single_path(db, checkpoint_id, workspace_root, to);
            }
        }
        _ => {}
    }
}

fn capture_single_path(
    db: &Database,
    checkpoint_id: &str,
    workspace_root: &Path,
    raw_path: &str,
) {
    let Ok(resolved) = resolve_workspace_path(workspace_root, raw_path) else {
        return;
    };
    let rel = to_rel_slash(workspace_root, &resolved);
    if resolved.is_file() {
        if let Ok(bytes) = std::fs::read(&resolved) {
            if bytes.len() <= 2 * 1024 * 1024 && !bytes.iter().take(1024).any(|&b| b == 0) {
                let text = String::from_utf8_lossy(&bytes).to_string();
                let _ = db.record_checkpoint_file(checkpoint_id, &rel, true, Some(&text));
            }
        }
    } else if !resolved.exists() {
        let _ = db.record_checkpoint_file(checkpoint_id, &rel, false, None);
    }
}

/// Computes a unified diff showing what restoring this checkpoint would revert.
pub fn compute_checkpoint_diff(
    db: &Database,
    workspace_root: &Path,
    checkpoint_id: &str,
) -> AppResult<String> {
    let files = db.get_checkpoint_files(checkpoint_id)?;
    if files.is_empty() {
        return Ok(String::new());
    }
    let mut parts = Vec::new();
    for f in files {
        let resolved = resolve_workspace_path(workspace_root, &f.rel_path)?;
        let current = if resolved.is_file() {
            std::fs::read_to_string(&resolved).unwrap_or_default()
        } else {
            String::new()
        };
        let target = if f.existed {
            f.original_content.unwrap_or_default()
        } else {
            String::new()
        };
        if current != target {
            let d = unified_diff(&f.rel_path, &current, &target);
            if !d.is_empty() {
                parts.push(d);
            }
        }
    }
    Ok(parts.join("\n"))
}

/// Restores all files recorded in `checkpoint_id` back to their pre-turn state.
pub fn restore_checkpoint_files(
    db: &Database,
    workspace_root: &Path,
    checkpoint_id: &str,
) -> AppResult<Vec<String>> {
    let _cp = db
        .get_checkpoint(checkpoint_id)?
        .ok_or_else(|| AppError::NotFound(format!("Checkpoint '{checkpoint_id}' not found")))?;
    let files = db.get_checkpoint_files(checkpoint_id)?;
    let mut restored = Vec::new();

    for f in files {
        let resolved = resolve_workspace_path(workspace_root, &f.rel_path)?;
        if f.existed {
            if let Some(parent) = resolved.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let content = f.original_content.unwrap_or_default();
            std::fs::write(&resolved, content)?;
            restored.push(f.rel_path);
        } else if resolved.is_file() {
            std::fs::remove_file(&resolved)?;
            restored.push(format!("{} (removed)", f.rel_path));
        }
    }

    Ok(restored)
}
