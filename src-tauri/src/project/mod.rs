pub mod rag;

use crate::error::{AppError, AppResult};
use ignore::WalkBuilder;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileNode {
    pub name: String,
    pub path: String, // relative to workspace root using forward slashes
    pub is_dir: bool,
    pub size: Option<u64>,
    pub children: Option<Vec<FileNode>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectContextInfo {
    pub root_path: String,
    pub name: String,
    pub project_type: String,
    pub detected_ecosystems: Vec<String>,
    pub has_agents_md: bool,
    pub agents_md_content: Option<String>,
    pub file_count: usize,
    pub top_level_entries: Vec<String>,
}

/// Resolves a user/agent-supplied path inside `workspace_root`, rejecting any escape outside the workspace.
pub fn resolve_workspace_path(workspace_root: &Path, rel_or_abs: &str) -> AppResult<PathBuf> {
    let trimmed = rel_or_abs.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Ok(workspace_root.canonicalize().unwrap_or_else(|_| workspace_root.to_path_buf()));
    }

    let root_canon = workspace_root
        .canonicalize()
        .map_err(|e| AppError::NotFound(format!("Workspace root invalid: {e}")))?;

    let candidate = Path::new(trimmed);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root_canon.join(candidate)
    };

    // Normalize lexical components cleanly even if the target file does not exist yet
    let normalized = normalize_path(&joined);
    if !normalized.starts_with(&root_canon) {
        return Err(AppError::Security(format!(
            "Path '{trimmed}' escapes workspace boundary '{}'",
            root_canon.display()
        )));
    }

    // If the parent or file already exists on disk, verify canonical symlink target is also inside workspace
    if normalized.exists() {
        let real = normalized.canonicalize()?;
        if !real.starts_with(&root_canon) {
            return Err(AppError::Security(format!(
                "Symlink target for '{trimmed}' resolves outside workspace boundary"
            )));
        }
        return Ok(real);
    }

    // Check deepest existing ancestor
    let mut ancestor = normalized.parent();
    while let Some(p) = ancestor {
        if p.exists() {
            let real_anc = p.canonicalize()?;
            if !real_anc.starts_with(&root_canon) {
                return Err(AppError::Security(format!(
                    "Ancestor path for '{trimmed}' resolves outside workspace boundary"
                )));
            }
            break;
        }
        ancestor = p.parent();
    }

    Ok(normalized)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(c) => out.push(c),
        }
    }
    out
}

pub fn to_rel_slash(root: &Path, full: &Path) -> String {
    let root_c = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let full_c = full.canonicalize().unwrap_or_else(|_| full.to_path_buf());
    full_c
        .strip_prefix(&root_c)
        .unwrap_or(full)
        .to_string_lossy()
        .replace('\\', "/")
}

pub fn detect_ecosystems(root: &Path) -> (String, Vec<String>) {
    let mut ecosystems = Vec::new();
    let checks = [
        ("src-tauri/Cargo.toml", "Tauri + Rust"),
        ("Cargo.toml", "Rust (Cargo)"),
        ("package.json", "Node.js / TypeScript"),
        ("tsconfig.json", "TypeScript"),
        ("pyproject.toml", "Python (pyproject)"),
        ("requirements.txt", "Python"),
        ("go.mod", "Go"),
        ("pom.xml", "Java (Maven)"),
        ("build.gradle", "Java/Kotlin (Gradle)"),
        ("CMakeLists.txt", "C/C++ (CMake)"),
        ("Makefile", "Make"),
    ];

    for (marker, label) in checks {
        if root.join(marker).exists() {
            ecosystems.push(label.to_string());
        }
    }

    if ecosystems.is_empty() {
        // Fallback: inspect file extensions at shallow depth
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for entry in WalkBuilder::new(root).max_depth(Some(2)).build().flatten() {
            if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
                    *counts.entry(ext.to_lowercase()).or_default() += 1;
                }
            }
        }
        let primary = counts
            .into_iter()
            .max_by_key(|(_, c)| *c)
            .map(|(ext, _)| format!("General ({ext})"))
            .unwrap_or_else(|| "Empty / General Workspace".to_string());
        return (primary, vec![]);
    }

    let primary = ecosystems[0].clone();
    (primary, ecosystems)
}

pub fn inspect_project_context(root: &Path) -> AppResult<ProjectContextInfo> {
    if !root.exists() || !root.is_dir() {
        return Err(AppError::NotFound(format!(
            "Workspace folder does not exist: {}",
            root.display()
        )));
    }

    let (project_type, detected_ecosystems) = detect_ecosystems(root);
    let agents_path = root.join("AGENTS.md");
    let has_agents_md = agents_path.is_file();
    let agents_md_content = if has_agents_md {
        std::fs::read_to_string(&agents_path)
            .ok()
            .map(|s| s.chars().take(12_000).collect())
    } else {
        None
    };

    let mut file_count = 0usize;
    for entry in WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git" && name != "node_modules" && name != "target"
        })
        .build()
        .flatten()
    {
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            file_count += 1;
            if file_count >= 50_000 {
                break;
            }
        }
    }

    let mut top_level_entries = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(root) {
        for item in read_dir.flatten() {
            let name = item.file_name().to_string_lossy().to_string();
            if name == ".git" {
                continue;
            }
            if item.path().is_dir() {
                top_level_entries.push(format!("{name}/"));
            } else {
                top_level_entries.push(name);
            }
        }
    }
    top_level_entries.sort();

    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Workspace")
        .to_string();

    Ok(ProjectContextInfo {
        root_path: root.to_string_lossy().to_string(),
        name,
        project_type,
        detected_ecosystems,
        has_agents_md,
        agents_md_content,
        file_count,
        top_level_entries,
    })
}

pub fn list_directory_tree(root: &Path, max_depth: usize, max_entries: usize) -> AppResult<Vec<FileNode>> {
    if !root.exists() {
        return Err(AppError::NotFound(format!("Path does not exist: {}", root.display())));
    }
    let mut count = 0usize;
    build_tree_recursive(root, root, 0, max_depth, &mut count, max_entries)
}

fn build_tree_recursive(
    workspace_root: &Path,
    dir: &Path,
    depth: usize,
    max_depth: usize,
    count: &mut usize,
    max_entries: usize,
) -> AppResult<Vec<FileNode>> {
    if depth > max_depth || *count >= max_entries {
        return Ok(Vec::new());
    }
    let mut dirs = Vec::new();
    let mut files = Vec::new();

    let entries = std::fs::read_dir(dir)?;
    for entry in entries.flatten() {
        if *count >= max_entries {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" || name == "node_modules" || name == "target" || name == ".next" || name == "dist" {
            continue;
        }
        let path = entry.path();
        let is_dir = path.is_dir();
        let rel = to_rel_slash(workspace_root, &path);
        *count += 1;

        if is_dir {
            let children = if depth < max_depth {
                Some(build_tree_recursive(
                    workspace_root,
                    &path,
                    depth + 1,
                    max_depth,
                    count,
                    max_entries,
                )?)
            } else {
                None
            };
            dirs.push(FileNode {
                name,
                path: rel,
                is_dir: true,
                size: None,
                children,
            });
        } else {
            let size = entry.metadata().ok().map(|m| m.len());
            files.push(FileNode {
                name,
                path: rel,
                is_dir: false,
                size,
                children: None,
            });
        }
    }

    dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    dirs.extend(files);
    Ok(dirs)
}

#[derive(Default)]
pub struct WorkspaceWatcherState {
    watcher: Mutex<Option<RecommendedWatcher>>,
}

impl WorkspaceWatcherState {
    pub fn watch(&self, root: &Path, app: AppHandle) -> AppResult<()> {
        let mut guard = self
            .watcher
            .lock()
            .map_err(|_| AppError::Other("Watcher lock poisoned".to_string()))?;
        *guard = None;

        let root_str = root.to_string_lossy().to_string();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res {
                let interesting = event.paths.iter().any(|p| {
                    let s = p.to_string_lossy();
                    !s.contains(".git")
                        && !s.contains("node_modules")
                        && !s.contains("\\target\\")
                        && !s.contains("/target/")
                });
                if interesting {
                    let _ = app.emit("workspace_changed", &root_str);
                }
            }
        })
        .map_err(|e| AppError::Other(format!("Failed to start file watcher: {e}")))?;

        watcher
            .watch(root, RecursiveMode::Recursive)
            .map_err(|e| AppError::Other(format!("Failed to watch directory: {e}")))?;

        *guard = Some(watcher);
        Ok(())
    }
}
