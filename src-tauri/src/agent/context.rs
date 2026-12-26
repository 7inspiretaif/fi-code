use crate::agent::planner::{build_fallback_tool_instructions, mode_instructions};
use crate::ai::models::{OllamaChatMessage, OllamaToolCall};
use crate::ai::ollama::OllamaClient;
use crate::config::{AgentMode, EffectiveConfig, PermissionLevel};
use crate::database::{ConversationRecord, Database, MessageRecord};
use crate::error::AppResult;
use crate::plugins::ActivePluginTool;
use crate::project::inspect_project_context;
use crate::tools::registry::ToolRegistry;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Notify;

pub fn build_protected_agent_system_prompt(
    workspace_root: Option<&Path>,
    mode: &AgentMode,
    permission_level: &PermissionLevel,
    native_tools_supported: bool,
    web_browsing_enabled: bool,
    plugin_tools: &[ActivePluginTool],
    plugin_skills: &[(String, String)],
    registry: &ToolRegistry,
    effective_cfg: &EffectiveConfig,
    summary: Option<&str>,
) -> String {
    let mut sections = Vec::new();

    // 1. Immutable FI Code Core Agent Instructions (cannot be overwritten by user prompt customization)
    sections.push(format!(
        "SYSTEM IDENTITY & SAFETY BOUNDARIES (FI Code Engine):\n\
         - You are FI Code, a local autonomous coding agent running inside the user's workspace.\n\
         - Workspace operations are strictly sandboxed to the active workspace directory.\n\
         - Active Permission Level: {}.\n\
         - Never claim a task, build, or test succeeded if any tool failed or was denied.\n\
         - Never fabricate file contents or command output.\n\
         - Use tools selectively; read targeted line ranges instead of dumping huge files.",
        permission_level.as_str()
    ));

    // 2. Mode rules + Web Browsing capability note
    let mut mode_sec = mode_instructions(mode).to_string();
    if web_browsing_enabled {
        mode_sec.push_str(
            "\n\nWEB BROWSING ENABLED:\n\
             You have `web_search` and `fetch_webpage` tools available to look up documentation, library APIs, error explanations, and up-to-date technical references online when needed. Always cite the URLs you fetched."
        );
    }
    sections.push(mode_sec);

    // 3. Workspace context + AGENTS.md
    if let Some(root) = workspace_root {
        if let Ok(ctx) = inspect_project_context(root) {
            let mut ws_sec = format!(
                "ACTIVE WORKSPACE:\n\
                 - Name: {}\n\
                 - Root: {}\n\
                 - Detected Type: {}\n\
                 - Ecosystems: {}\n\
                 - Files: {}\n\
                 - Top-level: {}",
                ctx.name,
                ctx.root_path,
                ctx.project_type,
                if ctx.detected_ecosystems.is_empty() {
                    "none".to_string()
                } else {
                    ctx.detected_ecosystems.join(", ")
                },
                ctx.file_count,
                ctx.top_level_entries.join(", ")
            );
            if let Some(agents_md) = ctx.agents_md_content {
                ws_sec.push_str(&format!(
                    "\n\nPROJECT INSTRUCTIONS (from AGENTS.md):\n{agents_md}"
                ));
            }
            sections.push(ws_sec);
        }
    } else {
        sections.push(
            "ACTIVE WORKSPACE: None selected. Workspace file/git/terminal tools are unavailable until the user opens a project folder."
                .to_string(),
        );
    }

    // 4. Fallback tool catalog if model does not support native tool calling
    if !native_tools_supported {
        let catalog = registry.fallback_prompt_catalog_with_plugins(
            mode,
            workspace_root.is_some(),
            web_browsing_enabled,
            plugin_tools,
        );
        sections.push(build_fallback_tool_instructions(&catalog));
    }

    // 5. Configurable Behavioral System Prompt + Enabled Plugin Skills/Rules (separate from protected safety layer)
    let mut behavioral_blocks = Vec::new();
    if !effective_cfg.behavioral_system_prompt.trim().is_empty() {
        behavioral_blocks.push(format!(
            "USER / MODEL BEHAVIORAL INSTRUCTIONS:\n{}",
            effective_cfg.behavioral_system_prompt.trim()
        ));
    }
    if !plugin_skills.is_empty() {
        let joined = plugin_skills
            .iter()
            .map(|(_, doc)| doc.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        behavioral_blocks.push(format!("ENABLED PLUGIN SKILLS & RULES:\n{joined}"));
    }
    if !behavioral_blocks.is_empty() {
        sections.push(behavioral_blocks.join("\n\n"));
    }

    // 6. Prior compacted summary if conversation exceeded context threshold
    if let Some(s) = summary.filter(|x| !x.trim().is_empty()) {
        sections.push(format!(
            "EARLIER CONVERSATION SUMMARY (compacted context):\n{s}"
        ));
    }

    sections.join("\n\n---\n\n")
}

pub fn estimate_tokens(text: &str) -> usize {
    (text.chars().count() as f64 / 3.6).ceil() as usize
}

/// Strips any `data:image/...;base64,` prefix so Ollama receives raw base64 bytes.
pub fn normalize_base64_image(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some((_, rest)) = trimmed.split_once(";base64,") {
        rest.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// Extracts base64 images from `attachments_json`, supporting both the legacy
/// `["path1", "path2"]` format and the multimodal `{"files":[...],"images":[...]}` format.
pub fn extract_images_from_attachments(attachments_json: Option<&str>) -> Option<Vec<String>> {
    let raw = attachments_json?;
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let arr = val.get("images")?.as_array()?;
    let imgs: Vec<String> = arr
        .iter()
        .filter_map(|v| v.as_str())
        .map(normalize_base64_image)
        .filter(|s| !s.is_empty())
        .collect();
    if imgs.is_empty() {
        None
    } else {
        Some(imgs)
    }
}

pub fn messages_to_ollama(
    system_prompt: &str,
    history: &[MessageRecord],
    native_tools: bool,
) -> Vec<OllamaChatMessage> {
    let mut out = vec![OllamaChatMessage {
        role: "system".to_string(),
        content: system_prompt.to_string(),
        thinking: None,
        images: None,
        tool_calls: None,
        tool_name: None,
    }];

    for msg in history {
        if msg.role == "tool" {
            if native_tools {
                out.push(OllamaChatMessage {
                    role: "tool".to_string(),
                    content: msg.content.clone(),
                    thinking: None,
                    images: None,
                    tool_calls: None,
                    tool_name: msg.tool_name.clone(),
                });
            } else {
                // In fallback mode, send tool output as a structured user/observation message
                let name = msg.tool_name.as_deref().unwrap_or("tool");
                out.push(OllamaChatMessage {
                    role: "user".to_string(),
                    content: format!("<tool_result name=\"{name}\">\n{}\n</tool_result>", msg.content),
                    thinking: None,
                    images: None,
                    tool_calls: None,
                    tool_name: None,
                });
            }
            continue;
        }

        let tool_calls: Option<Vec<OllamaToolCall>> = msg
            .tool_calls_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .filter(|v: &Vec<OllamaToolCall>| !v.is_empty());

        let images = if msg.role == "user" {
            extract_images_from_attachments(msg.attachments_json.as_deref())
        } else {
            None
        };

        out.push(OllamaChatMessage {
            role: msg.role.clone(),
            content: msg.content.clone(),
            thinking: None,
            images,
            tool_calls: if native_tools { tool_calls } else { None },
            tool_name: None,
        });
    }

    out
}

/// Checks if estimated context usage exceeds threshold and summarizes older turns if needed.
pub async fn maybe_compact_conversation(
    db: &Database,
    ollama: &OllamaClient,
    conv: &ConversationRecord,
    model_name: &str,
    effective_cfg: &EffectiveConfig,
    threshold_ratio: f64,
    cancel_notify: Arc<Notify>,
) -> AppResult<(Option<String>, Vec<MessageRecord>)> {
    let all_msgs = db.list_messages(&conv.id)?;
    let num_ctx = effective_cfg.resources.num_ctx.unwrap_or(16384) as usize;
    let total_tokens: usize = all_msgs
        .iter()
        .map(|m| estimate_tokens(&m.content) + 16)
        .sum();

    let limit = ((num_ctx as f64) * threshold_ratio.clamp(0.4, 0.95)) as usize;
    if total_tokens <= limit || all_msgs.len() <= 8 {
        return Ok((conv.summary.clone(), all_msgs));
    }

    // Keep the most recent 6 messages intact; summarize older ones
    let split_idx = all_msgs.len().saturating_sub(6);
    let older = &all_msgs[..split_idx];
    let recent = all_msgs[split_idx..].to_vec();

    let mut transcript = String::new();
    if let Some(prev) = &conv.summary {
        transcript.push_str(&format!("Previous summary:\n{prev}\n\n"));
    }
    for m in older {
        let excerpt: String = m.content.chars().take(1200).collect();
        transcript.push_str(&format!("[{}]: {}\n", m.role, excerpt));
    }

    let prompt_msgs = vec![
        OllamaChatMessage {
            role: "system".to_string(),
            content: "Summarize the technical conversation concisely. Preserve exact file paths, symbols, decisions, errors, and remaining tasks.".to_string(),
            thinking: None,
            images: None,
            tool_calls: None,
            tool_name: None,
        },
        OllamaChatMessage {
            role: "user".to_string(),
            content: transcript,
            thinking: None,
            images: None,
            tool_calls: None,
            tool_name: None,
        },
    ];

    let summary_text = match ollama
        .chat_stream(model_name, prompt_msgs, None, effective_cfg, cancel_notify, |_, _| {})
        .await
    {
        Ok(res) if !res.content.trim().is_empty() => res.content,
        _ => {
            // Deterministic fallback compaction if model call fails
            older
                .iter()
                .filter(|m| m.role == "user" || m.role == "assistant")
                .map(|m| format!("{}: {}", m.role, m.content.chars().take(180).collect::<String>()))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };

    db.update_conversation_meta(
        &conv.id,
        None,
        None,
        None,
        None,
        None,
        Some(Some(summary_text.clone())),
    )?;

    Ok((Some(summary_text), recent))
}
