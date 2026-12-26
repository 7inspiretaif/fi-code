use crate::error::{AppError, AppResult};
use serde_json::{json, Value};
use std::path::Path;
use tokio::process::Command;

async fn run_git(workspace_root: &Path, args: &[&str]) -> AppResult<(bool, String, String)> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(workspace_root);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let out = cmd.output().await.map_err(|e| {
        AppError::Other(format!("Failed to execute git (is git installed?): {e}"))
    })?;

    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    ))
}

pub async fn tool_git_status(workspace_root: &Path) -> AppResult<Value> {
    let (ok, stdout, stderr) = run_git(workspace_root, &["status", "--porcelain=v1", "-b"]).await?;
    if !ok {
        return Err(AppError::Other(format!("git status failed: {stderr}")));
    }

    let mut branch = String::new();
    let mut modified = Vec::new();
    let mut added = Vec::new();
    let mut deleted = Vec::new();
    let mut untracked = Vec::new();

    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            branch = rest.to_string();
        } else if line.len() >= 3 {
            let code = &line[..2];
            let path = line[3..].trim().to_string();
            if code == "??" {
                untracked.push(path);
            } else if code.contains('D') {
                deleted.push(path);
            } else if code.contains('A') {
                added.push(path);
            } else {
                modified.push(path);
            }
        }
    }

    Ok(json!({
        "branch": branch,
        "clean": modified.is_empty() && added.is_empty() && deleted.is_empty() && untracked.is_empty(),
        "modified": modified,
        "added": added,
        "deleted": deleted,
        "untracked": untracked,
        "raw": stdout
    }))
}

pub async fn tool_git_diff(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let staged = args.get("staged").and_then(|v| v.as_bool()).unwrap_or(false);
    let path = args.get("path").and_then(|v| v.as_str());

    let mut git_args = vec!["diff"];
    if staged {
        git_args.push("--cached");
    }
    if let Some(p) = path {
        git_args.push("--");
        git_args.push(p);
    }

    let (ok, stdout, stderr) = run_git(workspace_root, &git_args).await?;
    if !ok {
        return Err(AppError::Other(format!("git diff failed: {stderr}")));
    }

    let truncated = stdout.len() > 30_000;
    let diff = if truncated {
        format!(
            "{}\n\n... (diff truncated at 30KB; pass 'path' to inspect specific file) ...",
            stdout.chars().take(30_000).collect::<String>()
        )
    } else {
        stdout
    };

    Ok(json!({
        "staged": staged,
        "truncated": truncated,
        "diff": diff
    }))
}

pub async fn tool_git_log(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(15).min(100);
    let limit_arg = format!("-n{limit}");
    let (ok, stdout, stderr) = run_git(
        workspace_root,
        &["log", &limit_arg, "--pretty=format:%H|%an|%ar|%s"],
    )
    .await?;
    if !ok {
        return Err(AppError::Other(format!("git log failed: {stderr}")));
    }

    let commits: Vec<Value> = stdout
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.splitn(4, '|').collect();
            if parts.len() == 4 {
                Some(json!({
                    "hash": parts[0],
                    "author": parts[1],
                    "relative_date": parts[2],
                    "message": parts[3]
                }))
            } else {
                None
            }
        })
        .collect();

    Ok(json!({
        "count": commits.len(),
        "commits": commits
    }))
}

pub async fn tool_git_branch(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
    let name = args.get("name").and_then(|v| v.as_str());

    match action {
        "list" => {
            let (ok, stdout, stderr) = run_git(workspace_root, &["branch", "-a"]).await?;
            if !ok {
                return Err(AppError::Other(format!("git branch failed: {stderr}")));
            }
            let branches: Vec<String> = stdout.lines().map(|l| l.trim().to_string()).collect();
            Ok(json!({ "branches": branches }))
        }
        "create" => {
            let b = name.ok_or_else(|| AppError::Validation("git_branch create requires 'name'".into()))?;
            let (ok, stdout, stderr) = run_git(workspace_root, &["checkout", "-b", b]).await?;
            if !ok {
                return Err(AppError::Other(format!("git checkout -b failed: {stderr}")));
            }
            Ok(json!({ "created_and_checked_out": b, "output": stdout }))
        }
        "switch" | "checkout" => {
            let b = name.ok_or_else(|| AppError::Validation("git_branch switch requires 'name'".into()))?;
            let (ok, stdout, stderr) = run_git(workspace_root, &["checkout", b]).await?;
            if !ok {
                return Err(AppError::Other(format!("git checkout failed: {stderr}")));
            }
            Ok(json!({ "checked_out": b, "output": stdout }))
        }
        other => Err(AppError::Validation(format!(
            "Unsupported git_branch action '{other}'. Use list, create, or switch."
        ))),
    }
}

pub async fn tool_git_commit(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let message = args
        .get("message")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("git_commit requires 'message'".into()))?;
    let stage_all = args.get("stage_all").and_then(|v| v.as_bool()).unwrap_or(false);

    if stage_all {
        let (ok, _, stderr) = run_git(workspace_root, &["add", "-A"]).await?;
        if !ok {
            return Err(AppError::Other(format!("git add -A failed: {stderr}")));
        }
    } else if let Some(files) = args.get("files").and_then(|v| v.as_array()) {
        let mut add_args = vec!["add", "--"];
        let strs: Vec<String> = files
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect();
        for s in &strs {
            add_args.push(s.as_str());
        }
        if !strs.is_empty() {
            let (ok, _, stderr) = run_git(workspace_root, &add_args).await?;
            if !ok {
                return Err(AppError::Other(format!("git add failed: {stderr}")));
            }
        }
    }

    let (ok, stdout, stderr) = run_git(workspace_root, &["commit", "-m", message]).await?;
    if !ok {
        return Err(AppError::Other(format!("git commit failed: {stderr}\n{stdout}")));
    }

    Ok(json!({
        "committed": true,
        "message": message,
        "output": stdout
    }))
}
