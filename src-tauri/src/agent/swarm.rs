use crate::agent::context::{build_protected_agent_system_prompt, messages_to_ollama};
use crate::agent::planner::parse_fallback_tool_calls;
use crate::ai::models::{OllamaChatMessage, OllamaToolCall};
use crate::ai::ollama::OllamaClient;
use crate::config::{resolve_effective_config, AgentMode, PermissionLevel};
use crate::database::{
    Database, MessageRecord, SwarmMessageRecord, SwarmSessionRecord, SwarmWorkerRecord,
};
use crate::error::{AppError, AppResult};
use crate::plugins::{collect_active_plugin_tools, collect_active_skill_prompts};
use crate::project::{inspect_project_context, resolve_workspace_path, to_rel_slash};
use crate::tools::filesystem::unified_diff;
use crate::tools::pty::PtySessionManager;
use crate::tools::registry::{ApprovalWaiterMap, ToolExecutionContext, ToolRegistry};
use crate::tools::terminal::LastCommandStore;
use chrono::Utc;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tokio::process::Command;
use tokio::sync::{Notify, Semaphore};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmWorkerSpec {
    pub name: String,
    pub role: String, // "researcher" | "coder" | "reviewer" | "custom"
    pub model: Option<String>,
    pub task_prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartSwarmRequest {
    pub conversation_id: Option<String>,
    pub project_id: Option<String>,
    pub goal: String,
    pub coordinator_model: String,
    pub workers: Option<Vec<SwarmWorkerSpec>>,
    pub max_concurrency: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmDetailPayload {
    pub session: SwarmSessionRecord,
    pub workers: Vec<SwarmWorkerRecord>,
    pub messages: Vec<SwarmMessageRecord>,
}

#[derive(Clone)]
pub struct SwarmControlHandle {
    pub cancel_all: Arc<Notify>,
    pub paused: Arc<AtomicBool>,
    pub worker_cancels: Arc<Mutex<HashMap<String, Arc<Notify>>>>,
    pub worker_pauses: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

impl SwarmControlHandle {
    pub fn new() -> Self {
        Self {
            cancel_all: Arc::new(Notify::new()),
            paused: Arc::new(AtomicBool::new(false)),
            worker_cancels: Arc::new(Mutex::new(HashMap::new())),
            worker_pauses: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

pub type SwarmRegistryMap = Arc<Mutex<HashMap<String, SwarmControlHandle>>>;

pub fn emit_swarm_update(app: Option<&AppHandle>, db: &Database, session_id: &str) {
    let Some(app) = app else { return };
    if let Ok(Some(session)) = db.get_swarm_session(session_id) {
        let workers = db.list_swarm_workers(session_id).unwrap_or_default();
        let messages = db.list_swarm_messages(session_id).unwrap_or_default();
        let _ = app.emit(
            "swarm_updated",
            SwarmDetailPayload {
                session,
                workers,
                messages,
            },
        );
    }
}

pub async fn start_swarm_orchestration(
    req: StartSwarmRequest,
    workspace_root: Option<PathBuf>,
    db: Database,
    ollama: OllamaClient,
    registry: Arc<ToolRegistry>,
    last_cmd_store: LastCommandStore,
    pending_approvals: ApprovalWaiterMap,
    swarm_controls: SwarmRegistryMap,
    app_handle: AppHandle,
) -> AppResult<SwarmDetailPayload> {
    let global = db.get_global_settings()?;
    let max_conc = req
        .max_concurrency
        .unwrap_or(global.max_swarm_concurrency)
        .clamp(1, 6);

    let now = Utc::now().to_rfc3339();
    let session_id = Uuid::new_v4().to_string();
    let session = SwarmSessionRecord {
        id: session_id.clone(),
        conversation_id: req.conversation_id.clone(),
        project_id: req.project_id.clone(),
        goal: req.goal.clone(),
        coordinator_model: req.coordinator_model.clone(),
        status: "planning".to_string(),
        max_concurrency: max_conc,
        summary: None,
        created_at: now.clone(),
        updated_at: now.clone(),
    };
    db.create_swarm_session(&session)?;

    let control = SwarmControlHandle::new();
    {
        let mut map = swarm_controls
            .lock()
            .map_err(|_| AppError::Other("Swarm controls lock poisoned".into()))?;
        map.insert(session_id.clone(), control.clone());
    }

    let _ = db.add_swarm_message(&SwarmMessageRecord {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.clone(),
        sender: "coordinator".to_string(),
        recipient: None,
        content: format!(
            "Swarm initialized (max concurrency: {max_conc}). Goal: {}",
            req.goal
        ),
        kind: "system".to_string(),
        created_at: Utc::now().to_rfc3339(),
    });
    emit_swarm_update(Some(&app_handle), &db, &session_id);

    let db_bg = db.clone();
    let app_bg = app_handle.clone();
    let sid_bg = session_id.clone();

    tokio::spawn(async move {
        let res = run_swarm_pipeline(
            sid_bg.clone(),
            req,
            max_conc,
            workspace_root,
            db_bg.clone(),
            ollama,
            registry,
            last_cmd_store,
            pending_approvals,
            control,
            app_bg.clone(),
        )
        .await;

        if let Err(e) = res {
            let status = if matches!(e, AppError::Cancelled) {
                "cancelled"
            } else {
                "failed"
            };
            let _ = db_bg.update_swarm_session_status(&sid_bg, status, Some(e.to_string()));
            let _ = db_bg.add_swarm_message(&SwarmMessageRecord {
                id: Uuid::new_v4().to_string(),
                session_id: sid_bg.clone(),
                sender: "coordinator".to_string(),
                recipient: None,
                content: format!("Swarm ended with status '{status}': {e}"),
                kind: "system".to_string(),
                created_at: Utc::now().to_rfc3339(),
            });
            emit_swarm_update(Some(&app_bg), &db_bg, &sid_bg);
        }

        if let Ok(mut map) = swarm_controls.lock() {
            map.remove(&sid_bg);
        }
    });

    Ok(SwarmDetailPayload {
        session,
        workers: vec![],
        messages: db.list_swarm_messages(&session_id)?,
    })
}

async fn run_swarm_pipeline(
    session_id: String,
    req: StartSwarmRequest,
    max_concurrency: usize,
    workspace_root: Option<PathBuf>,
    db: Database,
    ollama: OllamaClient,
    registry: Arc<ToolRegistry>,
    last_cmd_store: LastCommandStore,
    pending_approvals: ApprovalWaiterMap,
    control: SwarmControlHandle,
    app_handle: AppHandle,
) -> AppResult<()> {
    // 1. Coordinator plans sub-tasks if workers weren't manually supplied
    let specs = if let Some(w) = req.workers.filter(|list| !list.is_empty()) {
        w
    } else {
        coordinator_decompose_goal(
            &req.goal,
            workspace_root.as_deref(),
            &db,
            &ollama,
            &req.coordinator_model,
            control.cancel_all.clone(),
        )
        .await
    };

    // 2. Materialize workers with isolated copies for writers
    let mut created_workers = Vec::new();
    for (idx, spec) in specs.into_iter().enumerate() {
        let worker_id = Uuid::new_v4().to_string();
        let role_lower = spec.role.trim().to_lowercase();
        let is_writer = matches!(role_lower.as_str(), "coder" | "writer" | "implementer");

        let (workspace_mode, work_dir, branch_name) = if is_writer {
            if let Some(root) = &workspace_root {
                prepare_isolated_workspace(root, &session_id, &worker_id, &spec.name).await?
            } else {
                ("shared_readonly".to_string(), ".".to_string(), None)
            }
        } else {
            let dir_str = workspace_root
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| ".".to_string());
            ("shared_readonly".to_string(), dir_str, None)
        };

        let now = Utc::now().to_rfc3339();
        let rec = SwarmWorkerRecord {
            id: worker_id.clone(),
            session_id: session_id.clone(),
            name: if spec.name.trim().is_empty() {
                format!("{role_lower}-{}", idx + 1)
            } else {
                spec.name
            },
            role: role_lower,
            model: spec
                .model
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| req.coordinator_model.clone()),
            task_prompt: spec.task_prompt,
            workspace_mode,
            work_dir,
            branch_name,
            status: "queued".to_string(),
            result_summary: None,
            diff_preview: None,
            merged: false,
            error: None,
            created_at: now.clone(),
            updated_at: now,
        };
        db.upsert_swarm_worker(&rec)?;

        let _ = db.add_swarm_message(&SwarmMessageRecord {
            id: Uuid::new_v4().to_string(),
            session_id: session_id.clone(),
            sender: "coordinator".to_string(),
            recipient: Some(rec.name.clone()),
            content: format!("[{} | {}] {}", rec.role, rec.model, rec.task_prompt),
            kind: "brief".to_string(),
            created_at: Utc::now().to_rfc3339(),
        });

        created_workers.push(rec);
    }

    db.update_swarm_session_status(&session_id, "running", None)?;
    emit_swarm_update(Some(&app_handle), &db, &session_id);

    // 3. Execute workers respecting concurrency limit.
    // Run read-only researchers first if any, then coders, then reviewers — while still allowing parallel execution within semaphore!
    let semaphore = Arc::new(Semaphore::new(max_concurrency));
    let mut handles = Vec::new();

    for mut worker in created_workers {
        let w_cancel = Arc::new(Notify::new());
        let w_pause = Arc::new(AtomicBool::new(false));
        if let Ok(mut map) = control.worker_cancels.lock() {
            map.insert(worker.id.clone(), w_cancel.clone());
        }
        if let Ok(mut map) = control.worker_pauses.lock() {
            map.insert(worker.id.clone(), w_pause.clone());
        }

        let sem = semaphore.clone();
        let db_w = db.clone();
        let ollama_w = ollama.clone();
        let reg_w = registry.clone();
        let cmd_w = last_cmd_store.clone();
        let app_w = pending_approvals.clone();
        let app_h = app_handle.clone();
        let ctrl_w = control.clone();
        let main_ws = workspace_root.clone();
        let proj_id = req.project_id.clone();

        let h = tokio::spawn(async move {
            let permit = tokio::select! {
                _ = ctrl_w.cancel_all.notified() => return,
                _ = w_cancel.notified() => return,
                p = sem.acquire_owned() => match p {
                    Ok(p) => p,
                    Err(_) => return,
                }
            };

            // Respect pause before starting
            while ctrl_w.paused.load(Ordering::Relaxed) || w_pause.load(Ordering::Relaxed) {
                worker.status = "paused".to_string();
                worker.updated_at = Utc::now().to_rfc3339();
                let _ = db_w.upsert_swarm_worker(&worker);
                emit_swarm_update(Some(&app_h), &db_w, &worker.session_id);
                tokio::select! {
                    _ = ctrl_w.cancel_all.notified() => return,
                    _ = w_cancel.notified() => return,
                    _ = tokio::time::sleep(std::time::Duration::from_millis(350)) => {}
                }
            }

            worker.status = "running".to_string();
            worker.updated_at = Utc::now().to_rfc3339();
            let _ = db_w.upsert_swarm_worker(&worker);
            emit_swarm_update(Some(&app_h), &db_w, &worker.session_id);

            let res = run_single_worker(
                &mut worker,
                main_ws.as_deref(),
                proj_id.as_deref(),
                &db_w,
                &ollama_w,
                &reg_w,
                &cmd_w,
                &app_w,
                &ctrl_w,
                &w_cancel,
                &w_pause,
                &app_h,
            )
            .await;

            match res {
                Ok(summary) => {
                    if worker.workspace_mode != "shared_readonly" {
                        if let Some(root) = main_ws.as_deref() {
                            let w_path = PathBuf::from(&worker.work_dir);
                            worker.diff_preview =
                                compute_isolated_diff(root, &w_path).ok().filter(|s| !s.is_empty());
                        }
                    }
                    worker.status = "completed".to_string();
                    worker.result_summary = Some(summary.clone());
                    worker.updated_at = Utc::now().to_rfc3339();
                    let _ = db_w.upsert_swarm_worker(&worker);
                    let _ = db_w.add_swarm_message(&SwarmMessageRecord {
                        id: Uuid::new_v4().to_string(),
                        session_id: worker.session_id.clone(),
                        sender: worker.name.clone(),
                        recipient: Some("coordinator".to_string()),
                        content: summary,
                        kind: if worker.role == "reviewer" {
                            "review".to_string()
                        } else {
                            "finding".to_string()
                        },
                        created_at: Utc::now().to_rfc3339(),
                    });
                }
                Err(AppError::Cancelled) => {
                    worker.status = "cancelled".to_string();
                    worker.updated_at = Utc::now().to_rfc3339();
                    let _ = db_w.upsert_swarm_worker(&worker);
                }
                Err(e) => {
                    worker.status = "failed".to_string();
                    worker.error = Some(e.to_string());
                    worker.updated_at = Utc::now().to_rfc3339();
                    let _ = db_w.upsert_swarm_worker(&worker);
                    let _ = db_w.add_swarm_message(&SwarmMessageRecord {
                        id: Uuid::new_v4().to_string(),
                        session_id: worker.session_id.clone(),
                        sender: worker.name.clone(),
                        recipient: Some("coordinator".to_string()),
                        content: format!("Worker failed: {e}"),
                        kind: "system".to_string(),
                        created_at: Utc::now().to_rfc3339(),
                    });
                }
            }

            emit_swarm_update(Some(&app_h), &db_w, &worker.session_id);
            drop(permit);
        });
        handles.push(h);
    }

    for h in handles {
        let _ = h.await;
    }

    // 4. Summarize swarm results
    let workers = db.list_swarm_workers(&session_id)?;
    let any_cancelled = workers.iter().all(|w| w.status == "cancelled");
    let any_failed = workers.iter().any(|w| w.status == "failed");
    let final_status = if any_cancelled {
        "cancelled"
    } else if any_failed && workers.iter().all(|w| w.status != "completed") {
        "failed"
    } else {
        "completed"
    };

    let summary_lines: Vec<String> = workers
        .iter()
        .map(|w| {
            format!(
                "- {} ({}, {}): {}",
                w.name,
                w.role,
                w.status,
                w.result_summary
                    .as_deref()
                    .or(w.error.as_deref())
                    .unwrap_or("No output")
                    .chars()
                    .take(260)
                    .collect::<String>()
            )
        })
        .collect();
    let final_summary = summary_lines.join("\n");

    db.update_swarm_session_status(&session_id, final_status, Some(final_summary.clone()))?;
    let _ = db.add_swarm_message(&SwarmMessageRecord {
        id: Uuid::new_v4().to_string(),
        session_id: session_id.clone(),
        sender: "coordinator".to_string(),
        recipient: None,
        content: format!("Swarm {final_status}:\n{final_summary}"),
        kind: "system".to_string(),
        created_at: Utc::now().to_rfc3339(),
    });
    emit_swarm_update(Some(&app_handle), &db, &session_id);

    Ok(())
}

async fn coordinator_decompose_goal(
    goal: &str,
    workspace_root: Option<&Path>,
    db: &Database,
    ollama: &OllamaClient,
    model_name: &str,
    cancel_notify: Arc<Notify>,
) -> Vec<SwarmWorkerSpec> {
    let global = db.get_global_settings().unwrap_or_default();
    let profiles = db.list_profiles().unwrap_or_default();
    let model_cfg = db.get_model_config(model_name).ok().flatten();
    let mut cfg = resolve_effective_config(
        model_name,
        &global,
        &profiles,
        model_cfg.as_ref(),
        None,
        None,
        None,
        None,
    );
    cfg.generation.temperature = Some(0.1);
    cfg.generation.num_predict = Some(800);

    let ws_hint = workspace_root
        .and_then(|r| inspect_project_context(r).ok())
        .map(|ctx| {
            format!(
                "Workspace: {} ({}), top-level: {}",
                ctx.name,
                ctx.project_type,
                ctx.top_level_entries.join(", ")
            )
        })
        .unwrap_or_else(|| "No workspace folder opened.".to_string());

    let msgs = vec![
        OllamaChatMessage {
            role: "system".to_string(),
            content: "You are a Swarm Coordinator. Break down the engineering goal into 2 or 3 focused sub-tasks for specialized workers.\n\
                      Allowed roles: researcher (read-only codebase/web analysis), coder (implements changes in isolated workspace), reviewer (read-only review).\n\
                      Reply ONLY with a JSON array of objects: [{\"name\": \"...\", \"role\": \"researcher|coder|reviewer\", \"task_prompt\": \"...\"}]."
                .to_string(),
            thinking: None,
            images: None,
            tool_calls: None,
            tool_name: None,
        },
        OllamaChatMessage {
            role: "user".to_string(),
            content: format!("{ws_hint}\n\nGoal: {goal}"),
            thinking: None,
            images: None,
            tool_calls: None,
            tool_name: None,
        },
    ];

    if let Ok(res) = ollama
        .chat_stream(model_name, msgs, None, &cfg, cancel_notify, |_, _| {})
        .await
    {
        if let Some(parsed) = parse_worker_specs_json(&res.content) {
            if !parsed.is_empty() {
                return parsed.into_iter().take(4).collect();
            }
        }
    }

    // Deterministic fallback decomposition
    if workspace_root.is_some() {
        vec![
            SwarmWorkerSpec {
                name: "researcher-1".to_string(),
                role: "researcher".to_string(),
                model: None,
                task_prompt: format!("Inspect relevant files and architecture for: {goal}"),
            },
            SwarmWorkerSpec {
                name: "coder-1".to_string(),
                role: "coder".to_string(),
                model: None,
                task_prompt: format!("Implement the requested changes cleanly for: {goal}"),
            },
        ]
    } else {
        vec![SwarmWorkerSpec {
            name: "researcher-1".to_string(),
            role: "researcher".to_string(),
            model: None,
            task_prompt: goal.to_string(),
        }]
    }
}

pub fn parse_worker_specs_json(text: &str) -> Option<Vec<SwarmWorkerSpec>> {
    let start = text.find('[')?;
    let end = text.rfind(']')?;
    if end <= start {
        return None;
    }
    let slice = &text[start..=end];
    serde_json::from_str::<Vec<SwarmWorkerSpec>>(slice).ok()
}

async fn run_single_worker(
    worker: &mut SwarmWorkerRecord,
    main_ws: Option<&Path>,
    project_id: Option<&str>,
    db: &Database,
    ollama: &OllamaClient,
    registry: &Arc<ToolRegistry>,
    last_cmd_store: &LastCommandStore,
    pending_approvals: &ApprovalWaiterMap,
    ctrl: &SwarmControlHandle,
    w_cancel: &Arc<Notify>,
    w_pause: &Arc<AtomicBool>,
    app_handle: &AppHandle,
) -> AppResult<String> {
    let global = db.get_global_settings()?;
    let profiles = db.list_profiles()?;
    let model_cfg = db.get_model_config(&worker.model)?;
    let show_info = ollama.show_model(&worker.model).await.ok();
    let native_tools_supported = show_info
        .as_ref()
        .map(|s| s.capabilities.native_tools)
        .unwrap_or(false);
    let max_ctx = show_info.as_ref().and_then(|s| s.context_length);

    let effective_cfg = resolve_effective_config(
        &worker.model,
        &global,
        &profiles,
        model_cfg.as_ref(),
        None,
        None,
        None,
        max_ctx,
    );

    let worker_mode = match worker.role.as_str() {
        "reviewer" => AgentMode::Review,
        "researcher" => AgentMode::Ask,
        _ if worker.workspace_mode == "shared_readonly" => AgentMode::Ask,
        _ => AgentMode::Agent,
    };

    let worker_ws_path = if main_ws.is_some() {
        Some(PathBuf::from(&worker.work_dir))
    } else {
        None
    };

    let plugin_tools = collect_active_plugin_tools(db, worker_ws_path.as_deref(), project_id);
    let plugin_skills = collect_active_skill_prompts(db, worker_ws_path.as_deref(), project_id);
    let has_ws = worker_ws_path.is_some();

    let tools_payload = if native_tools_supported
        && (has_ws || global.web_browsing_enabled || !plugin_tools.is_empty())
    {
        Some(registry.ollama_tools_json_with_plugins(
            &worker_mode,
            has_ws,
            global.web_browsing_enabled,
            &plugin_tools,
        ))
    } else {
        None
    };

    // Include shared board context in worker's initial prompt
    let board_msgs = db.list_swarm_messages(&worker.session_id).unwrap_or_default();
    let board_excerpt = board_msgs
        .iter()
        .rev()
        .take(10)
        .rev()
        .map(|m| format!("[{}]: {}", m.sender, m.content))
        .collect::<Vec<_>>()
        .join("\n");

    let mut history: Vec<MessageRecord> = vec![MessageRecord {
        id: Uuid::new_v4().to_string(),
        conversation_id: worker.session_id.clone(),
        role: "user".to_string(),
        content: format!(
            "SWARM WORKER ROLE: {} (name: {})\nWORKSPACE MODE: {}\n\nSHARED BOARD LOGS:\n{}\n\nYOUR ASSIGNED TASK:\n{}",
            worker.role, worker.name, worker.workspace_mode, board_excerpt, worker.task_prompt
        ),
        thinking: None,
        tool_calls_json: None,
        tool_call_id: None,
        tool_name: None,
        attachments_json: None,
        metadata_json: None,
        created_at: Utc::now().to_rfc3339(),
    }];

    // Combine cancel signals for this worker
    let combined_cancel = Arc::new(Notify::new());
    let c_clone = combined_cancel.clone();
    let ctrl_cancel = ctrl.cancel_all.clone();
    let wc_clone = w_cancel.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = ctrl_cancel.notified() => c_clone.notify_waiters(),
            _ = wc_clone.notified() => c_clone.notify_waiters(),
        }
    });

    let ctx = ToolExecutionContext {
        workspace_root: worker_ws_path.clone(),
        conversation_id: worker.session_id.clone(),
        mode: worker_mode.clone(),
        permission_level: PermissionLevel::FullWorkspaceAutonomy,
        web_browsing_enabled: global.web_browsing_enabled,
        plugin_tools: plugin_tools.clone(),
        db: db.clone(),
        last_cmd_store: last_cmd_store.clone(),
        pty_manager: PtySessionManager::default(),
        pending_approvals: pending_approvals.clone(),
        active_checkpoint_id: None,
        app_handle: Some(app_handle.clone()),
    };

    let mut last_answer = String::new();
    for step in 1..=10 {
        while ctrl.paused.load(Ordering::Relaxed) || w_pause.load(Ordering::Relaxed) {
            worker.status = "paused".to_string();
            worker.updated_at = Utc::now().to_rfc3339();
            let _ = db.upsert_swarm_worker(worker);
            emit_swarm_update(Some(app_handle), db, &worker.session_id);
            tokio::select! {
                _ = combined_cancel.notified() => return Err(AppError::Cancelled),
                _ = tokio::time::sleep(std::time::Duration::from_millis(350)) => {}
            }
        }
        if worker.status != "running" {
            worker.status = "running".to_string();
            let _ = db.upsert_swarm_worker(worker);
            emit_swarm_update(Some(app_handle), db, &worker.session_id);
        }

        let sys_prompt = build_protected_agent_system_prompt(
            worker_ws_path.as_deref(),
            &worker_mode,
            &PermissionLevel::FullWorkspaceAutonomy,
            native_tools_supported,
            global.web_browsing_enabled,
            &plugin_tools,
            &plugin_skills,
            registry,
            &effective_cfg,
            None,
        );

        let ollama_msgs = messages_to_ollama(&sys_prompt, &history, native_tools_supported);
        let completion = ollama
            .chat_stream(
                &worker.model,
                ollama_msgs,
                tools_payload.clone(),
                &effective_cfg,
                combined_cancel.clone(),
                |_, _| {},
            )
            .await?;

        let (tool_calls, parse_errs): (Vec<OllamaToolCall>, Vec<String>) =
            if !completion.tool_calls.is_empty() {
                (completion.tool_calls.clone(), vec![])
            } else {
                parse_fallback_tool_calls(&completion.content)
            };

        last_answer = completion.content.clone();
        history.push(MessageRecord {
            id: Uuid::new_v4().to_string(),
            conversation_id: worker.session_id.clone(),
            role: "assistant".to_string(),
            content: completion.content,
            thinking: None,
            tool_calls_json: if tool_calls.is_empty() {
                None
            } else {
                Some(serde_json::to_string(&tool_calls)?)
            },
            tool_call_id: None,
            tool_name: None,
            attachments_json: None,
            metadata_json: None,
            created_at: Utc::now().to_rfc3339(),
        });

        if tool_calls.is_empty() && !parse_errs.is_empty() {
            history.push(MessageRecord {
                id: Uuid::new_v4().to_string(),
                conversation_id: worker.session_id.clone(),
                role: "tool".to_string(),
                content: json!({ "error": parse_errs.join("; ") }).to_string(),
                thinking: None,
                tool_calls_json: None,
                tool_call_id: None,
                tool_name: Some("tool_parser".to_string()),
                attachments_json: None,
                metadata_json: None,
                created_at: Utc::now().to_rfc3339(),
            });
            continue;
        }

        if tool_calls.is_empty() {
            break;
        }

        for tc in tool_calls {
            let call_id = tc.id.clone().unwrap_or_else(|| Uuid::new_v4().to_string());
            let res_val = match registry
                .execute(&ctx, &call_id, &tc.function.name, &tc.function.arguments)
                .await
            {
                Ok(v) => v,
                Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                Err(e) => json!({ "error": e.to_string(), "success": false }),
            };
            history.push(MessageRecord {
                id: Uuid::new_v4().to_string(),
                conversation_id: worker.session_id.clone(),
                role: "tool".to_string(),
                content: serde_json::to_string(&res_val)?,
                thinking: None,
                tool_calls_json: None,
                tool_call_id: Some(call_id),
                tool_name: Some(tc.function.name),
                attachments_json: None,
                metadata_json: None,
                created_at: Utc::now().to_rfc3339(),
            });
        }

        if step == 10 {
            last_answer.push_str("\n(Reached worker step budget 10)");
        }
    }

    Ok(last_answer)
}

async fn prepare_isolated_workspace(
    main_root: &Path,
    session_id: &str,
    worker_id: &str,
    worker_name: &str,
) -> AppResult<(String, String, Option<String>)> {
    let base_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("fi-code")
        .join("swarm_workspaces")
        .join(&session_id[..8.min(session_id.len())]);
    std::fs::create_dir_all(&base_dir)?;

    let safe_name: String = worker_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect();
    let target_dir = base_dir.join(format!("{safe_name}-{}", &worker_id[..6.min(worker_id.len())]));

    // Check if git repo with valid HEAD exists
    let has_git_head = {
        let mut cmd = Command::new("git");
        cmd.args(["rev-parse", "--verify", "HEAD"]).current_dir(main_root);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);
        cmd.output().await.map(|o| o.status.success()).unwrap_or(false)
    };

    if has_git_head {
        let branch = format!(
            "ficode-swarm/{}-{}",
            &session_id[..6.min(session_id.len())],
            &worker_id[..6.min(worker_id.len())]
        );
        let mut cmd = Command::new("git");
        cmd.args([
            "worktree",
            "add",
            "-b",
            &branch,
            &target_dir.to_string_lossy(),
            "HEAD",
        ])
        .current_dir(main_root);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);
        if let Ok(out) = cmd.output().await {
            if out.status.success() {
                return Ok((
                    "isolated_worktree".to_string(),
                    target_dir.to_string_lossy().to_string(),
                    Some(branch),
                ));
            }
        }
    }

    // Fallback: isolated staging directory copy (excluding .git, node_modules, target, dist)
    copy_workspace_clean(main_root, &target_dir)?;
    Ok((
        "isolated_staging".to_string(),
        target_dir.to_string_lossy().to_string(),
        None,
    ))
}

fn copy_workspace_clean(src: &Path, dst: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dst)?;
    for entry in WalkBuilder::new(src)
        .hidden(false)
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            n != ".git" && n != "node_modules" && n != "target" && n != "dist"
        })
        .build()
        .flatten()
    {
        let p = entry.path();
        if p == src {
            continue;
        }
        let Ok(rel) = p.strip_prefix(src) else {
            continue;
        };
        let target = dst.join(rel);
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            std::fs::create_dir_all(&target)?;
        } else if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let _ = std::fs::copy(p, target);
        }
    }
    Ok(())
}

pub fn collect_workspace_text_map(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut map = BTreeMap::new();
    for entry in WalkBuilder::new(root)
        .hidden(false)
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            n != ".git" && n != "node_modules" && n != "target" && n != "dist"
        })
        .build()
        .flatten()
    {
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            let rel = to_rel_slash(root, entry.path());
            if let Ok(bytes) = std::fs::read(entry.path()) {
                if bytes.len() <= 2 * 1024 * 1024 {
                    map.insert(rel, bytes);
                }
            }
        }
    }
    map
}

pub fn compute_isolated_diff(main_root: &Path, worker_root: &Path) -> AppResult<String> {
    let base_map = collect_workspace_text_map(main_root);
    let worker_map = collect_workspace_text_map(worker_root);

    let mut diffs = Vec::new();
    for (rel, new_bytes) in &worker_map {
        let old_bytes = base_map.get(rel);
        if old_bytes == Some(new_bytes) {
            continue;
        }
        let is_binary = new_bytes.iter().take(1024).any(|&b| b == 0);
        if is_binary {
            diffs.push(format!("Binary file modified/added: {rel}\n"));
            continue;
        }
        let old_str = old_bytes
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_default();
        let new_str = String::from_utf8_lossy(new_bytes).to_string();
        let d = unified_diff(rel, &old_str, &new_str);
        if !d.is_empty() {
            diffs.push(d);
        }
    }
    Ok(diffs.join("\n"))
}

pub fn merge_worker_changes_to_workspace(
    db: &Database,
    main_root: &Path,
    worker_id: &str,
    app_handle: Option<&AppHandle>,
) -> AppResult<Vec<String>> {
    let mut worker = db
        .get_swarm_worker(worker_id)?
        .ok_or_else(|| AppError::NotFound(format!("Swarm worker {worker_id}")))?;
    if worker.workspace_mode == "shared_readonly" {
        return Err(AppError::Validation(
            "Read-only worker has no isolated changes to merge.".into(),
        ));
    }
    let worker_root = PathBuf::from(&worker.work_dir);
    if !worker_root.is_dir() {
        return Err(AppError::NotFound(format!(
            "Worker isolated directory does not exist: {}",
            worker.work_dir
        )));
    }

    let base_map = collect_workspace_text_map(main_root);
    let worker_map = collect_workspace_text_map(&worker_root);
    let mut applied_files = Vec::new();

    for (rel, new_bytes) in &worker_map {
        if base_map.get(rel) == Some(new_bytes) {
            continue;
        }
        let dest = resolve_workspace_path(main_root, rel)?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, new_bytes)?;
        applied_files.push(rel.clone());
    }

    worker.merged = true;
    worker.status = "merged".to_string();
    worker.updated_at = Utc::now().to_rfc3339();
    db.upsert_swarm_worker(&worker)?;

    let _ = db.add_swarm_message(&SwarmMessageRecord {
        id: Uuid::new_v4().to_string(),
        session_id: worker.session_id.clone(),
        sender: "system".to_string(),
        recipient: None,
        content: format!(
            "Merged {} changed file(s) from '{}' into main workspace: {}",
            applied_files.len(),
            worker.name,
            if applied_files.is_empty() {
                "none".to_string()
            } else {
                applied_files.join(", ")
            }
        ),
        kind: "system".to_string(),
        created_at: Utc::now().to_rfc3339(),
    });
    emit_swarm_update(app_handle, db, &worker.session_id);

    Ok(applied_files)
}

pub async fn discard_worker_workspace(
    db: &Database,
    main_root: Option<&Path>,
    worker_id: &str,
    app_handle: Option<&AppHandle>,
) -> AppResult<()> {
    let mut worker = db
        .get_swarm_worker(worker_id)?
        .ok_or_else(|| AppError::NotFound(format!("Swarm worker {worker_id}")))?;

    if worker.workspace_mode == "isolated_worktree" {
        if let Some(root) = main_root {
            let mut cmd = Command::new("git");
            cmd.args(["worktree", "remove", "--force", &worker.work_dir])
                .current_dir(root);
            #[cfg(target_os = "windows")]
            cmd.creation_flags(0x08000000);
            let _ = cmd.output().await;
            if let Some(branch) = &worker.branch_name {
                let mut del_b = Command::new("git");
                del_b.args(["branch", "-D", branch]).current_dir(root);
                #[cfg(target_os = "windows")]
                del_b.creation_flags(0x08000000);
                let _ = del_b.output().await;
            }
        }
    } else if worker.workspace_mode == "isolated_staging" {
        let p = PathBuf::from(&worker.work_dir);
        if p.is_dir() {
            let _ = std::fs::remove_dir_all(&p);
        }
    }

    worker.status = "discarded".to_string();
    worker.updated_at = Utc::now().to_rfc3339();
    db.upsert_swarm_worker(&worker)?;
    emit_swarm_update(app_handle, db, &worker.session_id);
    Ok(())
}
