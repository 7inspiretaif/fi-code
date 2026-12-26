use crate::agent::context::{
    build_protected_agent_system_prompt, maybe_compact_conversation, messages_to_ollama,
    normalize_base64_image,
};
use crate::agent::planner::{parse_fallback_tool_calls, resolve_auto_mode};
use crate::ai::models::OllamaToolCall;
use crate::ai::ollama::OllamaClient;
use crate::ai::streaming::{
    AgentFinishedEvent, AgentStatusEvent, ModeResolvedEvent, StreamTokenEvent,
};
use crate::config::{resolve_effective_config, AgentMode, EffectiveConfig};
use crate::database::{Database, MessageRecord};
use crate::error::{AppError, AppResult};
use crate::plugins::{collect_active_skill_prompts, collect_active_plugin_tools};
use crate::project::resolve_workspace_path;
use crate::tools::pty::PtySessionManager;
use crate::tools::registry::{ApprovalWaiterMap, ToolExecutionContext, ToolRegistry};
use crate::tools::terminal::LastCommandStore;
use chrono::Utc;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use uuid::Uuid;

pub struct AgentRunParams {
    pub conversation_id: String,
    pub user_prompt: String,
    pub attached_files: Vec<String>,
    pub images: Vec<String>,
    pub workspace_root: Option<PathBuf>,
    pub model_name: String,
}

pub async fn run_agent_loop(
    params: AgentRunParams,
    db: Database,
    ollama: OllamaClient,
    registry: Arc<ToolRegistry>,
    last_cmd_store: LastCommandStore,
    pty_manager: PtySessionManager,
    pending_approvals: ApprovalWaiterMap,
    cancel_notify: Arc<Notify>,
    app_handle: AppHandle,
) -> AppResult<()> {
    let conv = db
        .get_conversation(&params.conversation_id)?
        .ok_or_else(|| AppError::NotFound(format!("Conversation {}", params.conversation_id)))?;

    let global = db.get_global_settings()?;
    let profiles = db.list_profiles()?;
    let model_cfg = db.get_model_config(&params.model_name)?;
    let project = match &conv.project_id {
        Some(pid) => db.get_project(pid)?,
        None => None,
    };

    // Inspect model capabilities & max context from Ollama
    let show_info = ollama.show_model(&params.model_name).await.ok();
    let native_tools_supported = show_info
        .as_ref()
        .map(|s| s.capabilities.native_tools)
        .unwrap_or(false);
    let vision_supported = show_info
        .as_ref()
        .map(|s| s.capabilities.vision)
        .unwrap_or(false);
    let model_max_ctx = show_info.as_ref().and_then(|s| s.context_length);

    let normalized_images: Vec<String> = params
        .images
        .iter()
        .map(|s| normalize_base64_image(s))
        .filter(|s| !s.is_empty())
        .collect();

    if !normalized_images.is_empty() && !vision_supported {
        let warn = format!(
            "Model '{}' does not advertise vision capability. Switch to a vision-capable model (e.g. qwen3.5:4b, llava, gemma3) to analyze attached images.",
            params.model_name
        );
        emit_finished(&app_handle, &conv.id, "failed", Some(warn.clone()));
        return Err(AppError::Validation(warn));
    }

    let effective_cfg: EffectiveConfig = resolve_effective_config(
        &params.model_name,
        &global,
        &profiles,
        model_cfg.as_ref(),
        project.as_ref().and_then(|p| p.default_profile_id.as_deref()),
        project.as_ref().and_then(|p| p.custom_system_prompt.as_deref()),
        Some(&conv.config_overrides),
        model_max_ctx,
    );

    if !effective_cfg.validation_errors.is_empty() {
        let err_msg = format!(
            "Configuration validation failed: {}",
            effective_cfg.validation_errors.join("; ")
        );
        emit_finished(&app_handle, &conv.id, "failed", Some(err_msg.clone()));
        return Err(AppError::Validation(err_msg));
    }

    // Build user content including attached file excerpts if provided
    let mut full_user_content = params.user_prompt.clone();
    if !params.attached_files.is_empty() {
        if let Some(root) = &params.workspace_root {
            let mut attached_blocks = Vec::new();
            for rel in &params.attached_files {
                if let Ok(resolved) = resolve_workspace_path(root, rel) {
                    if let Ok(txt) = std::fs::read_to_string(&resolved) {
                        let excerpt: String = txt.chars().take(12_000).collect();
                        attached_blocks.push(format!("### Attached file: {rel}\n```\n{excerpt}\n```"));
                    }
                }
            }
            if !attached_blocks.is_empty() {
                full_user_content.push_str("\n\n");
                full_user_content.push_str(&attached_blocks.join("\n\n"));
            }
        }
    }

    // Auto-title conversation on first message
    let existing_msgs = db.list_messages(&conv.id)?;
    if existing_msgs.is_empty() && conv.title == "New Conversation" {
        let short_title: String = params
            .user_prompt
            .lines()
            .next()
            .unwrap_or("Conversation")
            .chars()
            .take(48)
            .collect();
        let _ = db.update_conversation_meta(
            &conv.id,
            Some(short_title),
            Some(Some(params.model_name.clone())),
            None,
            None,
            None,
            None,
        );
    } else if conv.model.as_deref() != Some(&params.model_name) {
        let _ = db.update_conversation_meta(
            &conv.id,
            None,
            Some(Some(params.model_name.clone())),
            None,
            None,
            None,
            None,
        );
    }

    // Persist user message
    let user_msg_id = Uuid::new_v4().to_string();
    db.add_message(&MessageRecord {
        id: user_msg_id.clone(),
        conversation_id: conv.id.clone(),
        role: "user".to_string(),
        content: full_user_content,
        thinking: None,
        tool_calls_json: None,
        tool_call_id: None,
        tool_name: None,
        attachments_json: if !normalized_images.is_empty() {
            Some(serde_json::to_string(&json!({
                "files": params.attached_files,
                "images": normalized_images,
            }))?)
        } else if params.attached_files.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&params.attached_files)?)
        },
        metadata_json: None,
        created_at: Utc::now().to_rfc3339(),
    })?;

    // Create a turn checkpoint (pruned later if no files are mutated)
    let checkpoint_id = Uuid::new_v4().to_string();
    let checkpoint_label: String = params
        .user_prompt
        .lines()
        .next()
        .unwrap_or("Agent edit")
        .chars()
        .take(56)
        .collect();
    let _ = db.create_checkpoint(
        &checkpoint_id,
        &conv.id,
        Some(&user_msg_id),
        &checkpoint_label,
    );

    let max_iterations = global.max_agent_iterations.clamp(1, 50);
    let tool_retry_limit = global.tool_retry_limit.min(3);
    let web_browsing_enabled = global.web_browsing_enabled;
    let has_workspace = params.workspace_root.is_some();

    let plugin_tools = collect_active_plugin_tools(
        &db,
        params.workspace_root.as_deref(),
        conv.project_id.as_deref(),
    );
    let plugin_skills = collect_active_skill_prompts(
        &db,
        params.workspace_root.as_deref(),
        conv.project_id.as_deref(),
    );

    let effective_mode = if conv.mode == AgentMode::Auto {
        emit_status(
            &app_handle,
            &conv.id,
            "routing",
            0,
            max_iterations,
            Some("Auto Mode: detecting best workflow mode for your request...".to_string()),
        );
        let resolved = resolve_auto_mode(
            &params.user_prompt,
            has_workspace,
            &ollama,
            &params.model_name,
            &effective_cfg,
            cancel_notify.clone(),
        )
        .await;
        let _ = app_handle.emit(
            "mode_resolved",
            ModeResolvedEvent {
                conversation_id: conv.id.clone(),
                selected_mode: "auto".to_string(),
                resolved_mode: resolved.mode.as_str().to_string(),
                reason: resolved.reason,
            },
        );
        resolved.mode
    } else {
        conv.mode.clone()
    };

    let tools_payload = if native_tools_supported && (has_workspace || web_browsing_enabled || !plugin_tools.is_empty()) {
        Some(registry.ollama_tools_json_with_plugins(
            &effective_mode,
            has_workspace,
            web_browsing_enabled,
            &plugin_tools,
        ))
    } else {
        None
    };

    for iteration in 1..=max_iterations {
        emit_status(
            &app_handle,
            &conv.id,
            "thinking",
            iteration,
            max_iterations,
            Some(format!("Step {iteration}/{max_iterations} — Reasoning with {}", params.model_name)),
        );

        let (compacted_summary, recent_history) = match maybe_compact_conversation(
            &db,
            &ollama,
            &conv,
            &params.model_name,
            &effective_cfg,
            global.context_auto_summarize_threshold,
            cancel_notify.clone(),
        )
        .await
        {
            Ok(v) => v,
            Err(AppError::Cancelled) => {
                emit_finished(&app_handle, &conv.id, "cancelled", None);
                return Err(AppError::Cancelled);
            }
            Err(_) => (conv.summary.clone(), db.list_messages(&conv.id)?),
        };

        let sys_prompt = build_protected_agent_system_prompt(
            params.workspace_root.as_deref(),
            &effective_mode,
            &conv.permission_level,
            native_tools_supported,
            web_browsing_enabled,
            &plugin_tools,
            &plugin_skills,
            &registry,
            &effective_cfg,
            compacted_summary.as_deref(),
        );

        let ollama_messages =
            messages_to_ollama(&sys_prompt, &recent_history, native_tools_supported);

        let msg_id = Uuid::new_v4().to_string();
        let conv_id_clone = conv.id.clone();
        let msg_id_clone = msg_id.clone();
        let app_clone = app_handle.clone();

        let completion = match ollama
            .chat_stream(
                &params.model_name,
                ollama_messages,
                tools_payload.clone(),
                &effective_cfg,
                cancel_notify.clone(),
                move |kind, delta| {
                    let _ = app_clone.emit(
                        "stream_token",
                        StreamTokenEvent {
                            conversation_id: conv_id_clone.clone(),
                            message_id: msg_id_clone.clone(),
                            delta: delta.to_string(),
                            kind: kind.to_string(),
                        },
                    );
                },
            )
            .await
        {
            Ok(res) => res,
            Err(AppError::Cancelled) => {
                emit_status(&app_handle, &conv.id, "cancelled", iteration, max_iterations, None);
                emit_finished(&app_handle, &conv.id, "cancelled", None);
                return Err(AppError::Cancelled);
            }
            Err(e) => {
                let err_str = e.to_string();
                emit_status(
                    &app_handle,
                    &conv.id,
                    "error",
                    iteration,
                    max_iterations,
                    Some(err_str.clone()),
                );
                emit_finished(&app_handle, &conv.id, "failed", Some(err_str.clone()));
                return Err(e);
            }
        };

        // Determine tool calls: native first, then structured fallback parser
        let (effective_tool_calls, fallback_parse_errors): (Vec<OllamaToolCall>, Vec<String>) =
            if !completion.tool_calls.is_empty() {
                (completion.tool_calls.clone(), vec![])
            } else {
                parse_fallback_tool_calls(&completion.content)
            };

        // Persist assistant message
        db.add_message(&MessageRecord {
            id: msg_id,
            conversation_id: conv.id.clone(),
            role: "assistant".to_string(),
            content: completion.content.clone(),
            thinking: if completion.thinking.is_empty() {
                None
            } else {
                Some(completion.thinking.clone())
            },
            tool_calls_json: if effective_tool_calls.is_empty() {
                None
            } else {
                Some(serde_json::to_string(&effective_tool_calls)?)
            },
            tool_call_id: None,
            tool_name: None,
            attachments_json: None,
            metadata_json: Some(
                json!({
                    "model": params.model_name,
                    "prompt_tokens": completion.prompt_tokens,
                    "completion_tokens": completion.completion_tokens,
                    "done_reason": completion.done_reason
                })
                .to_string(),
            ),
            created_at: Utc::now().to_rfc3339(),
        })?;

        // If fallback parser found malformed JSON tool_call tags, feed error back so model fixes it
        if effective_tool_calls.is_empty() && !fallback_parse_errors.is_empty() {
            db.add_message(&MessageRecord {
                id: Uuid::new_v4().to_string(),
                conversation_id: conv.id.clone(),
                role: "tool".to_string(),
                content: json!({
                    "error": format!(
                        "Malformed <tool_call> output: {}. Output valid JSON with 'name' and 'arguments' object.",
                        fallback_parse_errors.join("; ")
                    )
                })
                .to_string(),
                thinking: None,
                tool_calls_json: None,
                tool_call_id: None,
                tool_name: Some("tool_parser".to_string()),
                attachments_json: None,
                metadata_json: None,
                created_at: Utc::now().to_rfc3339(),
            })?;
            continue;
        }

        // No tool calls -> agent finished
        if effective_tool_calls.is_empty() {
            let _ = db.delete_empty_checkpoint(&checkpoint_id);
            emit_status(&app_handle, &conv.id, "idle", iteration, max_iterations, None);
            emit_finished(&app_handle, &conv.id, "completed", None);
            return Ok(());
        }

        let ctx = ToolExecutionContext {
            workspace_root: params.workspace_root.clone(),
            conversation_id: conv.id.clone(),
            mode: effective_mode.clone(),
            permission_level: conv.permission_level.clone(),
            web_browsing_enabled,
            plugin_tools: plugin_tools.clone(),
            db: db.clone(),
            last_cmd_store: last_cmd_store.clone(),
            pty_manager: pty_manager.clone(),
            pending_approvals: pending_approvals.clone(),
            active_checkpoint_id: Some(checkpoint_id.clone()),
            app_handle: Some(app_handle.clone()),
        };

        for tc in effective_tool_calls {
            let call_id = tc
                .id
                .clone()
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let tool_name = tc.function.name.clone();
            let args = tc.function.arguments.clone();

            emit_status(
                &app_handle,
                &conv.id,
                "executing_tool",
                iteration,
                max_iterations,
                Some(format!("Running {tool_name}")),
            );

            let mut attempt = 0usize;
            let result_val: Value = loop {
                attempt += 1;
                match registry.execute(&ctx, &call_id, &tool_name, &args).await {
                    Ok(v) => break v,
                    Err(AppError::Cancelled) => {
                        emit_finished(&app_handle, &conv.id, "cancelled", None);
                        return Err(AppError::Cancelled);
                    }
                    Err(e @ AppError::PermissionDenied(_)) | Err(e @ AppError::Security(_)) => {
                        break json!({ "error": e.to_string(), "success": false });
                    }
                    Err(e) => {
                        let is_readonly = matches!(
                            tool_name.as_str(),
                            "list_files"
                                | "read_file"
                                | "search_files"
                                | "search_in_files"
                                | "get_project_structure"
                                | "find_symbol"
                                | "find_references"
                                | "git_status"
                                | "git_diff"
                                | "git_log"
                                | "web_search"
                                | "fetch_webpage"
                        );
                        if is_readonly && attempt <= tool_retry_limit {
                            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                            continue;
                        }
                        break json!({ "error": e.to_string(), "success": false });
                    }
                }
            };

            let result_str = serde_json::to_string(&result_val)?;
            db.add_message(&MessageRecord {
                id: Uuid::new_v4().to_string(),
                conversation_id: conv.id.clone(),
                role: "tool".to_string(),
                content: result_str,
                thinking: None,
                tool_calls_json: None,
                tool_call_id: Some(call_id),
                tool_name: Some(tool_name),
                attachments_json: None,
                metadata_json: None,
                created_at: Utc::now().to_rfc3339(),
            })?;
        }
    }

    let _ = db.delete_empty_checkpoint(&checkpoint_id);
    emit_status(
        &app_handle,
        &conv.id,
        "idle",
        max_iterations,
        max_iterations,
        Some("Reached max agent iterations".to_string()),
    );
    emit_finished(
        &app_handle,
        &conv.id,
        "max_iterations",
        Some(format!("Stopped after {max_iterations} iterations")),
    );
    Ok(())
}

fn emit_status(
    app: &AppHandle,
    conversation_id: &str,
    state: &str,
    iteration: usize,
    max_iterations: usize,
    detail: Option<String>,
) {
    let _ = app.emit(
        "agent_status",
        AgentStatusEvent {
            conversation_id: conversation_id.to_string(),
            state: state.to_string(),
            iteration,
            max_iterations,
            detail,
        },
    );
}

fn emit_finished(app: &AppHandle, conversation_id: &str, status: &str, error: Option<String>) {
    let _ = app.emit(
        "agent_finished",
        AgentFinishedEvent {
            conversation_id: conversation_id.to_string(),
            status: status.to_string(),
            error,
        },
    );
}
