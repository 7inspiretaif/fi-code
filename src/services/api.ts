import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import type {
  AgentFinishedEvent,
  AgentMode,
  AgentStatusEvent,
  ApprovalRequestEvent,
  CheckpointRecord,
  CommandOutputRecord,
  ConfigOverride,
  ConversationRecord,
  DiagnosticsReport,
  DiscoveredPlugin,
  EffectiveConfig,
  ExportedConfiguration,
  FileNode,
  GlobalSettings,
  InstalledModel,
  LibraryModelEntry,
  MessageRecord,
  ModeResolvedEvent,
  ModelConfig,
  ModelProfile,
  ModelShowDetails,
  OllamaConnectionStatus,
  PermissionLevel,
  PluginToolManifest,
  ProjectContextInfo,
  ProjectRecord,
  PtySessionInfo,
  PullProgressEvent,
  RagIndexReport,
  RagSearchResult,
  RagStatus,
  RunningModelInfo,
  ShellOption,
  StreamTokenEvent,
  SwarmDetailPayload,
  SwarmMessageRecord,
  SwarmSessionRecord,
  SwarmWorkerSpec,
  TaskPlanRecord,
  TestRunReport,
  ToolExecutionEvent,
  ToolLogRecord,
  WebPageFetchResponse,
  WebSearchResponse,
  WorkspaceSymbolItem,
} from "../types";

export const api = {
  // Ollama & Models
  checkOllamaConnection: () =>
    invoke<OllamaConnectionStatus>("check_ollama_connection"),
  listInstalledModels: () =>
    invoke<InstalledModel[]>("list_installed_models"),
  showModelDetails: (modelName: string) =>
    invoke<ModelShowDetails>("show_model_details", { modelName }),
  listRunningModels: () => invoke<RunningModelInfo[]>("list_running_models"),
  unloadModel: (modelName: string) =>
    invoke<void>("unload_model", { modelName }),
  deleteModel: (modelName: string) =>
    invoke<void>("delete_model", { modelName }),
  browseOllamaLibrary: (query: string) =>
    invoke<LibraryModelEntry[]>("browse_ollama_library", { query }),
  pullModel: (modelName: string) => invoke<void>("pull_model", { modelName }),
  cancelPull: (modelName: string) =>
    invoke<void>("cancel_pull", { modelName }),

  // Settings & Config
  getGlobalSettings: () => invoke<GlobalSettings>("get_global_settings"),
  saveGlobalSettings: (settings: GlobalSettings) =>
    invoke<GlobalSettings>("save_global_settings", { settings }),
  listModelProfiles: () => invoke<ModelProfile[]>("list_model_profiles"),
  saveModelProfile: (profile: ModelProfile) =>
    invoke<ModelProfile>("save_model_profile", { profile }),
  deleteModelProfile: (profileId: string) =>
    invoke<void>("delete_model_profile", { profileId }),
  setDefaultProfile: (profileId: string) =>
    invoke<void>("set_default_profile", { profileId }),
  getModelConfig: (modelName: string) =>
    invoke<ModelConfig>("get_model_config", { modelName }),
  listModelConfigs: () => invoke<ModelConfig[]>("list_model_configs"),
  saveModelConfig: (config: ModelConfig) =>
    invoke<ModelConfig>("save_model_config", { config }),
  computeEffectiveConfig: (
    modelName: string,
    projectId: string | null,
    conversationId: string | null
  ) =>
    invoke<EffectiveConfig>("compute_effective_config", {
      modelName,
      projectId,
      conversationId,
    }),
  exportConfiguration: () =>
    invoke<ExportedConfiguration>("export_configuration"),
  importConfiguration: (bundle: ExportedConfiguration) =>
    invoke<void>("import_configuration", { bundle }),

  // Workspace
  openWorkspace: (path: string) =>
    invoke<{
      project: ProjectRecord;
      context: ProjectContextInfo;
      tree: FileNode[];
    }>("open_workspace", { path }),
  listRecentProjects: () => invoke<ProjectRecord[]>("list_recent_projects"),
  updateProjectSettings: (
    projectId: string,
    defaultProfileId: string | null,
    customSystemPrompt: string | null
  ) =>
    invoke<void>("update_project_settings", {
      projectId,
      defaultProfileId,
      customSystemPrompt,
    }),
  getWorkspaceTree: () => invoke<FileNode[]>("get_workspace_tree"),
  readWorkspaceFile: (path: string) =>
    invoke<string>("read_workspace_file", { path }),
  getWorkspaceGitStatus: () =>
    invoke<{
      branch: string;
      clean: boolean;
      modified: string[];
      added: string[];
      deleted: string[];
      untracked: string[];
    }>("get_workspace_git_status"),
  getWorkspaceGitDiff: (path?: string, staged?: boolean) =>
    invoke<{ diff: string; truncated: boolean }>("get_workspace_git_diff", {
      path: path ?? null,
      staged: staged ?? false,
    }),
  runWorkspaceCommand: (command: string) =>
    invoke<CommandOutputRecord>("run_workspace_command", { command }),

  // Conversations & Agent
  createConversation: (params: {
    projectId?: string | null;
    title?: string | null;
    model?: string | null;
    mode?: AgentMode;
    permissionLevel?: PermissionLevel;
  }) =>
    invoke<ConversationRecord>("create_conversation", {
      projectId: params.projectId ?? null,
      title: params.title ?? null,
      model: params.model ?? null,
      mode: params.mode ?? "auto",
      permissionLevel: params.permissionLevel ?? "standard_autonomy",
    }),
  listConversations: (projectId?: string | null) =>
    invoke<ConversationRecord[]>("list_conversations", {
      projectId: projectId ?? null,
    }),
  getConversationDetail: (conversationId: string) =>
    invoke<{
      conversation: ConversationRecord;
      messages: MessageRecord[];
      tool_logs: ToolLogRecord[];
      task_plan: TaskPlanRecord | null;
    }>("get_conversation_detail", { conversationId }),
  updateConversationSettings: (req: {
    id: string;
    title?: string;
    model?: string | null;
    mode?: AgentMode;
    permission_level?: PermissionLevel;
    config_overrides?: ConfigOverride;
  }) => invoke<ConversationRecord>("update_conversation_settings", { req }),
  deleteConversation: (conversationId: string) =>
    invoke<void>("delete_conversation", { conversationId }),
  sendAgentMessage: (req: {
    conversation_id: string;
    prompt: string;
    model: string;
    attached_files: string[];
    images?: string[];
  }) => invoke<void>("send_agent_message", { req }),
  cancelAgentRun: (conversationId: string) =>
    invoke<void>("cancel_agent_run", { conversationId }),
  respondToolApproval: (approvalId: string, approved: boolean) =>
    invoke<void>("respond_tool_approval", { approvalId, approved }),
  webSearchDirect: (query: string, maxResults?: number) =>
    invoke<WebSearchResponse>("web_search_direct", {
      query,
      maxResults: maxResults ?? 6,
    }),
  fetchWebpageDirect: (url: string, maxChars?: number) =>
    invoke<WebPageFetchResponse>("fetch_webpage_direct", {
      url,
      maxChars: maxChars ?? 14000,
    }),

  // Plugins
  listPlugins: (projectId?: string | null) =>
    invoke<DiscoveredPlugin[]>("list_plugins", {
      projectId: projectId ?? null,
    }),
  setPluginEnabled: (
    pluginId: string,
    scope: string,
    enabled: boolean,
    installPath: string
  ) =>
    invoke<void>("set_plugin_enabled", {
      pluginId,
      scope,
      enabled,
      installPath,
    }),
  installPlugin: (sourcePath: string, scope: "global" | "workspace") =>
    invoke<DiscoveredPlugin>("install_plugin", { sourcePath, scope }),
  uninstallPlugin: (pluginId: string, installPath: string) =>
    invoke<void>("uninstall_plugin_cmd", { pluginId, installPath }),
  syncPluginMcpTools: (pluginId: string, installPath: string) =>
    invoke<PluginToolManifest[]>("sync_plugin_mcp_tools", {
      pluginId,
      installPath,
    }),

  // Agent Swarm
  startSwarm: (req: {
    conversation_id?: string | null;
    project_id?: string | null;
    goal: string;
    coordinator_model: string;
    workers?: SwarmWorkerSpec[] | null;
    max_concurrency?: number | null;
  }) => invoke<SwarmDetailPayload>("start_swarm", { req }),
  listSwarmSessions: (projectId?: string | null) =>
    invoke<SwarmSessionRecord[]>("list_swarm_sessions", {
      projectId: projectId ?? null,
    }),
  getSwarmDetail: (sessionId: string) =>
    invoke<SwarmDetailPayload>("get_swarm_detail", { sessionId }),
  pauseSwarm: (sessionId: string, paused: boolean) =>
    invoke<void>("pause_swarm", { sessionId, paused }),
  cancelSwarm: (sessionId: string) =>
    invoke<void>("cancel_swarm", { sessionId }),
  cancelSwarmWorker: (sessionId: string, workerId: String) =>
    invoke<void>("cancel_swarm_worker", { sessionId, workerId }),
  postSwarmMessage: (
    sessionId: string,
    content: string,
    recipient?: string | null
  ) =>
    invoke<SwarmMessageRecord>("post_swarm_message", {
      sessionId,
      content,
      recipient: recipient ?? null,
    }),
  mergeSwarmWorker: (workerId: string) =>
    invoke<string[]>("merge_swarm_worker", { workerId }),
  discardSwarmWorker: (workerId: string) =>
    invoke<void>("discard_swarm_worker", { workerId }),

  // Interactive PTY Terminal
  listAvailableShells: () => invoke<ShellOption[]>("list_available_shells"),
  spawnPtySession: (params: {
    sessionId: string;
    shellId?: string | null;
    cols: number;
    rows: number;
  }) =>
    invoke<PtySessionInfo>("spawn_pty_session", {
      sessionId: params.sessionId,
      shellId: params.shellId ?? null,
      cols: params.cols,
      rows: params.rows,
    }),
  setActivePtySession: (sessionId: string) =>
    invoke<void>("set_active_pty_session", { sessionId }),
  writePtySession: (sessionId: string, data: string) =>
    invoke<void>("write_pty_session", { sessionId, data }),
  resizePtySession: (sessionId: string, cols: number, rows: number) =>
    invoke<void>("resize_pty_session", { sessionId, cols, rows }),
  closePtySession: (sessionId: string) =>
    invoke<void>("close_pty_session", { sessionId }),
  readPtyOutput: (sessionId?: string | null, tailLines?: number) =>
    invoke<{
      session_id: string;
      shell: string;
      cwd: string;
      total_lines: number;
      output: string;
    }>("read_pty_output", {
      sessionId: sessionId ?? null,
      tailLines: tailLines ?? 80,
    }),

  // Editable Workspace Files & Checkpoints
  writeWorkspaceFile: (path: string, content: string) =>
    invoke<void>("write_workspace_file", { path, content }),
  listCheckpoints: (conversationId: string) =>
    invoke<CheckpointRecord[]>("list_checkpoints", { conversationId }),
  getCheckpointDiff: (checkpointId: string) =>
    invoke<string>("get_checkpoint_diff", { checkpointId }),
  restoreCheckpoint: (checkpointId: string) =>
    invoke<string[]>("restore_checkpoint", { checkpointId }),

  // Local RAG & Symbols
  indexWorkspaceRag: () => invoke<RagIndexReport>("index_workspace_rag"),
  getRagStatus: () => invoke<RagStatus>("get_rag_status"),
  semanticSearchDirect: (query: string, topK?: number) =>
    invoke<RagSearchResult[]>("semantic_search_direct", {
      query,
      topK: topK ?? 8,
    }),
  listWorkspaceSymbols: (query?: string) =>
    invoke<WorkspaceSymbolItem[]>("list_workspace_symbols", {
      query: query ?? null,
    }),

  // Live Diagnostics & Test Runner
  runWorkspaceDiagnostics: () =>
    invoke<DiagnosticsReport>("run_workspace_diagnostics"),
  runWorkspaceTests: (filter?: string) =>
    invoke<TestRunReport>("run_workspace_tests", { filter: filter ?? null }),
};

export async function subscribeEvents(handlers: {
  onStreamToken: (e: StreamTokenEvent) => void;
  onAgentStatus: (e: AgentStatusEvent) => void;
  onToolExecution: (e: ToolExecutionEvent) => void;
  onApprovalRequest: (e: ApprovalRequestEvent) => void;
  onAgentFinished: (e: AgentFinishedEvent) => void;
  onModeResolved: (e: ModeResolvedEvent) => void;
  onTaskPlanUpdated: (plan: TaskPlanRecord) => void;
  onPullProgress: (e: PullProgressEvent) => void;
  onWorkspaceChanged: (root: string) => void;
  onSwarmUpdated: (payload: SwarmDetailPayload) => void;
}): Promise<UnlistenFn[]> {
  return Promise.all([
    listen<StreamTokenEvent>("stream_token", (ev) =>
      handlers.onStreamToken(ev.payload)
    ),
    listen<AgentStatusEvent>("agent_status", (ev) =>
      handlers.onAgentStatus(ev.payload)
    ),
    listen<ToolExecutionEvent>("tool_execution_event", (ev) =>
      handlers.onToolExecution(ev.payload)
    ),
    listen<ApprovalRequestEvent>("approval_requested", (ev) =>
      handlers.onApprovalRequest(ev.payload)
    ),
    listen<AgentFinishedEvent>("agent_finished", (ev) =>
      handlers.onAgentFinished(ev.payload)
    ),
    listen<ModeResolvedEvent>("mode_resolved", (ev) =>
      handlers.onModeResolved(ev.payload)
    ),
    listen<TaskPlanRecord>("task_plan_updated", (ev) =>
      handlers.onTaskPlanUpdated(ev.payload)
    ),
    listen<PullProgressEvent>("pull_progress", (ev) =>
      handlers.onPullProgress(ev.payload)
    ),
    listen<string>("workspace_changed", (ev) =>
      handlers.onWorkspaceChanged(ev.payload)
    ),
    listen<SwarmDetailPayload>("swarm_updated", (ev) =>
      handlers.onSwarmUpdated(ev.payload)
    ),
  ]);
}
