import { create } from "zustand";
import { api } from "../services/api";
import type {
  AgentFinishedEvent,
  AgentMode,
  AgentStatusEvent,
  ApprovalRequestEvent,
  CheckpointRecord,
  ConversationRecord,
  DiagnosticsReport,
  DiscoveredPlugin,
  EffectiveConfig,
  FileNode,
  GlobalSettings,
  InstalledModel,
  MessageRecord,
  ModeResolvedEvent,
  ModelProfile,
  OllamaConnectionStatus,
  PermissionLevel,
  ProjectContextInfo,
  ProjectRecord,
  PullProgressEvent,
  RagIndexReport,
  RagStatus,
  StreamTokenEvent,
  SwarmDetailPayload,
  SwarmSessionRecord,
  SwarmWorkerSpec,
  TaskPlanRecord,
  TestRunReport,
  ToolExecutionEvent,
  ToolLogRecord,
  WebSearchResultItem,
} from "../types";

export type AppPage = "chat" | "models" | "plugins" | "settings";
export type LayoutMode = "ide" | "manager";
export type LeftRailTab = "explorer" | "chats";
export type BottomPanelTab =
  | "terminal"
  | "problems"
  | "tests"
  | "logs"
  | "web"
  | "git";

export interface OpenFileTab {
  path: string;
  content: string;
  originalContent: string;
  dirty: boolean;
}

export interface WebActivityEntry {
  id: string;
  kind: "search" | "fetch";
  queryOrUrl: string;
  title?: string;
  summary: string;
  urls?: WebSearchResultItem[];
  timestamp: string;
}

export interface AttachedImageItem {
  id: string;
  name: string;
  mimeType: string;
  dataUrl: string; // full data:image/...;base64,...
  base64: string; // raw base64 without prefix for Ollama
}

export interface AppState {
  // Navigation & Antigravity Shell
  activePage: AppPage;
  layoutMode: LayoutMode;
  leftRailTab: LeftRailTab;
  leftSidebarOpen: boolean;
  agentPaneOpen: boolean;
  bottomPanelOpen: boolean;
  bottomPanelTab: BottomPanelTab;
  activeCenterTab: string;
  commandPaletteOpen: boolean;

  // Ollama & Config
  connection: OllamaConnectionStatus | null;
  installedModels: InstalledModel[];
  selectedModel: string | null;
  globalSettings: GlobalSettings | null;
  profiles: ModelProfile[];
  effectiveConfig: EffectiveConfig | null;
  pullQueue: Record<string, PullProgressEvent>;

  // Workspace
  activeProject: ProjectRecord | null;
  projectContext: ProjectContextInfo | null;
  recentProjects: ProjectRecord[];
  fileTree: FileNode[];
  gitStatus: {
    branch: string;
    clean: boolean;
    modified: string[];
    added: string[];
    deleted: string[];
    untracked: string[];
  } | null;
  openFiles: OpenFileTab[];
  editorJump: { path: string; line: number; ts: number } | null;

  // Conversations & Agent
  conversations: ConversationRecord[];
  activeConversation: ConversationRecord | null;
  messages: MessageRecord[];
  toolLogs: ToolLogRecord[];
  taskPlan: TaskPlanRecord | null;
  attachedFiles: string[];
  attachedImages: AttachedImageItem[];
  draftPrompt: string;
  isStreaming: boolean;
  streamingContent: string;
  streamingThinking: string;
  agentStatus: AgentStatusEvent | null;
  resolvedMode: ModeResolvedEvent | null;
  liveToolEvents: ToolExecutionEvent[];
  pendingApproval: ApprovalRequestEvent | null;
  lastError: string | null;
  webActivity: WebActivityEntry[];

  // Phase 1: Checkpoints
  checkpoints: CheckpointRecord[];

  // Phase 2: Local RAG
  ragStatus: RagStatus | null;
  ragIndexing: boolean;

  // Phase 4: Diagnostics & Tests
  diagnostics: DiagnosticsReport | null;
  diagnosticsRunning: boolean;
  testReport: TestRunReport | null;
  testsRunning: boolean;

  // Plugins & Swarm
  plugins: DiscoveredPlugin[];
  swarmSessions: SwarmSessionRecord[];
  activeSwarm: SwarmDetailPayload | null;

  // Actions
  setActivePage: (page: AppPage) => void;
  setLayoutMode: (mode: LayoutMode) => void;
  setLeftRailTab: (tab: LeftRailTab) => void;
  setLeftSidebarOpen: (open: boolean) => void;
  setAgentPaneOpen: (open: boolean) => void;
  setBottomPanelOpen: (open: boolean) => void;
  setBottomPanelTab: (tab: BottomPanelTab) => void;
  setActiveCenterTab: (tab: string) => void;
  setCommandPaletteOpen: (open: boolean) => void;

  setSelectedModel: (model: string | null) => void;
  setDraftPrompt: (prompt: string) => void;
  addAttachedFile: (path: string) => void;
  removeAttachedFile: (path: string) => void;
  addAttachedImage: (img: AttachedImageItem) => void;
  removeAttachedImage: (id: string) => void;
  clearAttachedImages: () => void;
  addWebActivity: (entry: WebActivityEntry) => void;

  refreshConnectionAndModels: () => Promise<void>;
  refreshSettingsAndProfiles: () => Promise<void>;
  refreshEffectiveConfig: () => Promise<void>;
  toggleWebBrowsing: () => Promise<void>;

  openWorkspacePath: (path: string) => Promise<void>;
  refreshWorkspaceState: () => Promise<void>;
  openFilePreview: (path: string) => Promise<void>;
  openFileAtLine: (path: string, line: number) => Promise<void>;
  updateOpenFileContent: (path: string, nextContent: string) => void;
  saveOpenFile: (path: string, contentOverride?: string) => Promise<void>;
  closeFileTab: (path: string) => void;

  loadConversations: () => Promise<void>;
  createNewConversation: (opts?: {
    title?: string;
    mode?: AgentMode;
    permissionLevel?: PermissionLevel;
  }) => Promise<ConversationRecord | null>;
  selectConversation: (id: string) => Promise<void>;
  updateActiveConversationMeta: (patch: {
    title?: string;
    model?: string | null;
    mode?: AgentMode;
    permission_level?: PermissionLevel;
  }) => Promise<void>;
  deleteConversation: (id: string) => Promise<void>;
  sendPrompt: (
    text: string,
    opts?: { images?: string[]; attachedFiles?: string[] }
  ) => Promise<void>;
  cancelActiveRun: () => Promise<void>;
  respondApproval: (approved: boolean) => Promise<void>;
  sendTerminalToAgent: (output: string, shellLabel?: string) => void;

  // Checkpoints
  refreshCheckpoints: (conversationId?: string) => Promise<void>;
  restoreCheckpointById: (checkpointId: string) => Promise<string[]>;

  // RAG
  refreshRagStatus: () => Promise<void>;
  indexWorkspaceRag: () => Promise<RagIndexReport | null>;

  // Diagnostics & Tests
  refreshDiagnostics: () => Promise<void>;
  runTests: (filter?: string) => Promise<void>;

  // Plugins
  refreshPlugins: () => Promise<void>;
  setPluginEnabled: (
    pluginId: string,
    scope: string,
    enabled: boolean,
    installPath: string
  ) => Promise<void>;
  installPlugin: (
    sourcePath: string,
    scope: "global" | "workspace"
  ) => Promise<DiscoveredPlugin>;
  uninstallPlugin: (pluginId: string, installPath: string) => Promise<void>;

  // Swarm
  loadSwarmSessions: () => Promise<void>;
  selectSwarmSession: (sessionId: string) => Promise<void>;
  startSwarm: (req: {
    goal: string;
    coordinatorModel: string;
    workers?: SwarmWorkerSpec[] | null;
    maxConcurrency?: number | null;
  }) => Promise<void>;
  pauseSwarm: (sessionId: string, paused: boolean) => Promise<void>;
  cancelSwarm: (sessionId: string) => Promise<void>;
  cancelSwarmWorker: (sessionId: string, workerId: string) => Promise<void>;
  postSwarmMessage: (
    sessionId: string,
    content: string,
    recipient?: string | null
  ) => Promise<void>;
  mergeSwarmWorker: (workerId: string) => Promise<string[]>;
  discardSwarmWorker: (workerId: string) => Promise<void>;

  // Event Handlers
  handleStreamToken: (ev: StreamTokenEvent) => void;
  handleAgentStatus: (ev: AgentStatusEvent) => void;
  handleToolExecution: (ev: ToolExecutionEvent) => void;
  handleApprovalRequest: (ev: ApprovalRequestEvent) => void;
  handleAgentFinished: (ev: AgentFinishedEvent) => void;
  handleModeResolved: (ev: ModeResolvedEvent) => void;
  handleTaskPlanUpdated: (plan: TaskPlanRecord) => void;
  handlePullProgress: (ev: PullProgressEvent) => void;
  handleSwarmUpdated: (payload: SwarmDetailPayload) => void;
}

// Module-level stream token batcher (flushes at most once per animation frame)
let _pendingStreamContent = "";
let _pendingStreamThinking = "";
let _streamRafId: number | null = null;
let _streamConvId: string | null = null;

function clearPendingStreamBuffer() {
  _pendingStreamContent = "";
  _pendingStreamThinking = "";
  _streamConvId = null;
  if (_streamRafId !== null) {
    cancelAnimationFrame(_streamRafId);
    _streamRafId = null;
  }
}

export const useAppStore = create<AppState>((set, get) => ({
  activePage: "chat",
  layoutMode: "ide",
  leftRailTab: "explorer",
  leftSidebarOpen: true,
  agentPaneOpen: true,
  bottomPanelOpen: false,
  bottomPanelTab: "terminal",
  activeCenterTab: "overview",
  commandPaletteOpen: false,

  connection: null,
  installedModels: [],
  selectedModel: null,
  globalSettings: null,
  profiles: [],
  effectiveConfig: null,
  pullQueue: {},

  activeProject: null,
  projectContext: null,
  recentProjects: [],
  fileTree: [],
  gitStatus: null,
  openFiles: [],
  editorJump: null,

  conversations: [],
  activeConversation: null,
  messages: [],
  toolLogs: [],
  taskPlan: null,
  attachedFiles: [],
  attachedImages: [],
  draftPrompt: "",
  isStreaming: false,
  streamingContent: "",
  streamingThinking: "",
  agentStatus: null,
  resolvedMode: null,
  liveToolEvents: [],
  pendingApproval: null,
  lastError: null,
  webActivity: [],

  checkpoints: [],
  ragStatus: null,
  ragIndexing: false,
  diagnostics: null,
  diagnosticsRunning: false,
  testReport: null,
  testsRunning: false,

  plugins: [],
  swarmSessions: [],
  activeSwarm: null,

  setActivePage: (activePage) => set({ activePage }),
  setLayoutMode: (layoutMode) => set({ layoutMode }),
  setLeftRailTab: (leftRailTab) => set({ leftRailTab }),
  setLeftSidebarOpen: (leftSidebarOpen) => set({ leftSidebarOpen }),
  setAgentPaneOpen: (agentPaneOpen) => set({ agentPaneOpen }),
  setBottomPanelOpen: (bottomPanelOpen) => set({ bottomPanelOpen }),
  setBottomPanelTab: (bottomPanelTab) =>
    set({ bottomPanelTab, bottomPanelOpen: true }),
  setActiveCenterTab: (activeCenterTab) => set({ activeCenterTab }),
  setCommandPaletteOpen: (commandPaletteOpen) => set({ commandPaletteOpen }),

  setSelectedModel: (model) => {
    set({ selectedModel: model });
    void get().refreshEffectiveConfig();
  },
  setDraftPrompt: (draftPrompt) => set({ draftPrompt }),
  addAttachedFile: (path) =>
    set((s) =>
      s.attachedFiles.includes(path)
        ? s
        : { attachedFiles: [...s.attachedFiles, path] }
    ),
  removeAttachedFile: (path) =>
    set((s) => ({
      attachedFiles: s.attachedFiles.filter((p) => p !== path),
    })),
  addAttachedImage: (img) =>
    set((s) => ({ attachedImages: [...s.attachedImages, img] })),
  removeAttachedImage: (id) =>
    set((s) => ({
      attachedImages: s.attachedImages.filter((i) => i.id !== id),
    })),
  clearAttachedImages: () => set({ attachedImages: [] }),
  addWebActivity: (entry) =>
    set((s) => ({ webActivity: [entry, ...s.webActivity].slice(0, 30) })),

  refreshConnectionAndModels: async () => {
    try {
      const connection = await api.checkOllamaConnection();
      set({ connection });
      if (connection.connected) {
        const installedModels = await api.listInstalledModels();
        const current = get().selectedModel;
        const globalDefault = get().globalSettings?.default_model;
        const nextModel =
          current && installedModels.some((m) => m.name === current)
            ? current
            : globalDefault &&
                installedModels.some((m) => m.name === globalDefault)
              ? globalDefault
              : installedModels.find((m) => !m.capabilities.embedding)?.name ??
                installedModels[0]?.name ??
                null;
        set({ installedModels, selectedModel: nextModel });
        await get().refreshEffectiveConfig();
      } else {
        set({ installedModels: [] });
      }
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  refreshSettingsAndProfiles: async () => {
    try {
      const [globalSettings, profiles, recentProjects] = await Promise.all([
        api.getGlobalSettings(),
        api.listModelProfiles(),
        api.listRecentProjects(),
      ]);
      set({ globalSettings, profiles, recentProjects });
      await Promise.all([
        get().refreshPlugins(),
        get().loadSwarmSessions(),
        get().refreshEffectiveConfig(),
      ]);
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  refreshEffectiveConfig: async () => {
    const model = get().selectedModel;
    if (!model) return;
    try {
      const eff = await api.computeEffectiveConfig(
        model,
        get().activeProject?.id ?? null,
        get().activeConversation?.id ?? null
      );
      set({ effectiveConfig: eff });
    } catch {
      // ignore transient errors
    }
  },

  toggleWebBrowsing: async () => {
    const gs = get().globalSettings;
    if (!gs) return;
    const next: GlobalSettings = {
      ...gs,
      web_browsing_enabled: !gs.web_browsing_enabled,
    };
    const saved = await api.saveGlobalSettings(next);
    set({ globalSettings: saved });
  },

  openWorkspacePath: async (path) => {
    try {
      const res = await api.openWorkspace(path);
      set({
        activeProject: res.project,
        projectContext: res.context,
        fileTree: res.tree,
        openFiles: [],
        activeCenterTab: "overview",
        diagnostics: null,
        testReport: null,
        lastError: null,
      });
      await Promise.all([
        get().refreshWorkspaceState(),
        get().loadConversations(),
        get().refreshPlugins(),
        get().loadSwarmSessions(),
        get().refreshRagStatus(),
        api.listRecentProjects().then((recentProjects) =>
          set({ recentProjects })
        ),
      ]);
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  refreshWorkspaceState: async () => {
    if (!get().activeProject) return;
    try {
      const [fileTree, gitStatus] = await Promise.all([
        api.getWorkspaceTree(),
        api.getWorkspaceGitStatus().catch(() => null),
      ]);
      set({ fileTree, gitStatus });
    } catch {
      // ignore
    }
  },

  openFilePreview: async (path) => {
    const existing = get().openFiles.find((f) => f.path === path);
    if (existing) {
      set({ activeCenterTab: `file:${path}` });
      return;
    }
    try {
      const content = await api.readWorkspaceFile(path);
      set((s) => ({
        openFiles: [
          ...s.openFiles,
          { path, content, originalContent: content, dirty: false },
        ],
        activeCenterTab: `file:${path}`,
        activePage: "chat",
        layoutMode: "ide",
      }));
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  openFileAtLine: async (path, line) => {
    await get().openFilePreview(path);
    set({ editorJump: { path, line, ts: Date.now() } });
  },

  updateOpenFileContent: (path, nextContent) => {
    set((s) => ({
      openFiles: s.openFiles.map((f) =>
        f.path === path
          ? {
              ...f,
              content: nextContent,
              dirty: nextContent !== f.originalContent,
            }
          : f
      ),
    }));
  },

  saveOpenFile: async (path, contentOverride) => {
    const tab = get().openFiles.find((f) => f.path === path);
    if (!tab) return;
    const contentToSave = contentOverride ?? tab.content;
    try {
      await api.writeWorkspaceFile(path, contentToSave);
      set((s) => ({
        openFiles: s.openFiles.map((f) =>
          f.path === path
            ? {
                ...f,
                content: contentToSave,
                originalContent: contentToSave,
                dirty: false,
              }
            : f
        ),
        lastError: null,
      }));
      void get().refreshWorkspaceState();
    } catch (e) {
      set({ lastError: `Failed to save ${path}: ${String(e)}` });
    }
  },

  closeFileTab: (path) => {
    set((s) => {
      const remaining = s.openFiles.filter((f) => f.path !== path);
      const nextTab =
        s.activeCenterTab === `file:${path}`
          ? remaining.length > 0
            ? `file:${remaining[remaining.length - 1].path}`
            : "overview"
          : s.activeCenterTab;
      return { openFiles: remaining, activeCenterTab: nextTab };
    });
  },

  loadConversations: async () => {
    try {
      const pid = get().activeProject?.id ?? null;
      const conversations = await api.listConversations(pid);
      set({ conversations });
      const activeId = get().activeConversation?.id;
      if (activeId && conversations.some((c) => c.id === activeId)) {
        return;
      }
      if (conversations.length > 0) {
        await get().selectConversation(conversations[0].id);
      } else {
        set({
          activeConversation: null,
          messages: [],
          toolLogs: [],
          taskPlan: null,
          checkpoints: [],
        });
      }
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  createNewConversation: async (opts) => {
    try {
      const conv = await api.createConversation({
        projectId: get().activeProject?.id ?? null,
        title: opts?.title ?? null,
        model: get().selectedModel,
        mode: opts?.mode ?? "auto",
        permissionLevel:
          opts?.permissionLevel ??
          get().globalSettings?.default_permission_level ??
          "standard_autonomy",
      });
      set((s) => ({
        conversations: [conv, ...s.conversations],
        activeConversation: conv,
        messages: [],
        toolLogs: [],
        taskPlan: null,
        checkpoints: [],
        liveToolEvents: [],
        streamingContent: "",
        streamingThinking: "",
        resolvedMode: null,
        activePage: "chat",
        agentPaneOpen: true,
      }));
      return conv;
    } catch (e) {
      set({ lastError: String(e) });
      return null;
    }
  },

  selectConversation: async (id) => {
    try {
      const detail = await api.getConversationDetail(id);
      set({
        activeConversation: detail.conversation,
        messages: detail.messages,
        toolLogs: detail.tool_logs,
        taskPlan: detail.task_plan,
        liveToolEvents: [],
        streamingContent: "",
        streamingThinking: "",
        resolvedMode: null,
        lastError: null,
      });
      if (detail.conversation.model) {
        const has = get().installedModels.some(
          (m) => m.name === detail.conversation.model
        );
        if (has) set({ selectedModel: detail.conversation.model });
      }
      await Promise.all([
        get().refreshEffectiveConfig(),
        get().refreshCheckpoints(id),
      ]);
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  updateActiveConversationMeta: async (patch) => {
    const conv = get().activeConversation;
    if (!conv) return;
    try {
      const updated = await api.updateConversationSettings({
        id: conv.id,
        ...patch,
      });
      set((s) => ({
        activeConversation: updated,
        conversations: s.conversations.map((c) =>
          c.id === updated.id ? updated : c
        ),
      }));
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  deleteConversation: async (id) => {
    try {
      await api.deleteConversation(id);
      const remaining = get().conversations.filter((c) => c.id !== id);
      set({ conversations: remaining });
      if (get().activeConversation?.id === id) {
        if (remaining.length > 0) {
          await get().selectConversation(remaining[0].id);
        } else {
          set({
            activeConversation: null,
            messages: [],
            toolLogs: [],
            taskPlan: null,
            checkpoints: [],
          });
        }
      }
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  sendPrompt: async (text, opts) => {
    const trimmed = text.trim();
    const imagesToSend =
      opts?.images ?? get().attachedImages.map((i) => i.base64);
    if (!trimmed && imagesToSend.length === 0) return;

    const model = get().selectedModel;
    if (!model) {
      set({ lastError: "No Ollama model selected. Check Ollama status." });
      return;
    }

    let conv = get().activeConversation;
    if (!conv) {
      conv = await get().createNewConversation();
      if (!conv) return;
    }

    const attached = opts?.attachedFiles ?? [...get().attachedFiles];
    set({
      isStreaming: true,
      streamingContent: "",
      streamingThinking: "",
      liveToolEvents: [],
      lastError: null,
      draftPrompt: "",
      attachedFiles: [],
      attachedImages: [],
    });

    const attachmentsObj =
      imagesToSend.length > 0
        ? JSON.stringify({ files: attached, images: imagesToSend })
        : attached.length > 0
          ? JSON.stringify(attached)
          : null;

    // Optimistic user bubble
    const optimistic: MessageRecord = {
      id: `local-${Date.now()}`,
      conversation_id: conv.id,
      role: "user",
      content: trimmed,
      thinking: null,
      tool_calls_json: null,
      tool_call_id: null,
      tool_name: null,
      attachments_json: attachmentsObj,
      metadata_json: null,
      created_at: new Date().toISOString(),
    };
    set((s) => ({ messages: [...s.messages, optimistic] }));

    try {
      await api.sendAgentMessage({
        conversation_id: conv.id,
        prompt: trimmed,
        model,
        attached_files: attached,
        images: imagesToSend,
      });
    } catch (e) {
      set({ isStreaming: false, lastError: String(e) });
    }
  },

  cancelActiveRun: async () => {
    const conv = get().activeConversation;
    if (!conv) return;
    try {
      await api.cancelAgentRun(conv.id);
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  respondApproval: async (approved) => {
    const req = get().pendingApproval;
    if (!req) return;
    try {
      await api.respondToolApproval(req.approval_id, approved);
      set({ pendingApproval: null });
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  sendTerminalToAgent: (output, shellLabel) => {
    const label = shellLabel ? ` (${shellLabel})` : "";
    const block = `\n\n### Active Terminal Output${label}\n\`\`\`\n${output}\n\`\`\`\n`;
    set((s) => ({
      draftPrompt: (s.draftPrompt ? s.draftPrompt : "") + block,
      agentPaneOpen: true,
      activePage: "chat",
    }));
  },

  // Checkpoints
  refreshCheckpoints: async (conversationId) => {
    const cid = conversationId ?? get().activeConversation?.id;
    if (!cid) {
      set({ checkpoints: [] });
      return;
    }
    try {
      const checkpoints = await api.listCheckpoints(cid);
      set({ checkpoints });
    } catch {
      // ignore
    }
  },

  restoreCheckpointById: async (checkpointId) => {
    const restored = await api.restoreCheckpoint(checkpointId);
    // Refresh any open file tabs that were restored
    const currentOpen = get().openFiles;
    const updated: OpenFileTab[] = [];
    for (const f of currentOpen) {
      try {
        const fresh = await api.readWorkspaceFile(f.path);
        updated.push({
          path: f.path,
          content: fresh,
          originalContent: fresh,
          dirty: false,
        });
      } catch {
        // File may have been removed by checkpoint restore
      }
    }
    set({ openFiles: updated });
    await Promise.all([
      get().refreshWorkspaceState(),
      get().refreshCheckpoints(),
    ]);
    return restored;
  },

  // RAG
  refreshRagStatus: async () => {
    if (!get().activeProject) {
      set({ ragStatus: null });
      return;
    }
    try {
      const ragStatus = await api.getRagStatus();
      set({ ragStatus });
    } catch {
      // ignore
    }
  },

  indexWorkspaceRag: async () => {
    if (!get().activeProject) return null;
    set({ ragIndexing: true, lastError: null });
    try {
      const report = await api.indexWorkspaceRag();
      await get().refreshRagStatus();
      return report;
    } catch (e) {
      set({ lastError: `RAG indexing failed: ${String(e)}` });
      return null;
    } finally {
      set({ ragIndexing: false });
    }
  },

  // Diagnostics & Tests
  refreshDiagnostics: async () => {
    if (!get().activeProject) return;
    set({ diagnosticsRunning: true });
    try {
      const diagnostics = await api.runWorkspaceDiagnostics();
      set({ diagnostics });
    } catch (e) {
      set({ lastError: `Diagnostics failed: ${String(e)}` });
    } finally {
      set({ diagnosticsRunning: false });
    }
  },

  runTests: async (filter) => {
    if (!get().activeProject) return;
    set({ testsRunning: true });
    try {
      const testReport = await api.runWorkspaceTests(filter);
      set({ testReport });
    } catch (e) {
      set({ lastError: `Test run failed: ${String(e)}` });
    } finally {
      set({ testsRunning: false });
    }
  },

  // Plugins
  refreshPlugins: async () => {
    try {
      const plugins = await api.listPlugins(get().activeProject?.id ?? null);
      set({ plugins });
    } catch {
      // ignore
    }
  },

  setPluginEnabled: async (pluginId, scope, enabled, installPath) => {
    await api.setPluginEnabled(pluginId, scope, enabled, installPath);
    await get().refreshPlugins();
  },

  installPlugin: async (sourcePath, scope) => {
    const installed = await api.installPlugin(sourcePath, scope);
    await get().refreshPlugins();
    return installed;
  },

  uninstallPlugin: async (pluginId, installPath) => {
    await api.uninstallPlugin(pluginId, installPath);
    await get().refreshPlugins();
  },

  // Swarm
  loadSwarmSessions: async () => {
    try {
      const swarmSessions = await api.listSwarmSessions(
        get().activeProject?.id ?? null
      );
      set({ swarmSessions });
    } catch {
      // ignore
    }
  },

  selectSwarmSession: async (sessionId) => {
    try {
      const detail = await api.getSwarmDetail(sessionId);
      set({ activeSwarm: detail });
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  startSwarm: async (req) => {
    try {
      const detail = await api.startSwarm({
        conversation_id: get().activeConversation?.id ?? null,
        project_id: get().activeProject?.id ?? null,
        goal: req.goal,
        coordinator_model: req.coordinatorModel,
        workers: req.workers ?? null,
        max_concurrency: req.maxConcurrency ?? null,
      });
      set((s) => ({
        activeSwarm: detail,
        swarmSessions: [
          detail.session,
          ...s.swarmSessions.filter((x) => x.id !== detail.session.id),
        ],
        activeCenterTab: "swarm",
      }));
    } catch (e) {
      set({ lastError: String(e) });
    }
  },

  pauseSwarm: async (sessionId, paused) => {
    await api.pauseSwarm(sessionId, paused);
    await get().selectSwarmSession(sessionId);
  },

  cancelSwarm: async (sessionId) => {
    await api.cancelSwarm(sessionId);
    await get().selectSwarmSession(sessionId);
  },

  cancelSwarmWorker: async (sessionId, workerId) => {
    await api.cancelSwarmWorker(sessionId, workerId);
    await get().selectSwarmSession(sessionId);
  },

  postSwarmMessage: async (sessionId, content, recipient) => {
    await api.postSwarmMessage(sessionId, content, recipient ?? null);
    await get().selectSwarmSession(sessionId);
  },

  mergeSwarmWorker: async (workerId) => {
    const merged = await api.mergeSwarmWorker(workerId);
    await get().refreshWorkspaceState();
    const sid = get().activeSwarm?.session.id;
    if (sid) await get().selectSwarmSession(sid);
    return merged;
  },

  discardSwarmWorker: async (workerId) => {
    await api.discardSwarmWorker(workerId);
    const sid = get().activeSwarm?.session.id;
    if (sid) await get().selectSwarmSession(sid);
  },

  // Streaming & Event Handlers (batched per animation frame for smooth 60fps UI)
  handleStreamToken: (ev) => {
    const activeId = get().activeConversation?.id;
    if (activeId && ev.conversation_id !== activeId) return;
    if (_streamConvId && _streamConvId !== ev.conversation_id) {
      clearPendingStreamBuffer();
    }
    _streamConvId = ev.conversation_id;
    if (ev.kind === "thinking") {
      _pendingStreamThinking += ev.delta;
    } else {
      _pendingStreamContent += ev.delta;
    }
    if (_streamRafId === null) {
      _streamRafId = requestAnimationFrame(() => {
        _streamRafId = null;
        if (!_pendingStreamContent && !_pendingStreamThinking) return;
        const cDelta = _pendingStreamContent;
        const tDelta = _pendingStreamThinking;
        const cid = _streamConvId;
        _pendingStreamContent = "";
        _pendingStreamThinking = "";
        const curActive = get().activeConversation?.id;
        if (cid && curActive && cid !== curActive) return;
        set((s) => ({
          streamingContent: cDelta
            ? s.streamingContent + cDelta
            : s.streamingContent,
          streamingThinking: tDelta
            ? s.streamingThinking + tDelta
            : s.streamingThinking,
        }));
      });
    }
  },

  handleAgentStatus: (ev) => {
    const activeId = get().activeConversation?.id;
    if (activeId && ev.conversation_id !== activeId) return;
    set({ agentStatus: ev });
  },

  handleToolExecution: (ev) => {
    const activeId = get().activeConversation?.id;
    if (activeId && ev.conversation_id !== activeId) return;
    set((s) => {
      const idx = s.liveToolEvents.findIndex(
        (t) => t.tool_call_id === ev.tool_call_id
      );
      const next = [...s.liveToolEvents];
      if (idx >= 0) next[idx] = ev;
      else next.push(ev);
      return { liveToolEvents: next };
    });
  },

  handleApprovalRequest: (ev) => {
    set({ pendingApproval: ev });
  },

  handleAgentFinished: (ev) => {
    const activeId = get().activeConversation?.id;
    if (activeId && ev.conversation_id !== activeId) return;
    clearPendingStreamBuffer();
    set({
      isStreaming: false,
      streamingContent: "",
      streamingThinking: "",
      agentStatus: null,
      lastError: ev.error ?? null,
    });
    if (activeId) {
      void api.getConversationDetail(activeId).then((detail) => {
        set({
          activeConversation: detail.conversation,
          messages: detail.messages,
          toolLogs: detail.tool_logs,
          taskPlan: detail.task_plan,
        });
      });
      void get().refreshCheckpoints(activeId);
    }
    void get().loadConversations();
    void get().refreshWorkspaceState();
  },

  handleModeResolved: (ev) => {
    const activeId = get().activeConversation?.id;
    if (activeId && ev.conversation_id !== activeId) return;
    set({ resolvedMode: ev });
  },

  handleTaskPlanUpdated: (plan) => {
    const activeId = get().activeConversation?.id;
    if (activeId && plan.conversation_id !== activeId) return;
    set({ taskPlan: plan });
  },

  handlePullProgress: (ev) => {
    set((s) => {
      const next = { ...s.pullQueue };
      if (ev.done && !ev.error) {
        delete next[ev.model];
        void get().refreshConnectionAndModels();
      } else {
        next[ev.model] = ev;
      }
      return { pullQueue: next };
    });
  },

  handleSwarmUpdated: (payload) => {
    set((s) => ({
      activeSwarm:
        s.activeSwarm?.session.id === payload.session.id || !s.activeSwarm
          ? payload
          : s.activeSwarm,
      swarmSessions: [
        payload.session,
        ...s.swarmSessions.filter((x) => x.id !== payload.session.id),
      ],
    }));
  },
}));
