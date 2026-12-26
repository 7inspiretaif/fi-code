use crate::ai::ollama::OllamaClient;
use crate::database::{CodeChunkRecord, Database};
use crate::error::AppResult;
use crate::project::to_rel_slash;
use chrono::Utc;
use ignore::WalkBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use uuid::Uuid;

const CHUNK_LINES: usize = 60;
const CHUNK_OVERLAP: usize = 10;
const MAX_FILE_BYTES: u64 = 512 * 1024;
const EMBED_BATCH_SIZE: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagStatus {
    pub indexed_files: usize,
    pub chunk_count: usize,
    pub embedding_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagIndexReport {
    pub files_scanned: usize,
    pub files_indexed: usize,
    pub files_skipped: usize,
    pub files_removed: usize,
    pub chunks_stored: usize,
    pub embedding_model: Option<String>,
    pub used_embeddings: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RagSearchResult {
    pub rel_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub score: f32,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSymbolItem {
    pub name: String,
    pub kind: String,
    pub file: String,
    pub line: usize,
}

/// Computes cosine similarity between two equal-length float vectors.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut norm_a = 0.0f32;
    let mut norm_b = 0.0f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        norm_a += x * x;
        norm_b += y * y;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 {
        0.0
    } else {
        dot / denom
    }
}

/// Splits source text into overlapping line-bounded chunks suitable for embedding & search.
pub fn chunk_text(text: &str, chunk_lines: usize, overlap: usize) -> Vec<(usize, usize, String)> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let size = chunk_lines.max(1);
    let step = size.saturating_sub(overlap).max(1);
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < lines.len() {
        let end = (start + size).min(lines.len());
        let body = lines[start..end].join("\n");
        if !body.trim().is_empty() {
            chunks.push((start + 1, end, body));
        }
        if end == lines.len() {
            break;
        }
        start += step;
    }
    chunks
}

fn is_indexable_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_lowercase().as_str(),
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "py"
            | "go"
            | "java"
            | "kt"
            | "cs"
            | "c"
            | "cpp"
            | "h"
            | "hpp"
            | "rb"
            | "php"
            | "sql"
            | "toml"
            | "yaml"
            | "yml"
            | "json"
            | "md"
            | "css"
            | "html"
            | "sh"
            | "ps1"
    )
}

fn compute_file_hash(meta_len: u64, bytes: &[u8]) -> String {
    // Fast deterministic FNV-1a 64-bit hash + byte length
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{meta_len}:{hash:016x}")
}

/// Resolves which Ollama embedding model to use (configured or auto-detected).
pub async fn resolve_embedding_model(
    db: &Database,
    ollama: &OllamaClient,
) -> Option<String> {
    if let Ok(settings) = db.get_global_settings() {
        if let Some(m) = settings.embedding_model.filter(|s| !s.trim().is_empty()) {
            return Some(m);
        }
    }
    if let Ok(models) = ollama.list_models().await {
        if let Some(found) = models.into_iter().find(|m| m.capabilities.embedding) {
            return Some(found.name);
        }
    }
    None
}

/// Incrementally indexes all source files in `workspace_root` into `code_chunks`.
/// If `embedding_model` is provided, calls Ollama `/api/embed`; otherwise stores text chunks for keyword search fallback.
pub async fn index_workspace(
    db: &Database,
    ollama: &OllamaClient,
    project_id: &str,
    workspace_root: &Path,
    embedding_model: Option<String>,
) -> AppResult<RagIndexReport> {
    let existing = db.get_indexed_file_hashes(project_id)?;
    let mut seen_paths = HashSet::new();

    let mut files_scanned = 0usize;
    let mut files_indexed = 0usize;
    let mut files_skipped = 0usize;
    let mut used_embeddings = embedding_model.is_some();

    let walker = WalkBuilder::new(workspace_root)
        .hidden(true)
        .git_ignore(true)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | "node_modules" | "target" | "dist" | "build" | ".next" | "__pycache__"
            )
        })
        .build();

    let now = Utc::now().to_rfc3339();

    for entry in walker.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_indexable_extension(path) {
            continue;
        }
        let Ok(meta) = path.metadata() else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        files_scanned += 1;
        let rel = to_rel_slash(workspace_root, path);
        seen_paths.insert(rel.clone());

        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if bytes.iter().take(1024).any(|&b| b == 0) {
            continue;
        }
        let hash = compute_file_hash(meta.len(), &bytes);

        if let Some((old_hash, old_model)) = existing.get(&rel) {
            if old_hash == &hash && old_model == &embedding_model {
                files_skipped += 1;
                continue;
            }
        }

        let text = String::from_utf8_lossy(&bytes);
        let raw_chunks = chunk_text(&text, CHUNK_LINES, CHUNK_OVERLAP);
        if raw_chunks.is_empty() {
            let _ = db.delete_project_file_chunks(project_id, &rel);
            continue;
        }

        let mut embeddings: Vec<Option<Vec<f32>>> = vec![None; raw_chunks.len()];
        if let Some(ref model) = embedding_model {
            let inputs: Vec<String> = raw_chunks
                .iter()
                .map(|(s, e, body)| format!("File: {rel} (lines {s}-{e})\n{body}"))
                .collect();
            let mut offset = 0usize;
            for batch in inputs.chunks(EMBED_BATCH_SIZE) {
                match ollama.embed(model, batch.to_vec()).await {
                    Ok(vecs) if vecs.len() == batch.len() => {
                        for (i, v) in vecs.into_iter().enumerate() {
                            embeddings[offset + i] = Some(v);
                        }
                    }
                    _ => {
                        used_embeddings = false;
                    }
                }
                offset += batch.len();
            }
        }

        let records: Vec<CodeChunkRecord> = raw_chunks
            .into_iter()
            .zip(embeddings.into_iter())
            .map(|((start_line, end_line, content), emb)| CodeChunkRecord {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                rel_path: rel.clone(),
                start_line,
                end_line,
                content,
                file_hash: hash.clone(),
                embedding: emb.clone(),
                model_name: if emb.is_some() {
                    embedding_model.clone()
                } else {
                    None
                },
                updated_at: now.clone(),
            })
            .collect();

        db.replace_file_chunks(project_id, &rel, &records)?;
        files_indexed += 1;
    }

    let mut files_removed = 0usize;
    for old_rel in existing.keys() {
        if !seen_paths.contains(old_rel) {
            let _ = db.delete_project_file_chunks(project_id, old_rel);
            files_removed += 1;
        }
    }

    let (_, chunks_stored) = db.count_project_chunks(project_id)?;

    Ok(RagIndexReport {
        files_scanned,
        files_indexed,
        files_skipped,
        files_removed,
        chunks_stored,
        embedding_model,
        used_embeddings,
    })
}

/// Scores chunks by keyword overlap as a reliable fallback when embeddings aren't available.
pub fn keyword_score(query: &str, content: &str, rel_path: &str) -> f32 {
    let q_lower = query.to_lowercase();
    let terms: Vec<&str> = q_lower
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .collect();
    if terms.is_empty() {
        return 0.0;
    }
    let body_lower = content.to_lowercase();
    let path_lower = rel_path.to_lowercase();
    let mut score = 0.0f32;
    for term in &terms {
        if body_lower.contains(term) {
            score += 1.0;
            // Small boost for multiple occurrences
            let count = body_lower.matches(term).count().min(5) as f32;
            score += (count - 1.0) * 0.15;
        }
        if path_lower.contains(term) {
            score += 0.8;
        }
    }
    score / (terms.len() as f32)
}

/// Ranks chunks against a query embedding (cosine similarity) or falls back to keyword search.
pub fn rank_chunks(
    chunks: &[CodeChunkRecord],
    query: &str,
    query_embedding: Option<&[f32]>,
    top_k: usize,
) -> Vec<RagSearchResult> {
    let mut scored: Vec<RagSearchResult> = chunks
        .iter()
        .filter_map(|c| {
            let score = match (query_embedding, c.embedding.as_deref()) {
                (Some(qe), Some(ce)) if qe.len() == ce.len() => cosine_similarity(qe, ce),
                _ => keyword_score(query, &c.content, &c.rel_path),
            };
            if score <= 0.0 {
                return None;
            }
            let snippet: String = c.content.chars().take(600).collect();
            Some(RagSearchResult {
                rel_path: c.rel_path.clone(),
                start_line: c.start_line,
                end_line: c.end_line,
                score,
                snippet,
            })
        })
        .collect();

    scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(top_k.clamp(1, 30));
    scored
}

/// Performs semantic search (using Ollama `/api/embed` when available, otherwise keyword fallback).
pub async fn semantic_search(
    db: &Database,
    ollama: &OllamaClient,
    project_id: &str,
    workspace_root: &Path,
    query: &str,
    top_k: usize,
) -> AppResult<Vec<RagSearchResult>> {
    let (indexed_files, _) = db.count_project_chunks(project_id)?;
    let emb_model = resolve_embedding_model(db, ollama).await;

    // Auto-index on first search if empty
    if indexed_files == 0 {
        let _ = index_workspace(db, ollama, project_id, workspace_root, emb_model.clone()).await;
    }

    let chunks = db.list_project_chunks(project_id)?;
    let query_vec = if let Some(ref model) = emb_model {
        match ollama.embed(model, vec![query.to_string()]).await {
            Ok(mut vecs) => vecs.pop(),
            Err(_) => None,
        }
    } else {
        None
    };

    Ok(rank_chunks(&chunks, query, query_vec.as_deref(), top_k))
}

/// Synchronous keyword-only search helper for the agent tool registry when called without async Ollama embedding.
pub fn tool_semantic_search_sync(
    db: &Database,
    workspace_root: &Path,
    args: &Value,
) -> AppResult<Value> {
    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let top_k = args
        .get("top_k")
        .and_then(|v| v.as_u64())
        .unwrap_or(8) as usize;
    if query.is_empty() {
        return Ok(json!({ "error": "query is required" }));
    }

    let root_key = workspace_root.to_string_lossy().to_string();
    let project_id = db
        .list_recent_projects(50)
        .ok()
        .and_then(|list| {
            list.into_iter()
                .find(|p| p.root_path == root_key)
                .map(|p| p.id)
        })
        .unwrap_or_else(|| root_key.clone());

    let chunks = db.list_project_chunks(&project_id).unwrap_or_default();
    if !chunks.is_empty() {
        let results = rank_chunks(&chunks, query, None, top_k);
        return Ok(json!({
            "query": query,
            "mode": "indexed_chunks",
            "count": results.len(),
            "results": results
        }));
    }

    // Fallback: quick on-the-fly chunk scan
    let mut temp_chunks = Vec::new();
    let walker = WalkBuilder::new(workspace_root)
        .hidden(true)
        .git_ignore(true)
        .max_depth(Some(5))
        .build();
    for entry in walker.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_indexable_extension(path) {
            continue;
        }
        let Ok(txt) = std::fs::read_to_string(path) else {
            continue;
        };
        let rel = to_rel_slash(workspace_root, path);
        for (start_line, end_line, content) in chunk_text(&txt, CHUNK_LINES, CHUNK_OVERLAP) {
            temp_chunks.push(CodeChunkRecord {
                id: String::new(),
                project_id: project_id.clone(),
                rel_path: rel.clone(),
                start_line,
                end_line,
                content,
                file_hash: String::new(),
                embedding: None,
                model_name: None,
                updated_at: String::new(),
            });
        }
    }
    let results = rank_chunks(&temp_chunks, query, None, top_k);
    Ok(json!({
        "query": query,
        "mode": "keyword_fallback",
        "count": results.len(),
        "results": results
    }))
}

/// Lists top-level symbols across the workspace for `@symbol:` autocomplete.
pub fn list_workspace_symbols(
    workspace_root: &Path,
    query: Option<&str>,
    limit: usize,
) -> Vec<WorkspaceSymbolItem> {
    let re_rs = Regex::new(
        r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(fn|struct|enum|trait|mod|type)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )
    .unwrap();
    let re_ts = Regex::new(
        r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(function|class|interface|type|const)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )
    .unwrap();
    let re_py = Regex::new(r"^\s*(?:async\s+)?(def|class)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap();

    let q_lower = query.unwrap_or("").trim().to_lowercase();
    let mut results = Vec::new();
    let mut seen: HashMap<String, bool> = HashMap::new();

    let walker = WalkBuilder::new(workspace_root)
        .hidden(true)
        .git_ignore(true)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                ".git" | "node_modules" | "target" | "dist" | "build"
            )
        })
        .build();

    for entry in walker.flatten() {
        if results.len() >= limit {
            break;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let re = match ext.as_str() {
            "rs" => &re_rs,
            "ts" | "tsx" | "js" | "jsx" => &re_ts,
            "py" => &re_py,
            _ => continue,
        };
        let Ok(txt) = std::fs::read_to_string(path) else {
            continue;
        };
        let rel = to_rel_slash(workspace_root, path);
        for (idx, line) in txt.lines().enumerate() {
            if let Some(cap) = re.captures(line) {
                let kind = cap[1].to_string();
                let name = cap[2].to_string();
                if !q_lower.is_empty() && !name.to_lowercase().contains(&q_lower) {
                    continue;
                }
                let key = format!("{rel}:{name}");
                if seen.contains_key(&key) {
                    continue;
                }
                seen.insert(key, true);
                results.push(WorkspaceSymbolItem {
                    name,
                    kind,
                    file: rel.clone(),
                    line: idx + 1,
                });
                if results.len() >= limit {
                    break;
                }
            }
        }
    }

    results
}
