use crate::error::{AppError, AppResult};
use crate::project::{list_directory_tree, resolve_workspace_path, to_rel_slash};
use ignore::WalkBuilder;
use regex::Regex;
use serde_json::{json, Value};
use similar::TextDiff;
use std::path::Path;

pub fn unified_diff(path: &str, old_text: &str, new_text: &str) -> String {
    let diff = TextDiff::from_lines(old_text, new_text);
    diff.unified_diff()
        .context_radius(3)
        .header(&format!("a/{path}"), &format!("b/{path}"))
        .to_string()
}

pub fn preview_tool_diff(workspace_root: &Path, tool_name: &str, args: &Value) -> Option<String> {
    match tool_name {
        "write_file" | "create_file" => {
            let path = args.get("path")?.as_str()?;
            let new_content = args.get("content")?.as_str()?;
            let resolved = resolve_workspace_path(workspace_root, path).ok()?;
            let old_content = if resolved.exists() {
                std::fs::read_to_string(&resolved).unwrap_or_default()
            } else {
                String::new()
            };
            Some(unified_diff(path, &old_content, new_content))
        }
        "edit_file" => {
            let path = args.get("path")?.as_str()?;
            let resolved = resolve_workspace_path(workspace_root, path).ok()?;
            let old_content = std::fs::read_to_string(&resolved).ok()?;
            let new_content = apply_edits_to_text(&old_content, args).ok()?;
            Some(unified_diff(path, &old_content, &new_content))
        }
        "delete_file" => {
            let path = args.get("path")?.as_str()?;
            let resolved = resolve_workspace_path(workspace_root, path).ok()?;
            let old_content = std::fs::read_to_string(&resolved).unwrap_or_default();
            Some(unified_diff(path, &old_content, ""))
        }
        _ => None,
    }
}

pub fn apply_edits_to_text(content: &str, args: &Value) -> AppResult<String> {
    if let Some(edits) = args.get("edits").and_then(|v| v.as_array()) {
        let mut updated = content.to_string();
        for (idx, item) in edits.iter().enumerate() {
            let old_str = item
                .get("old_text")
                .or_else(|| item.get("target"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Validation(format!("edits[{idx}] missing old_text")))?;
            let new_str = item
                .get("new_text")
                .or_else(|| item.get("replacement"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| AppError::Validation(format!("edits[{idx}] missing new_text")))?;

            if !updated.contains(old_str) {
                return Err(AppError::Validation(format!(
                    "edits[{idx}] old_text not found in file"
                )));
            }
            updated = updated.replacen(old_str, new_str, 1);
        }
        return Ok(updated);
    }

    let old_text = args
        .get("old_text")
        .or_else(|| args.get("target"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("edit_file requires old_text or edits".to_string()))?;
    let new_text = args
        .get("new_text")
        .or_else(|| args.get("replacement"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("edit_file requires new_text or edits".to_string()))?;

    let matches = content.matches(old_text).count();
    if matches == 0 {
        return Err(AppError::Validation(
            "old_text was not found in the file. Read the file first to verify exact text."
                .to_string(),
        ));
    }
    let replace_all = args
        .get("replace_all")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if matches > 1 && !replace_all {
        return Err(AppError::Validation(format!(
            "old_text matched {matches} times; include more surrounding context or pass replace_all: true"
        )));
    }

    if replace_all {
        Ok(content.replace(old_text, new_text))
    } else {
        Ok(content.replacen(old_text, new_text, 1))
    }
}

pub fn tool_list_files(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let rel = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(3) as usize;
    let resolved = resolve_workspace_path(workspace_root, rel)?;
    let tree = list_directory_tree(&resolved, max_depth.min(8), 400)?;
    Ok(json!({
        "root": to_rel_slash(workspace_root, &resolved),
        "entries": tree
    }))
}

pub fn tool_read_file(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("read_file requires 'path'".to_string()))?;
    let resolved = resolve_workspace_path(workspace_root, path)?;
    if !resolved.is_file() {
        return Err(AppError::NotFound(format!("File not found: {path}")));
    }

    let bytes = std::fs::read(&resolved)?;
    if bytes.iter().take(4096).any(|&b| b == 0) {
        return Err(AppError::Validation(format!(
            "'{path}' appears to be a binary file ({} bytes)",
            bytes.len()
        )));
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let total_lines = lines.len();

    let start_line = args
        .get("start_line")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1) as usize;
    let end_line = args
        .get("end_line")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or_else(|| (start_line + 399).min(total_lines))
        .min(total_lines);

    if total_lines == 0 {
        return Ok(json!({
            "path": to_rel_slash(workspace_root, &resolved),
            "total_lines": 0,
            "start_line": 1,
            "end_line": 0,
            "content": ""
        }));
    }

    if start_line > total_lines {
        return Err(AppError::Validation(format!(
            "start_line ({start_line}) exceeds file length ({total_lines})"
        )));
    }

    let mut numbered = String::new();
    for idx in (start_line - 1)..end_line {
        numbered.push_str(&format!("{:>5} | {}\n", idx + 1, lines[idx]));
    }

    Ok(json!({
        "path": to_rel_slash(workspace_root, &resolved),
        "total_lines": total_lines,
        "start_line": start_line,
        "end_line": end_line,
        "truncated": end_line < total_lines,
        "content": numbered
    }))
}

pub fn tool_write_file(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("write_file requires 'path'".to_string()))?;
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("write_file requires 'content'".to_string()))?;

    let resolved = resolve_workspace_path(workspace_root, path)?;
    let old_content = if resolved.exists() {
        std::fs::read_to_string(&resolved).unwrap_or_default()
    } else {
        String::new()
    };

    if let Some(parent) = resolved.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&resolved, content)?;

    let diff = unified_diff(path, &old_content, content);
    Ok(json!({
        "path": to_rel_slash(workspace_root, &resolved),
        "bytes_written": content.len(),
        "lines": content.lines().count(),
        "diff": diff
    }))
}

pub fn tool_create_file(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("create_file requires 'path'".to_string()))?;
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let resolved = resolve_workspace_path(workspace_root, path)?;
    if resolved.exists() {
        return Err(AppError::Validation(format!(
            "File '{path}' already exists. Use write_file or edit_file instead."
        )));
    }
    if let Some(parent) = resolved.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&resolved, content)?;
    let diff = unified_diff(path, "", content);
    Ok(json!({
        "path": to_rel_slash(workspace_root, &resolved),
        "created": true,
        "bytes_written": content.len(),
        "diff": diff
    }))
}

pub fn tool_edit_file(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("edit_file requires 'path'".to_string()))?;
    let resolved = resolve_workspace_path(workspace_root, path)?;
    if !resolved.is_file() {
        return Err(AppError::NotFound(format!("File not found: {path}")));
    }

    let old_content = std::fs::read_to_string(&resolved)?;
    let new_content = apply_edits_to_text(&old_content, args)?;
    std::fs::write(&resolved, &new_content)?;
    let diff = unified_diff(path, &old_content, &new_content);

    Ok(json!({
        "path": to_rel_slash(workspace_root, &resolved),
        "updated": true,
        "diff": diff
    }))
}

pub fn tool_delete_file(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("delete_file requires 'path'".to_string()))?;
    let resolved = resolve_workspace_path(workspace_root, path)?;
    if !resolved.exists() {
        return Err(AppError::NotFound(format!("Path does not exist: {path}")));
    }
    if resolved.is_dir() {
        std::fs::remove_dir_all(&resolved)?;
    } else {
        std::fs::remove_file(&resolved)?;
    }
    Ok(json!({
        "path": path,
        "deleted": true
    }))
}

pub fn tool_move_file(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let from = args
        .get("from")
        .or_else(|| args.get("source"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("move_file requires 'from'".to_string()))?;
    let to = args
        .get("to")
        .or_else(|| args.get("destination"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("move_file requires 'to'".to_string()))?;

    let src = resolve_workspace_path(workspace_root, from)?;
    let dst = resolve_workspace_path(workspace_root, to)?;
    if !src.exists() {
        return Err(AppError::NotFound(format!("Source does not exist: {from}")));
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&src, &dst)?;
    Ok(json!({
        "from": from,
        "to": to_rel_slash(workspace_root, &dst),
        "moved": true
    }))
}

pub fn tool_search_files(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let pattern = args
        .get("pattern")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("search_files requires 'pattern'".to_string()))?;
    let base_rel = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let base = resolve_workspace_path(workspace_root, base_rel)?;
    let lower_pat = pattern.to_lowercase();

    let regex_pat = glob_to_regex(&lower_pat);
    let mut matches = Vec::new();

    for entry in WalkBuilder::new(&base)
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            n != ".git" && n != "node_modules" && n != "target"
        })
        .build()
        .flatten()
    {
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            let rel = to_rel_slash(workspace_root, entry.path());
            let rel_lower = rel.to_lowercase();
            let hit = regex_pat
                .as_ref()
                .map(|r| r.is_match(&rel_lower))
                .unwrap_or_else(|| rel_lower.contains(&lower_pat));
            if hit {
                matches.push(rel);
                if matches.len() >= 200 {
                    break;
                }
            }
        }
    }

    Ok(json!({
        "pattern": pattern,
        "count": matches.len(),
        "files": matches
    }))
}

pub fn tool_search_in_files(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let query = args
        .get("query")
        .or_else(|| args.get("pattern"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("search_in_files requires 'query'".to_string()))?;
    let base_rel = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let is_regex = args.get("is_regex").and_then(|v| v.as_bool()).unwrap_or(false);
    let case_sensitive = args
        .get("case_sensitive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let base = resolve_workspace_path(workspace_root, base_rel)?;
    let re = if is_regex {
        let pat = if case_sensitive {
            query.to_string()
        } else {
            format!("(?i){query}")
        };
        Some(Regex::new(&pat).map_err(|e| AppError::Validation(format!("Invalid regex: {e}")))?)
    } else {
        None
    };

    let q_lower = query.to_lowercase();
    let mut results = Vec::new();

    for entry in WalkBuilder::new(&base)
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            n != ".git" && n != "node_modules" && n != "target" && n != "dist"
        })
        .build()
        .flatten()
    {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.len() > 2 * 1024 * 1024 {
            continue;
        }
        let Ok(bytes) = std::fs::read(entry.path()) else { continue };
        if bytes.iter().take(1024).any(|&b| b == 0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let rel = to_rel_slash(workspace_root, entry.path());

        for (idx, line) in text.lines().enumerate() {
            let matched = if let Some(r) = &re {
                r.is_match(line)
            } else if case_sensitive {
                line.contains(query)
            } else {
                line.to_lowercase().contains(&q_lower)
            };
            if matched {
                results.push(json!({
                    "file": rel,
                    "line": idx + 1,
                    "text": line.chars().take(240).collect::<String>()
                }));
                if results.len() >= 150 {
                    return Ok(json!({
                        "query": query,
                        "truncated": true,
                        "matches": results
                    }));
                }
            }
        }
    }

    Ok(json!({
        "query": query,
        "truncated": false,
        "matches": results
    }))
}

fn glob_to_regex(glob: &str) -> Option<Regex> {
    if !glob.contains('*') && !glob.contains('?') {
        return None;
    }
    let mut re = String::from("(?i)");
    for ch in glob.chars() {
        match ch {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            '.' | '+' | '(' | ')' | '|' | '^' | '$' | '[' | ']' | '{' | '}' | '\\' => {
                re.push('\\');
                re.push(ch);
            }
            _ => re.push(ch),
        }
    }
    Regex::new(&re).ok()
}
