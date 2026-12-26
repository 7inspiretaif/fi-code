use crate::ai::models::{OllamaChatMessage, OllamaToolCall, OllamaToolFunctionCall};
use crate::ai::ollama::OllamaClient;
use crate::config::{AgentMode, EffectiveConfig};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::Notify;

pub fn mode_instructions(mode: &AgentMode) -> &'static str {
    match mode {
        AgentMode::Auto => {
            "MODE: AUTO (Adaptive)\n\
             Automatically adapts execution rules to the user's request."
        }
        AgentMode::Agent => {
            "MODE: AGENT (Autonomous Execution)\n\
             You may explore the workspace, create/update/edit files, run builds/tests, and inspect git.\n\
             Follow this workflow:\n\
             1. Inspect relevant files and project structure before editing.\n\
             2. For multi-step tasks, call `update_task_plan` to track progress.\n\
             3. Apply targeted edits (`edit_file` / `write_file`).\n\
             4. Verify changes using `run_build` or `run_tests`.\n\
             5. Only report success for checks you actually observed passing after your final edit."
        }
        AgentMode::Plan => {
            "MODE: PLAN (Read-Only Analysis & Architecture)\n\
             You MUST NOT modify any files or run mutating commands.\n\
             Inspect the codebase thoroughly using read-only tools, call `update_task_plan` with a clear step-by-step plan, and present a detailed implementation plan with exact file paths, architecture notes, and verification steps."
        }
        AgentMode::Ask => {
            "MODE: ASK (Codebase Q&A)\n\
             You MUST NOT modify any files. Inspect relevant files and symbols to answer the user's question accurately, citing file paths and line numbers you observed."
        }
        AgentMode::Debug => {
            "MODE: DEBUG (Root-Cause Investigation & Fix)\n\
             1. Reproduce or inspect errors using `run_build`, `run_tests`, or `analyze_errors`.\n\
             2. Read the failing code and surrounding callers.\n\
             3. Identify the root cause before editing.\n\
             4. Apply a minimal fix and re-run verification to confirm the bug is resolved."
        }
        AgentMode::Review => {
            "MODE: REVIEW (Code Review)\n\
             You MUST NOT modify any files.\n\
             Inspect `git_status`, `git_diff`, and relevant files to identify bugs, edge cases, maintainability issues, performance bottlenecks, and security vulnerabilities. Group findings by severity with exact file paths and line numbers."
        }
    }
}

/// Parses fallback structured tool calls when a model does not emit native `tool_calls`.
/// Supports:
/// 1. `<tool_call>{"name": "...", "arguments": {...}}</tool_call>`
/// 2. ```json\n{"name": "...", "arguments": {...}}\n``` or `{"tool": "...", "arguments": {...}}`
pub fn parse_fallback_tool_calls(text: &str) -> (Vec<OllamaToolCall>, Vec<String>) {
    let mut calls = Vec::new();
    let mut parse_errors = Vec::new();

    let tag_re = Regex::new(r"(?s)<tool_call>\s*(.*?)\s*</tool_call>").unwrap();
    for cap in tag_re.captures_iter(text) {
        let raw = cap[1].trim();
        match parse_tool_json(raw) {
            Ok(tc) => calls.push(tc),
            Err(e) => parse_errors.push(e),
        }
    }

    if !calls.is_empty() || !parse_errors.is_empty() {
        return (calls, parse_errors);
    }

    // Also inspect ```json ... ``` or ```tool ... ``` blocks if no <tool_call> tag was used
    let fence_re = Regex::new(r"(?s)```(?:json|tool|tool_call)?\s*(\{.*?\})\s*```").unwrap();
    for cap in fence_re.captures_iter(text) {
        let raw = cap[1].trim();
        if raw.contains("\"arguments\"") && (raw.contains("\"name\"") || raw.contains("\"tool\"")) {
            match parse_tool_json(raw) {
                Ok(tc) => calls.push(tc),
                Err(e) => parse_errors.push(e),
            }
        }
    }

    (calls, parse_errors)
}

fn parse_tool_json(raw: &str) -> Result<OllamaToolCall, String> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| format!("Invalid tool_call JSON ({e}): {raw}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "tool_call must be a JSON object".to_string())?;

    let name = obj
        .get("name")
        .or_else(|| obj.get("tool"))
        .and_then(|v| v.as_str())
        .ok_or_else(|| "tool_call object missing 'name' string".to_string())?
        .to_string();

    let arguments = obj
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    if !arguments.is_object() {
        return Err(format!("tool_call '{name}' arguments must be a JSON object"));
    }

    Ok(OllamaToolCall {
        id: None,
        call_type: Some("function".to_string()),
        function: OllamaToolFunctionCall { name, arguments },
    })
}

pub fn build_fallback_tool_instructions(tool_catalog: &str) -> String {
    format!(
        "TOOL CALLING PROTOCOL (Fallback Mode):\n\
         This model uses structured text tool calling. When you need to call a tool, output ONLY valid JSON wrapped in <tool_call> tags, one per call:\n\
         <tool_call>\n\
         {{\"name\": \"tool_name\", \"arguments\": {{\"param\": \"value\"}}}}\n\
         </tool_call>\n\
         Wait for the tool output before proceeding. Do NOT fabricate tool outputs.\n\n\
         {tool_catalog}"
    )
}

#[derive(Debug, Clone)]
pub struct AutoModeResolution {
    pub mode: AgentMode,
    pub reason: String,
}

/// Fast heuristic mode classifier supporting English and Indonesian prompts.
/// Returns `Some(...)` when intent is clear, or `None` when ambiguous (so Ollama can classify).
pub fn heuristic_classify_mode(prompt: &str, has_workspace: bool) -> Option<AutoModeResolution> {
    let p = prompt.to_lowercase();

    let has_any = |needles: &[&str]| needles.iter().any(|n| p.contains(n));

    let wants_write = has_any(&[
        "create ", "build ", "implement", "write ", "add ", "edit ", "modify ",
        "refactor", "update ", "delete ", "remove ", "rename ", "generate ",
        "buat ", "buatkan", "tambah", "tambahkan", "ubah ", "modifikasi", "hapus ",
        "bangun ", "perbaiki", "fix ", "patch ", "install ", "setup ",
    ]);

    let is_review = has_any(&[
        "code review", "review ", "audit ", "security check", "tinjau", "cek keamanan",
        "inspect pr", "review diff", "cari celah",
    ]) && !wants_write;
    if is_review {
        return Some(AutoModeResolution {
            mode: AgentMode::Review,
            reason: "Detected code review / audit request".to_string(),
        });
    }

    let is_plan = has_any(&[
        "create a plan", "implementation plan", "make a plan", "plan how",
        "without modifying", "without editing", "design only", "architecture plan",
        "buat rencana", "buatkan rencana", "rencanakan", "tanpa mengubah", "rancangan",
    ]);
    if is_plan {
        return Some(AutoModeResolution {
            mode: AgentMode::Plan,
            reason: "Detected read-only planning / architecture request".to_string(),
        });
    }

    let is_debug = has_any(&[
        "error", "exception", "traceback", "stack trace", "panic", "crash",
        "broken", "failing", "failed", "bug", "doesn't compile", "compile error",
        "gagal", "rusak", "debug", "troubleshoot", "kenapa gagal",
    ]);
    if is_debug && has_workspace {
        return Some(AutoModeResolution {
            mode: AgentMode::Debug,
            reason: "Detected error / debugging investigation".to_string(),
        });
    }

    if !has_workspace && !wants_write {
        return Some(AutoModeResolution {
            mode: AgentMode::Ask,
            reason: "No workspace open; using read-only Q&A / browsing mode".to_string(),
        });
    }

    let is_question = has_any(&[
        "what is", "how does", "how do", "why does", "explain", "describe ",
        "where is", "show me", "summarize", "tell me", "search ", "look up",
        "apa itu", "bagaimana", "kenapa ", "mengapa", "jelaskan", "dimana",
        "tunjukkan", "cari tahu", "bandingkan",
    ]) && !wants_write;
    if is_question || (p.trim_end().ends_with('?') && !wants_write) {
        return Some(AutoModeResolution {
            mode: AgentMode::Ask,
            reason: "Detected read-only question / lookup".to_string(),
        });
    }

    if wants_write && has_workspace {
        return Some(AutoModeResolution {
            mode: AgentMode::Agent,
            reason: "Detected implementation / modification task".to_string(),
        });
    }

    None
}

/// Resolves `AgentMode::Auto` using fast heuristics first, then a lightweight Ollama classification
/// when the prompt intent is ambiguous.
pub async fn resolve_auto_mode(
    prompt: &str,
    has_workspace: bool,
    ollama: &OllamaClient,
    model_name: &str,
    effective_cfg: &EffectiveConfig,
    cancel_notify: Arc<Notify>,
) -> AutoModeResolution {
    if let Some(res) = heuristic_classify_mode(prompt, has_workspace) {
        return res;
    }

    // Lightweight model-assisted intent classification for ambiguous prompts
    let mut cls_cfg = effective_cfg.clone();
    cls_cfg.generation.temperature = Some(0.0);
    cls_cfg.generation.num_predict = Some(24);
    cls_cfg.resources.num_ctx = Some(
        cls_cfg.resources.num_ctx.unwrap_or(4096).min(4096),
    );

    let msgs = vec![
        OllamaChatMessage {
            role: "system".to_string(),
            content: "Classify the user's coding request into exactly ONE word from: agent, plan, ask, debug, review.\n\
                      - agent: create, edit, refactor, build, or modify code/files\n\
                      - plan: design or plan without modifying files\n\
                      - ask: explain, answer question, or search web/docs\n\
                      - debug: investigate or fix an error/bug/crash\n\
                      - review: review code for bugs, security, or quality\n\
                      Reply with only that single lowercase word."
                .to_string(),
            thinking: None,
            images: None,
            tool_calls: None,
            tool_name: None,
        },
        OllamaChatMessage {
            role: "user".to_string(),
            content: prompt.chars().take(600).collect(),
            thinking: None,
            images: None,
            tool_calls: None,
            tool_name: None,
        },
    ];

    if let Ok(res) = ollama
        .chat_stream(model_name, msgs, None, &cls_cfg, cancel_notify, |_, _| {})
        .await
    {
        let lower = res.content.trim().to_lowercase();
        let word = lower
            .split(|c: char| !c.is_ascii_alphabetic())
            .find(|w| matches!(*w, "agent" | "plan" | "ask" | "debug" | "review"));
        if let Some(w) = word {
            let mut mode = AgentMode::from_str(w);
            if !has_workspace && mode.allows_writes() {
                mode = AgentMode::Ask;
            }
            return AutoModeResolution {
                mode: mode.clone(),
                reason: format!("Model auto-routed request to '{}' mode", mode.as_str()),
            };
        }
    }

    if has_workspace {
        AutoModeResolution {
            mode: AgentMode::Agent,
            reason: "Defaulted to autonomous Agent mode for workspace".to_string(),
        }
    } else {
        AutoModeResolution {
            mode: AgentMode::Ask,
            reason: "Defaulted to Ask mode (no workspace open)".to_string(),
        }
    }
}
