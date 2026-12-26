use crate::error::{AppError, AppResult};
use crate::project::{inspect_project_context, list_directory_tree, to_rel_slash};
use crate::tools::terminal::LastCommandStore;
use ignore::WalkBuilder;
use regex::Regex;
use serde_json::{json, Value};
use std::path::Path;
use tree_sitter::{Node, Parser};

pub fn tool_get_project_structure(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
    let tree = list_directory_tree(workspace_root, max_depth.min(6), 350)?;
    let ctx = inspect_project_context(workspace_root)?;
    Ok(json!({
        "name": ctx.name,
        "project_type": ctx.project_type,
        "ecosystems": ctx.detected_ecosystems,
        "file_count": ctx.file_count,
        "has_agents_md": ctx.has_agents_md,
        "tree": tree
    }))
}

pub fn tool_detect_project_type(workspace_root: &Path) -> AppResult<Value> {
    let ctx = inspect_project_context(workspace_root)?;
    Ok(json!({
        "project_type": ctx.project_type,
        "ecosystems": ctx.detected_ecosystems,
        "has_agents_md": ctx.has_agents_md,
        "top_level_entries": ctx.top_level_entries,
        "file_count": ctx.file_count
    }))
}

pub fn tool_inspect_dependencies(workspace_root: &Path) -> AppResult<Value> {
    let mut manifests = Vec::new();

    // Check root package.json
    let pkg = workspace_root.join("package.json");
    if pkg.is_file() {
        if let Ok(text) = std::fs::read_to_string(&pkg) {
            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                manifests.push(json!({
                    "file": "package.json",
                    "ecosystem": "npm",
                    "dependencies": val.get("dependencies").cloned().unwrap_or(json!({})),
                    "devDependencies": val.get("devDependencies").cloned().unwrap_or(json!({})),
                    "scripts": val.get("scripts").cloned().unwrap_or(json!({}))
                }));
            }
        }
    }

    // Check Cargo.toml at root or src-tauri/Cargo.toml
    for rel in ["Cargo.toml", "src-tauri/Cargo.toml"] {
        let p = workspace_root.join(rel);
        if p.is_file() {
            if let Ok(text) = std::fs::read_to_string(&p) {
                let deps = parse_cargo_deps(&text);
                manifests.push(json!({
                    "file": rel,
                    "ecosystem": "cargo",
                    "dependencies": deps
                }));
            }
        }
    }

    // Check Python requirements.txt / pyproject.toml
    let req = workspace_root.join("requirements.txt");
    if req.is_file() {
        if let Ok(text) = std::fs::read_to_string(&req) {
            let pkgs: Vec<String> = text
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .collect();
            manifests.push(json!({
                "file": "requirements.txt",
                "ecosystem": "pip",
                "dependencies": pkgs
            }));
        }
    }

    let pyproj = workspace_root.join("pyproject.toml");
    if pyproj.is_file() {
        if let Ok(text) = std::fs::read_to_string(&pyproj) {
            manifests.push(json!({
                "file": "pyproject.toml",
                "ecosystem": "python",
                "raw_excerpt": text.chars().take(4000).collect::<String>()
            }));
        }
    }

    let gomod = workspace_root.join("go.mod");
    if gomod.is_file() {
        if let Ok(text) = std::fs::read_to_string(&gomod) {
            manifests.push(json!({
                "file": "go.mod",
                "ecosystem": "go",
                "raw": text.chars().take(4000).collect::<String>()
            }));
        }
    }

    Ok(json!({
        "manifest_count": manifests.len(),
        "manifests": manifests
    }))
}

fn parse_cargo_deps(toml_text: &str) -> Vec<Value> {
    let mut deps = Vec::new();
    let mut section = String::new();
    for line in toml_text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            section = t.trim_matches(&['[', ']'][..]).to_string();
            continue;
        }
        if (section == "dependencies" || section == "dev-dependencies" || section == "build-dependencies")
            && !t.is_empty()
            && !t.starts_with('#')
        {
            if let Some((k, v)) = t.split_once('=') {
                deps.push(json!({
                    "section": section,
                    "name": k.trim(),
                    "spec": v.trim()
                }));
            }
        }
    }
    deps
}

pub fn tool_find_symbol(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let symbol = args
        .get("symbol")
        .or_else(|| args.get("name"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("find_symbol requires 'symbol'".into()))?;
    let exact = args.get("exact").and_then(|v| v.as_bool()).unwrap_or(false);
    let q_lower = symbol.to_lowercase();

    let mut hits = Vec::new();

    for entry in WalkBuilder::new(workspace_root)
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
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !matches!(
            ext.as_str(),
            "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java"
        ) {
            continue;
        }

        let Ok(code) = std::fs::read_to_string(path) else { continue };
        let rel = to_rel_slash(workspace_root, path);

        let symbols = extract_symbols_treesitter(&ext, &code);
        for (kind, name, line) in symbols {
            let matched = if exact {
                name == symbol
            } else {
                name.to_lowercase().contains(&q_lower)
            };
            if matched {
                hits.push(json!({
                    "file": rel,
                    "line": line,
                    "kind": kind,
                    "name": name
                }));
                if hits.len() >= 100 {
                    return Ok(json!({
                        "symbol": symbol,
                        "truncated": true,
                        "definitions": hits
                    }));
                }
            }
        }
    }

    Ok(json!({
        "symbol": symbol,
        "truncated": false,
        "definitions": hits
    }))
}

fn extract_symbols_treesitter(ext: &str, code: &str) -> Vec<(String, String, usize)> {
    let mut parser = Parser::new();
    let lang_set = match ext {
        "rs" => parser.set_language(&tree_sitter_rust::LANGUAGE.into()).is_ok(),
        "ts" => parser
            .set_language(&tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into())
            .is_ok(),
        "tsx" => parser
            .set_language(&tree_sitter_typescript::LANGUAGE_TSX.into())
            .is_ok(),
        "js" | "jsx" => parser
            .set_language(&tree_sitter_javascript::LANGUAGE.into())
            .is_ok(),
        "py" => parser
            .set_language(&tree_sitter_python::LANGUAGE.into())
            .is_ok(),
        _ => false,
    };

    if !lang_set {
        return extract_symbols_regex(code);
    }

    let Some(tree) = parser.parse(code, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    collect_ts_symbols(tree.root_node(), bytes, &mut out);
    out
}

fn collect_ts_symbols(node: Node<'_>, src: &[u8], out: &mut Vec<(String, String, usize)>) {
    let kind = node.kind();
    let interesting = matches!(
        kind,
        "function_item"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "impl_item"
            | "type_item"
            | "function_declaration"
            | "class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration"
            | "method_definition"
            | "function_definition"
            | "class_definition"
    );

    if interesting {
        if let Some(name_node) = node
            .child_by_field_name("name")
            .or_else(|| node.child_by_field_name("type"))
        {
            if let Ok(name) = name_node.utf8_text(src) {
                let line = node.start_position().row + 1;
                out.push((kind.to_string(), name.trim().to_string(), line));
            }
        }
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_ts_symbols(child, src, out);
    }
}

fn extract_symbols_regex(code: &str) -> Vec<(String, String, usize)> {
    let re = Regex::new(r#"(?m)^\s*(?:pub\s+)?(?:func|fn|class|struct|type|def)\s+([A-Za-z_][A-Za-z0-9_]*)"#).unwrap();
    let mut out = Vec::new();
    for (idx, line) in code.lines().enumerate() {
        if let Some(c) = re.captures(line) {
            out.push(("symbol".to_string(), c[1].to_string(), idx + 1));
        }
    }
    out
}

pub fn tool_find_references(workspace_root: &Path, args: &Value) -> AppResult<Value> {
    let symbol = args
        .get("symbol")
        .or_else(|| args.get("name"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Validation("find_references requires 'symbol'".into()))?;
    let pattern = format!(r"\b{}\b", regex::escape(symbol));
    let re = Regex::new(&pattern)?;

    let mut refs = Vec::new();
    for entry in WalkBuilder::new(workspace_root)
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
        if meta.len() > 1024 * 1024 {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        let rel = to_rel_slash(workspace_root, entry.path());
        for (idx, line) in text.lines().enumerate() {
            if re.is_match(line) {
                refs.push(json!({
                    "file": rel,
                    "line": idx + 1,
                    "snippet": line.trim().chars().take(200).collect::<String>()
                }));
                if refs.len() >= 150 {
                    return Ok(json!({
                        "symbol": symbol,
                        "truncated": true,
                        "references": refs
                    }));
                }
            }
        }
    }

    Ok(json!({
        "symbol": symbol,
        "truncated": false,
        "references": refs
    }))
}

pub async fn tool_analyze_errors(args: &Value, store: &LastCommandStore) -> AppResult<Value> {
    let input_text = if let Some(text) = args.get("output").and_then(|v| v.as_str()) {
        text.to_string()
    } else {
        let guard = store.read().await;
        let rec = guard.as_ref().ok_or_else(|| {
            AppError::NotFound(
                "No output argument provided and no previous command output recorded".into(),
            )
        })?;
        format!("{}\n{}", rec.stdout, rec.stderr)
    };

    let mut diagnostics = Vec::new();
    // Rust / Cargo: --> src/main.rs:12:5 and error[E0308]: ...
    let rust_loc_re = Regex::new(r"^\s*-->\s+([^:]+):(\d+):(\d+)").unwrap();
    let ts_re = Regex::new(r"^([^\s(]+\.[a-zA-Z]+)\((\d+),(\d+)\):\s*(error|warning)\s*([^:]*):\s*(.+)$").unwrap();
    let colon_re = Regex::new(r"^([^\s:]+\.[a-zA-Z0-9]+):(\d+):(\d+):\s*(error|warning)?[:\s]*(.+)$").unwrap();
    let py_re = Regex::new(r#"^\s*File "([^"]+)", line (\d+)"#).unwrap();

    let lines: Vec<&str> = input_text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if let Some(c) = rust_loc_re.captures(line) {
            let msg = if i > 0 { lines[i - 1].trim() } else { "" };
            diagnostics.push(json!({
                "tool": "rustc",
                "file": c[1].trim(),
                "line": c[2].parse::<u64>().unwrap_or(0),
                "column": c[3].parse::<u64>().unwrap_or(0),
                "message": msg
            }));
        } else if let Some(c) = ts_re.captures(line) {
            diagnostics.push(json!({
                "tool": "tsc",
                "file": c[1].trim(),
                "line": c[2].parse::<u64>().unwrap_or(0),
                "column": c[3].parse::<u64>().unwrap_or(0),
                "severity": c[4].trim(),
                "code": c[5].trim(),
                "message": c[6].trim()
            }));
        } else if let Some(c) = colon_re.captures(line) {
            diagnostics.push(json!({
                "tool": "compiler",
                "file": c[1].trim(),
                "line": c[2].parse::<u64>().unwrap_or(0),
                "column": c[3].parse::<u64>().unwrap_or(0),
                "severity": c.get(4).map(|m| m.as_str()).unwrap_or("error"),
                "message": c[5].trim()
            }));
        } else if let Some(c) = py_re.captures(line) {
            let msg = lines.last().copied().unwrap_or("");
            diagnostics.push(json!({
                "tool": "python",
                "file": c[1].trim(),
                "line": c[2].parse::<u64>().unwrap_or(0),
                "message": msg.trim()
            }));
        }
        if diagnostics.len() >= 80 {
            break;
        }
    }

    Ok(json!({
        "diagnostic_count": diagnostics.len(),
        "diagnostics": diagnostics
    }))
}
