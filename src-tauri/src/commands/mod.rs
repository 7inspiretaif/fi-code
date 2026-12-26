use crate::agent::checkpoints::{compute_checkpoint_diff, restore_checkpoint_files};
use crate::agent::engine::{run_agent_loop, AgentRunParams};
use crate::agent::swarm::{
    discard_worker_workspace, emit_swarm_update, merge_worker_changes_to_workspace,
    start_swarm_orchestration, StartSwarmRequest, SwarmDetailPayload, SwarmRegistryMap,
};
use crate::ai::models::{
    InstalledModel, LibraryModelEntry, ModelShowDetails, OllamaConnectionStatus, RunningModelInfo,
};
use crate::ai::ollama::OllamaClient;
use crate::config::{
    resolve_effective_config, AgentMode, ConfigOverride, EffectiveConfig, ExportedConfiguration,
    GlobalSettings, ModelConfig, ModelProfile, PermissionLevel,
};
use crate::database::{
    CheckpointRecord, ConversationRecord, Database, MessageRecord, ProjectRecord,
    SwarmMessageRecord, SwarmSessionRecord, TaskPlanRecord, ToolLogRecord,
};
use crate::error::{AppError, AppResult};
use crate::plugins::{
    discover_plugins, install_plugin_from_folder, sync_mcp_plugin_tools, uninstall_plugin,
    DiscoveredPlugin, PluginToolManifest,
};
use crate::project::{
    inspect_project_context, list_directory_tree, resolve_workspace_path, FileNode,
    ProjectContextInfo, WorkspaceWatcherState,
};
use crate::tools::git::{tool_git_diff, tool_git_status};
use crate::tools::pty::{detect_available_shells, PtySessionInfo, PtySessionManager, ShellOption};
use crate::tools::registry::{ApprovalWaiterMap, ToolRegistry};
use crate::tools::terminal::{run_shell_command, CommandOutputRecord, LastCommandStore};
use crate::tools::web::{tool_fetch_webpage, tool_web_search};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Notify;

pub struct AppState {
    pub db: Database,
    pub ollama: OllamaClient,
    pub registry: Arc<ToolRegistry>,
    pub last_cmd_store: LastCommandStore,
    pub pty_manager: PtySessionManager,
    pub pending_approvals: ApprovalWaiterMap,
    pub agent_cancellations: Arc<Mutex<HashMap<String, Arc<Notify>>>>,
    pub pull_cancellations: Arc<Mutex<HashMap<String, Arc<Notify>>>>,
    pub watcher: WorkspaceWatcherState,
    pub active_workspace: Arc<Mutex<Option<PathBuf>>>,
    pub swarm_controls: SwarmRegistryMap,
}

impl AppState {
    pub fn new() -> AppResult<Self> {
        let db = Database::open_default()?;
        let global = db.get_global_settings().unwrap_or_default();
        let ollama = OllamaClient::new(global.ollama_url);
        Ok(Self {
            db,
            ollama,
            registry: Arc::new(ToolRegistry::new()),
            last_cmd_store: Arc::new(tokio::sync::RwLock::new(None)),
            pty_manager: PtySessionManager::default(),
            pending_approvals: Arc::new(Mutex::new(HashMap::new())),
            agent_cancellations: Arc::new(Mutex::new(HashMap::new())),
            pull_cancellations: Arc::new(Mutex::new(HashMap::new())),
            watcher: WorkspaceWatcherState::default(),
            active_workspace: Arc::new(Mutex::new(None)),
            swarm_controls: Arc::new(Mutex::new(HashMap::new())),
        })
    }
}

#[derive(Debug, Serialize)]
pub struct WorkspaceOpenedPayload {
    pub project: ProjectRecord,
    pub context: ProjectContextInfo,
    pub tree: Vec<FileNode>,
}

#[derive(Debug, Serialize)]
pub struct ConversationDetailPayload {
    pub conversation: ConversationRecord,
    pub messages: Vec<MessageRecord>,
    pub tool_logs: Vec<ToolLogRecord>,
    pub task_plan: Option<TaskPlanRecord>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateConversationRequest {
    pub id: String,
    pub title: Option<String>,
    pub model: Option<Option<String>>,
    pub mode: Option<AgentMode>,
    pub permission_level: Option<PermissionLevel>,
    pub config_overrides: Option<ConfigOverride>,
}

#[derive(Debug, Deserialize)]
pub struct SendMessageRequest {
    pub conversation_id: String,
    pub prompt: String,
    pub model: String,
    pub attached_files: Vec<String>,
    #[serde(default)]
    pub images: Vec<String>,
}

// ---- Ollama & Models ----

#[tauri::command]
pub async fn check_ollama_connection(state: State<'_, AppState>) -> AppResult<OllamaConnectionStatus> {
    Ok(state.ollama.check_connection().await)
}

#[tauri::command]
pub async fn list_installed_models(state: State<'_, AppState>) -> AppResult<Vec<InstalledModel>> {
    state.ollama.list_models().await
}

#[tauri::command]
pub async fn show_model_details(
    state: State<'_, AppState>,
    model_name: String,
) -> AppResult<ModelShowDetails> {
    state.ollama.show_model(&model_name).await
}

#[tauri::command]
pub async fn list_running_models(state: State<'_, AppState>) -> AppResult<Vec<RunningModelInfo>> {
    state.ollama.list_running_models().await
}

#[tauri::command]
pub async fn unload_model(state: State<'_, AppState>, model_name: String) -> AppResult<()> {
    state.ollama.unload_model(&model_name).await
}

#[tauri::command]
pub async fn delete_model(state: State<'_, AppState>, model_name: String) -> AppResult<()> {
    state.ollama.delete_model(&model_name).await
}

#[tauri::command]
pub async fn browse_ollama_library(
    state: State<'_, AppState>,
    query: String,
) -> AppResult<Vec<LibraryModelEntry>> {
    state.ollama.browse_library_models(&query).await
}

#[tauri::command]
pub async fn pull_model(
    state: State<'_, AppState>,
    app: AppHandle,
    model_name: String,
) -> AppResult<()> {
    let cancel = Arc::new(Notify::new());
    {
        let mut map = state
            .pull_cancellations
            .lock()
            .map_err(|_| AppError::Other("Pull map poisoned".into()))?;
        map.insert(model_name.clone(), cancel.clone());
    }

    let ollama = state.ollama.clone();
    let pulls = state.pull_cancellations.clone();
    let name_clone = model_name.clone();

    tokio::spawn(async move {
        let _ = ollama
            .pull_model(&name_clone, cancel, |ev| {
                let _ = app.emit("pull_progress", &ev);
            })
            .await;
        if let Ok(mut map) = pulls.lock() {
            map.remove(&name_clone);
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn cancel_pull(state: State<'_, AppState>, model_name: String) -> AppResult<()> {
    let map = state
        .pull_cancellations
        .lock()
        .map_err(|_| AppError::Other("Pull map poisoned".into()))?;
    if let Some(notify) = map.get(&model_name) {
        notify.notify_waiters();
    }
    Ok(())
}

// ---- Settings, Profiles, Model Configs ----

#[tauri::command]
pub async fn get_global_settings(state: State<'_, AppState>) -> AppResult<GlobalSettings> {
    state.db.get_global_settings()
}

#[tauri::command]
pub async fn save_global_settings(
    state: State<'_, AppState>,
    settings: GlobalSettings,
) -> AppResult<GlobalSettings> {
    state.db.save_global_settings(&settings)?;
    state.ollama.set_base_url(settings.ollama_url.clone()).await;
    Ok(settings)
}

#[tauri::command]
pub async fn list_model_profiles(state: State<'_, AppState>) -> AppResult<Vec<ModelProfile>> {
    state.db.list_profiles()
}

#[tauri::command]
pub async fn save_model_profile(
    state: State<'_, AppState>,
    profile: ModelProfile,
) -> AppResult<ModelProfile> {
    state.db.save_profile(&profile)
}

#[tauri::command]
pub async fn delete_model_profile(state: State<'_, AppState>, profile_id: String) -> AppResult<()> {
    state.db.delete_profile(&profile_id)
}

#[tauri::command]
pub async fn set_default_profile(state: State<'_, AppState>, profile_id: String) -> AppResult<()> {
    state.db.set_default_profile(&profile_id)
}

#[tauri::command]
pub async fn get_model_config(
    state: State<'_, AppState>,
    model_name: String,
) -> AppResult<ModelConfig> {
    Ok(state
        .db
        .get_model_config(&model_name)?
        .unwrap_or(ModelConfig {
            model_name,
            ..Default::default()
        }))
}

#[tauri::command]
pub async fn list_model_configs(state: State<'_, AppState>) -> AppResult<Vec<ModelConfig>> {
    state.db.list_model_configs()
}

#[tauri::command]
pub async fn save_model_config(
    state: State<'_, AppState>,
    config: ModelConfig,
) -> AppResult<ModelConfig> {
    state.db.save_model_config(&config)
}

#[tauri::command]
pub async fn compute_effective_config(
    state: State<'_, AppState>,
    model_name: String,
    project_id: Option<String>,
    conversation_id: Option<String>,
) -> AppResult<EffectiveConfig> {
    let global = state.db.get_global_settings()?;
    let profiles = state.db.list_profiles()?;
    let model_cfg = state.db.get_model_config(&model_name)?;
    let project = match project_id {
        Some(pid) => state.db.get_project(&pid)?,
        None => None,
    };
    let conv = match conversation_id {
        Some(cid) => state.db.get_conversation(&cid)?,
        None => None,
    };
    let max_ctx = state
        .ollama
        .show_model(&model_name)
        .await
        .ok()
        .and_then(|s| s.context_length);

    Ok(resolve_effective_config(
        &model_name,
        &global,
        &profiles,
        model_cfg.as_ref(),
        project.as_ref().and_then(|p| p.default_profile_id.as_deref()),
        project.as_ref().and_then(|p| p.custom_system_prompt.as_deref()),
        conv.as_ref().map(|c| &c.config_overrides),
        max_ctx,
    ))
}

#[tauri::command]
pub async fn export_configuration(state: State<'_, AppState>) -> AppResult<ExportedConfiguration> {
    state.db.export_configuration()
}

#[tauri::command]
pub async fn import_configuration(
    state: State<'_, AppState>,
    bundle: ExportedConfiguration,
) -> AppResult<()> {
    state.db.import_configuration(&bundle)?;
    state
        .ollama
        .set_base_url(bundle.global_settings.ollama_url)
        .await;
    Ok(())
}

// ---- Workspace & Project ----

#[tauri::command]
pub async fn open_workspace(
    state: State<'_, AppState>,
    app: AppHandle,
    path: String,
) -> AppResult<WorkspaceOpenedPayload> {
    let root = PathBuf::from(&path);
    let context = inspect_project_context(&root)?;
    let tree = list_directory_tree(&root, 4, 400)?;
    let project = state
        .db
        .upsert_project(&context.root_path, Some(context.project_type.clone()))?;

    {
        let mut guard = state
            .active_workspace
            .lock()
            .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?;
        *guard = Some(root.clone());
    }
    let _ = state.watcher.watch(&root, app);

    Ok(WorkspaceOpenedPayload {
        project,
        context,
        tree,
    })
}

#[tauri::command]
pub async fn list_recent_projects(state: State<'_, AppState>) -> AppResult<Vec<ProjectRecord>> {
    state.db.list_recent_projects(12)
}

#[tauri::command]
pub async fn update_project_settings(
    state: State<'_, AppState>,
    project_id: String,
    default_profile_id: Option<String>,
    custom_system_prompt: Option<String>,
) -> AppResult<()> {
    state
        .db
        .update_project_settings(&project_id, default_profile_id, custom_system_prompt)
}

#[tauri::command]
pub async fn get_workspace_tree(state: State<'_, AppState>) -> AppResult<Vec<FileNode>> {
    let root = get_active_root(&state)?;
    list_directory_tree(&root, 4, 400)
}

#[tauri::command]
pub async fn read_workspace_file(state: State<'_, AppState>, path: String) -> AppResult<String> {
    let root = get_active_root(&state)?;
    let resolved = resolve_workspace_path(&root, &path)?;
    let bytes = std::fs::read(&resolved)?;
    if bytes.iter().take(4096).any(|&b| b == 0) {
        return Err(AppError::Validation("Binary file cannot be previewed".into()));
    }
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

#[tauri::command]
pub async fn get_workspace_git_status(state: State<'_, AppState>) -> AppResult<Value> {
    let root = get_active_root(&state)?;
    tool_git_status(&root).await
}

#[tauri::command]
pub async fn get_workspace_git_diff(
    state: State<'_, AppState>,
    path: Option<String>,
    staged: Option<bool>,
) -> AppResult<Value> {
    let root = get_active_root(&state)?;
    tool_git_diff(
        &root,
        &json!({
            "path": path,
            "staged": staged.unwrap_or(false)
        }),
    )
    .await
}

#[tauri::command]
pub async fn run_workspace_command(
    state: State<'_, AppState>,
    command: String,
) -> AppResult<CommandOutputRecord> {
    let root = get_active_root(&state)?;
    run_shell_command(&root, &command, 120, &state.last_cmd_store).await
}

fn get_active_root(state: &State<'_, AppState>) -> AppResult<PathBuf> {
    let guard = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?;
    guard
        .clone()
        .ok_or_else(|| AppError::NotFound("No active workspace opened".into()))
}

// ---- Conversations & Agent ----

#[tauri::command]
pub async fn create_conversation(
    state: State<'_, AppState>,
    project_id: Option<String>,
    title: Option<String>,
    model: Option<String>,
    mode: Option<AgentMode>,
    permission_level: Option<PermissionLevel>,
) -> AppResult<ConversationRecord> {
    let global = state.db.get_global_settings()?;
    state.db.create_conversation(
        project_id,
        title,
        model.or(global.default_model),
        mode.unwrap_or_default(),
        permission_level.unwrap_or(global.default_permission_level),
    )
}

#[tauri::command]
pub async fn list_conversations(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> AppResult<Vec<ConversationRecord>> {
    state.db.list_conversations(project_id.as_deref())
}

#[tauri::command]
pub async fn get_conversation_detail(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<ConversationDetailPayload> {
    let conversation = state
        .db
        .get_conversation(&conversation_id)?
        .ok_or_else(|| AppError::NotFound(format!("Conversation {conversation_id}")))?;
    let messages = state.db.list_messages(&conversation_id)?;
    let tool_logs = state.db.list_tool_logs(&conversation_id)?;
    let task_plan = state.db.get_task_plan(&conversation_id)?;
    Ok(ConversationDetailPayload {
        conversation,
        messages,
        tool_logs,
        task_plan,
    })
}

#[tauri::command]
pub async fn update_conversation_settings(
    state: State<'_, AppState>,
    req: UpdateConversationRequest,
) -> AppResult<ConversationRecord> {
    state.db.update_conversation_meta(
        &req.id,
        req.title,
        req.model,
        req.mode,
        req.permission_level,
        req.config_overrides,
        None,
    )?;
    state
        .db
        .get_conversation(&req.id)?
        .ok_or_else(|| AppError::NotFound(format!("Conversation {}", req.id)))
}

#[tauri::command]
pub async fn delete_conversation(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<()> {
    state.db.delete_conversation(&conversation_id)
}

#[tauri::command]
pub async fn send_agent_message(
    state: State<'_, AppState>,
    app: AppHandle,
    req: SendMessageRequest,
) -> AppResult<()> {
    let ws = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?
        .clone();

    let cancel = Arc::new(Notify::new());
    {
        let mut map = state
            .agent_cancellations
            .lock()
            .map_err(|_| AppError::Other("Agent cancel map poisoned".into()))?;
        if let Some(prev) = map.insert(req.conversation_id.clone(), cancel.clone()) {
            prev.notify_waiters();
        }
    }

    let db = state.db.clone();
    let ollama = state.ollama.clone();
    let registry = state.registry.clone();
    let last_cmd = state.last_cmd_store.clone();
    let pty_mgr = state.pty_manager.clone();
    let pending = state.pending_approvals.clone();
    let cancel_map = state.agent_cancellations.clone();
    let conv_id = req.conversation_id.clone();

    tokio::spawn(async move {
        let _ = run_agent_loop(
            AgentRunParams {
                conversation_id: req.conversation_id,
                user_prompt: req.prompt,
                attached_files: req.attached_files,
                images: req.images,
                workspace_root: ws,
                model_name: req.model,
            },
            db,
            ollama,
            registry,
            last_cmd,
            pty_mgr,
            pending,
            cancel,
            app,
        )
        .await;

        if let Ok(mut map) = cancel_map.lock() {
            map.remove(&conv_id);
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn cancel_agent_run(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<()> {
    let map = state
        .agent_cancellations
        .lock()
        .map_err(|_| AppError::Other("Agent cancel map poisoned".into()))?;
    if let Some(notify) = map.get(&conversation_id) {
        notify.notify_waiters();
    }
    Ok(())
}

#[tauri::command]
pub async fn respond_tool_approval(
    state: State<'_, AppState>,
    approval_id: String,
    approved: bool,
) -> AppResult<()> {
    let mut map = state
        .pending_approvals
        .lock()
        .map_err(|_| AppError::Other("Approval map poisoned".into()))?;
    if let Some(tx) = map.remove(&approval_id) {
        let _ = tx.send(approved);
    }
    Ok(())
}

#[tauri::command]
pub async fn web_search_direct(
    state: State<'_, AppState>,
    query: String,
    max_results: Option<u64>,
) -> AppResult<Value> {
    let gs = state.db.get_global_settings()?;
    if !gs.web_browsing_enabled {
        return Err(AppError::PermissionDenied(
            "Web browsing is currently disabled in Settings.".to_string(),
        ));
    }
    tool_web_search(&json!({
        "query": query,
        "max_results": max_results.unwrap_or(6)
    }))
    .await
}

#[tauri::command]
pub async fn fetch_webpage_direct(
    state: State<'_, AppState>,
    url: String,
    max_chars: Option<u64>,
) -> AppResult<Value> {
    let gs = state.db.get_global_settings()?;
    if !gs.web_browsing_enabled {
        return Err(AppError::PermissionDenied(
            "Web browsing is currently disabled in Settings.".to_string(),
        ));
    }
    tool_fetch_webpage(&json!({
        "url": url,
        "max_chars": max_chars.unwrap_or(14000)
    }))
    .await
}

// ---- Plugins ----

#[tauri::command]
pub async fn list_plugins(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> AppResult<Vec<DiscoveredPlugin>> {
    let ws = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?
        .clone();
    discover_plugins(&state.db, ws.as_deref(), project_id.as_deref())
}

#[tauri::command]
pub async fn set_plugin_enabled(
    state: State<'_, AppState>,
    plugin_id: String,
    scope: String,
    enabled: bool,
    install_path: String,
) -> AppResult<()> {
    state
        .db
        .set_plugin_state(&plugin_id, &scope, enabled, &install_path)?;
    Ok(())
}

#[tauri::command]
pub async fn install_plugin(
    state: State<'_, AppState>,
    source_path: String,
    scope: String,
) -> AppResult<DiscoveredPlugin> {
    let ws = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?
        .clone();
    install_plugin_from_folder(&state.db, std::path::Path::new(&source_path), &scope, ws.as_deref())
}

#[tauri::command]
pub async fn uninstall_plugin_cmd(
    state: State<'_, AppState>,
    plugin_id: String,
    install_path: String,
) -> AppResult<()> {
    uninstall_plugin(&state.db, &plugin_id, &install_path)
}

#[tauri::command]
pub async fn sync_plugin_mcp_tools(
    state: State<'_, AppState>,
    plugin_id: String,
    install_path: String,
) -> AppResult<Vec<PluginToolManifest>> {
    let ws = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?
        .clone();
    let all = discover_plugins(&state.db, ws.as_deref(), None)?;
    let plugin = all
        .into_iter()
        .find(|p| p.id == plugin_id && p.install_path == install_path)
        .ok_or_else(|| AppError::NotFound(format!("Plugin '{plugin_id}' not found")))?;
    let server = plugin
        .mcp_server
        .ok_or_else(|| AppError::Validation("Plugin does not define an mcp_server".into()))?;
    sync_mcp_plugin_tools(std::path::Path::new(&install_path), &server).await
}

// ---- Agent Swarm ----

#[tauri::command]
pub async fn start_swarm(
    state: State<'_, AppState>,
    app: AppHandle,
    req: StartSwarmRequest,
) -> AppResult<SwarmDetailPayload> {
    let ws = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?
        .clone();
    start_swarm_orchestration(
        req,
        ws,
        state.db.clone(),
        state.ollama.clone(),
        state.registry.clone(),
        state.last_cmd_store.clone(),
        state.pending_approvals.clone(),
        state.swarm_controls.clone(),
        app,
    )
    .await
}

#[tauri::command]
pub async fn list_swarm_sessions(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> AppResult<Vec<SwarmSessionRecord>> {
    state.db.list_swarm_sessions(project_id.as_deref())
}

#[tauri::command]
pub async fn get_swarm_detail(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<SwarmDetailPayload> {
    let session = state
        .db
        .get_swarm_session(&session_id)?
        .ok_or_else(|| AppError::NotFound(format!("Swarm session {session_id}")))?;
    let workers = state.db.list_swarm_workers(&session_id)?;
    let messages = state.db.list_swarm_messages(&session_id)?;
    Ok(SwarmDetailPayload {
        session,
        workers,
        messages,
    })
}

#[tauri::command]
pub async fn pause_swarm(
    state: State<'_, AppState>,
    app: AppHandle,
    session_id: String,
    paused: bool,
) -> AppResult<()> {
    {
        let map = state
            .swarm_controls
            .lock()
            .map_err(|_| AppError::Other("Swarm controls lock poisoned".into()))?;
        if let Some(ctrl) = map.get(&session_id) {
            ctrl.paused
                .store(paused, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let next_status = if paused { "paused" } else { "running" };
    state
        .db
        .update_swarm_session_status(&session_id, next_status, None)?;
    emit_swarm_update(Some(&app), &state.db, &session_id);
    Ok(())
}

#[tauri::command]
pub async fn cancel_swarm(
    state: State<'_, AppState>,
    app: AppHandle,
    session_id: String,
) -> AppResult<()> {
    {
        let map = state
            .swarm_controls
            .lock()
            .map_err(|_| AppError::Other("Swarm controls lock poisoned".into()))?;
        if let Some(ctrl) = map.get(&session_id) {
            ctrl.paused
                .store(false, std::sync::atomic::Ordering::Relaxed);
            ctrl.cancel_all.notify_waiters();
        }
    }
    state
        .db
        .update_swarm_session_status(&session_id, "cancelled", None)?;
    emit_swarm_update(Some(&app), &state.db, &session_id);
    Ok(())
}

#[tauri::command]
pub async fn cancel_swarm_worker(
    state: State<'_, AppState>,
    app: AppHandle,
    session_id: String,
    worker_id: String,
) -> AppResult<()> {
    {
        let map = state
            .swarm_controls
            .lock()
            .map_err(|_| AppError::Other("Swarm controls lock poisoned".into()))?;
        if let Some(ctrl) = map.get(&session_id) {
            if let Ok(w_map) = ctrl.worker_cancels.lock() {
                if let Some(n) = w_map.get(&worker_id) {
                    n.notify_waiters();
                }
            }
        }
    }
    if let Some(mut w) = state.db.get_swarm_worker(&worker_id)? {
        w.status = "cancelled".to_string();
        w.updated_at = chrono::Utc::now().to_rfc3339();
        state.db.upsert_swarm_worker(&w)?;
    }
    emit_swarm_update(Some(&app), &state.db, &session_id);
    Ok(())
}

#[tauri::command]
pub async fn post_swarm_message(
    state: State<'_, AppState>,
    app: AppHandle,
    session_id: String,
    content: String,
    recipient: Option<String>,
) -> AppResult<SwarmMessageRecord> {
    let msg = state.db.add_swarm_message(&SwarmMessageRecord {
        id: uuid::Uuid::new_v4().to_string(),
        session_id: session_id.clone(),
        sender: "user".to_string(),
        recipient,
        content,
        kind: "user".to_string(),
        created_at: chrono::Utc::now().to_rfc3339(),
    })?;
    emit_swarm_update(Some(&app), &state.db, &session_id);
    Ok(msg)
}

#[tauri::command]
pub async fn merge_swarm_worker(
    state: State<'_, AppState>,
    app: AppHandle,
    worker_id: String,
) -> AppResult<Vec<String>> {
    let root = get_active_root(&state)?;
    merge_worker_changes_to_workspace(&state.db, &root, &worker_id, Some(&app))
}

#[tauri::command]
pub async fn discard_swarm_worker(
    state: State<'_, AppState>,
    app: AppHandle,
    worker_id: String,
) -> AppResult<()> {
    let ws = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?
        .clone();
    discard_worker_workspace(&state.db, ws.as_deref(), &worker_id, Some(&app)).await
}

// ---- Interactive PTY Terminal ----

#[tauri::command]
pub async fn list_available_shells() -> AppResult<Vec<ShellOption>> {
    Ok(detect_available_shells())
}

#[tauri::command]
pub async fn spawn_pty_session(
    state: State<'_, AppState>,
    app: AppHandle,
    session_id: String,
    shell_id: Option<String>,
    cols: u16,
    rows: u16,
) -> AppResult<PtySessionInfo> {
    let shells = detect_available_shells();
    let shell = shell_id
        .as_deref()
        .and_then(|id| shells.iter().find(|s| s.id == id))
        .or_else(|| shells.first())
        .ok_or_else(|| AppError::NotFound("No compatible shell found on system".into()))?;

    let ws = state
        .active_workspace
        .lock()
        .map_err(|_| AppError::Other("Workspace lock poisoned".into()))?
        .clone();

    state
        .pty_manager
        .spawn_session(session_id, shell, cols, rows, ws.as_deref(), app)
}

#[tauri::command]
pub async fn set_active_pty_session(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<()> {
    state.pty_manager.set_active(&session_id);
    Ok(())
}

#[tauri::command]
pub async fn write_pty_session(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
) -> AppResult<()> {
    state.pty_manager.write(&session_id, &data)
}

#[tauri::command]
pub async fn resize_pty_session(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> AppResult<()> {
    state.pty_manager.resize(&session_id, cols, rows)
}

#[tauri::command]
pub async fn close_pty_session(
    state: State<'_, AppState>,
    session_id: String,
) -> AppResult<()> {
    state.pty_manager.close(&session_id)
}

#[tauri::command]
pub async fn read_pty_output(
    state: State<'_, AppState>,
    session_id: Option<String>,
    tail_lines: Option<usize>,
) -> AppResult<Value> {
    state
        .pty_manager
        .read_clean_buffer(session_id.as_deref(), tail_lines.unwrap_or(80))
}

// ---- Editable Workspace File & Checkpoints ----

#[tauri::command]
pub async fn write_workspace_file(
    state: State<'_, AppState>,
    path: String,
    content: String,
) -> AppResult<()> {
    let root = get_active_root(&state)?;
    let resolved = resolve_workspace_path(&root, &path)?;
    if let Some(parent) = resolved.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&resolved, content)?;
    Ok(())
}

#[tauri::command]
pub async fn list_checkpoints(
    state: State<'_, AppState>,
    conversation_id: String,
) -> AppResult<Vec<CheckpointRecord>> {
    state.db.list_checkpoints(&conversation_id)
}

#[tauri::command]
pub async fn get_checkpoint_diff(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> AppResult<String> {
    let root = get_active_root(&state)?;
    compute_checkpoint_diff(&state.db, &root, &checkpoint_id)
}

#[tauri::command]
pub async fn restore_checkpoint(
    state: State<'_, AppState>,
    checkpoint_id: String,
) -> AppResult<Vec<String>> {
    let root = get_active_root(&state)?;
    restore_checkpoint_files(&state.db, &root, &checkpoint_id)
}

// ---- Local RAG & Symbol Autocomplete ----

fn get_active_project_id_and_root(state: &State<'_, AppState>) -> AppResult<(String, PathBuf)> {
    let root = get_active_root(state)?;
    let root_str = root.to_string_lossy().to_string();
    let project_id = state
        .db
        .list_recent_projects(50)?
        .into_iter()
        .find(|p| p.root_path == root_str)
        .map(|p| p.id)
        .unwrap_or(root_str);
    Ok((project_id, root))
}

#[tauri::command]
pub async fn index_workspace_rag(
    state: State<'_, AppState>,
) -> AppResult<crate::project::rag::RagIndexReport> {
    let (project_id, root) = get_active_project_id_and_root(&state)?;
    let emb_model = crate::project::rag::resolve_embedding_model(&state.db, &state.ollama).await;
    crate::project::rag::index_workspace(&state.db, &state.ollama, &project_id, &root, emb_model)
        .await
}

#[tauri::command]
pub async fn get_rag_status(
    state: State<'_, AppState>,
) -> AppResult<crate::project::rag::RagStatus> {
    let (project_id, _root) = get_active_project_id_and_root(&state)?;
    let (indexed_files, chunk_count) = state.db.count_project_chunks(&project_id)?;
    let embedding_model = crate::project::rag::resolve_embedding_model(&state.db, &state.ollama).await;
    Ok(crate::project::rag::RagStatus {
        indexed_files,
        chunk_count,
        embedding_model,
    })
}

#[tauri::command]
pub async fn semantic_search_direct(
    state: State<'_, AppState>,
    query: String,
    top_k: Option<usize>,
) -> AppResult<Vec<crate::project::rag::RagSearchResult>> {
    let (project_id, root) = get_active_project_id_and_root(&state)?;
    crate::project::rag::semantic_search(
        &state.db,
        &state.ollama,
        &project_id,
        &root,
        &query,
        top_k.unwrap_or(8),
    )
    .await
}

#[tauri::command]
pub async fn list_workspace_symbols(
    state: State<'_, AppState>,
    query: Option<String>,
) -> AppResult<Vec<crate::project::rag::WorkspaceSymbolItem>> {
    let root = get_active_root(&state)?;
    Ok(crate::project::rag::list_workspace_symbols(
        &root,
        query.as_deref(),
        60,
    ))
}

// ---- Live Diagnostics & Test Runner ----

#[tauri::command]
pub async fn run_workspace_diagnostics(
    state: State<'_, AppState>,
) -> AppResult<crate::tools::diagnostics::DiagnosticsReport> {
    let root = get_active_root(&state)?;
    crate::tools::diagnostics::run_workspace_diagnostics(&root, &state.last_cmd_store).await
}

#[tauri::command]
pub async fn run_workspace_tests(
    state: State<'_, AppState>,
    filter: Option<String>,
) -> AppResult<crate::tools::diagnostics::TestRunReport> {
    let root = get_active_root(&state)?;
    crate::tools::diagnostics::run_workspace_tests(&root, filter.as_deref(), &state.last_cmd_store)
        .await
}
