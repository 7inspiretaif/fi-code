export type AgentMode = "auto" | "agent" | "plan" | "ask" | "debug" | "review";
export type ThemeMode = "system" | "light" | "dark";
export type PermissionLevel =
  | "ask_before_actions"
  | "standard_autonomy"
  | "full_workspace_autonomy";

export type ConfigLayerSource =
  | "global_default"
  | "profile"
  | "model_specific"
  | "project_override"
  | "conversation_override";

export interface GenerationParams {
  temperature: number | null;
  top_p: number | null;
  top_k: number | null;
  min_p: number | null;
  repeat_penalty: number | null;
  repeat_last_n: number | null;
  seed: number | null;
  num_predict: number | null;
  stop: string[] | null;
  mirostat: number | null;
  mirostat_tau: number | null;
  mirostat_eta: number | null;
  typical_p: number | null;
  presence_penalty: number | null;
  frequency_penalty: number | null;
}

export interface ResourceParams {
  num_ctx: number | null;
  num_gpu: number | null;
  num_thread: number | null;
  num_batch: number | null;
  keep_alive: string | null;
}

export interface GlobalSettings {
  ollama_url: string;
  default_model: string | null;
  default_profile_id: string | null;
  default_permission_level: PermissionLevel;
  default_system_prompt: string;
  max_agent_iterations: number;
  tool_retry_limit: number;
  context_auto_summarize_threshold: number;
  web_browsing_enabled: boolean;
  smooth_animations: boolean;
  theme_mode: ThemeMode;
  max_swarm_concurrency: number;
  embedding_model: string | null;
  generation_defaults: GenerationParams;
  resource_defaults: ResourceParams;
}

export interface ModelProfile {
  id: string;
  name: string;
  description: string;
  is_builtin: boolean;
  is_default: boolean;
  generation_params: GenerationParams;
  resource_params: ResourceParams;
  system_prompt_suffix: string | null;
  created_at: string;
  updated_at: string;
}

export interface ModelConfig {
  model_name: string;
  profile_id: string | null;
  custom_system_prompt: string | null;
  generation_params: GenerationParams;
  resource_params: ResourceParams;
  updated_at: string;
}

export interface ConfigOverride {
  profile_id: string | null;
  custom_system_prompt: string | null;
  generation_params: GenerationParams;
  resource_params: ResourceParams;
}

export interface EffectiveConfig {
  model_name: string;
  active_profile_id: string | null;
  active_profile_name: string | null;
  generation: GenerationParams;
  resources: ResourceParams;
  behavioral_system_prompt: string;
  sources: Record<string, ConfigLayerSource>;
  validation_errors: string[];
  validation_warnings: string[];
}

export interface ExportedConfiguration {
  version: string;
  exported_at: string;
  global_settings: GlobalSettings;
  profiles: ModelProfile[];
  model_configs: ModelConfig[];
}

export interface ModelCapabilities {
  chat: boolean;
  coding: boolean;
  vision: boolean;
  native_tools: boolean;
  thinking: boolean;
  streaming: boolean;
  embedding: boolean;
  raw_capabilities: string[];
}

export interface ModelDetails {
  parent_model: string | null;
  format: string | null;
  family: string | null;
  families: string[] | null;
  parameter_size: string | null;
  quantization_level: string | null;
  context_length: number | null;
  embedding_length: number | null;
  runner: string | null;
}

export interface InstalledModel {
  name: string;
  model: string;
  modified_at: string | null;
  size: number;
  digest: string | null;
  details: ModelDetails;
  capabilities: ModelCapabilities;
  supported_parameters: string[];
  is_loaded: boolean;
  size_vram: number | null;
}

export interface ModelShowDetails {
  name: string;
  modelfile: string | null;
  parameters: string | null;
  template: string | null;
  details: ModelDetails;
  capabilities: ModelCapabilities;
  default_options: [string, string][];
  supported_parameters: string[];
  context_length: number | null;
}

export interface RunningModelInfo {
  name: string;
  model: string;
  size: number;
  size_vram: number;
  expires_at: string | null;
  context_length: number | null;
}

export interface OllamaConnectionStatus {
  connected: boolean;
  installed: boolean;
  url: string;
  version: string | null;
  model_count: number;
  loaded_models: RunningModelInfo[];
  error: string | null;
}

export interface LibraryModelEntry {
  name: string;
  description: string;
  pulls: string | null;
  tags: string[];
  capabilities: string[];
  updated: string | null;
}

export interface PullProgressEvent {
  model: string;
  status: string;
  digest: string | null;
  total: number | null;
  completed: number | null;
  speed_bytes_per_sec: number | null;
  percent: number | null;
  done: boolean;
  error: string | null;
}

export interface FileNode {
  name: string;
  path: string;
  is_dir: boolean;
  size: number | null;
  children: FileNode[] | null;
}

export interface ProjectRecord {
  id: string;
  name: string;
  root_path: string;
  project_type: string | null;
  default_profile_id: string | null;
  custom_system_prompt: string | null;
  last_opened_at: string;
}

export interface ProjectContextInfo {
  root_path: string;
  name: string;
  project_type: string;
  detected_ecosystems: string[];
  has_agents_md: boolean;
  agents_md_content: string | null;
  file_count: number;
  top_level_entries: string[];
}

export interface ConversationRecord {
  id: string;
  project_id: string | null;
  title: string;
  model: string | null;
  mode: AgentMode;
  permission_level: PermissionLevel;
  config_overrides: ConfigOverride;
  summary: string | null;
  created_at: string;
  updated_at: string;
}

export interface MessageRecord {
  id: string;
  conversation_id: string;
  role: "user" | "assistant" | "tool" | "system";
  content: string;
  thinking: string | null;
  tool_calls_json: string | null;
  tool_call_id: string | null;
  tool_name: string | null;
  attachments_json: string | null;
  metadata_json: string | null;
  created_at: string;
}

export interface ToolLogRecord {
  id: string;
  conversation_id: string;
  message_id: string | null;
  tool_name: string;
  arguments_json: string;
  result_json: string;
  success: boolean;
  duration_ms: number;
  approved_by: string;
  created_at: string;
}

export interface TaskPlanStep {
  id: string;
  title: string;
  status: "pending" | "in_progress" | "completed" | "failed" | "skipped";
  detail: string | null;
}

export interface TaskPlanRecord {
  id: string;
  conversation_id: string;
  title: string;
  steps: TaskPlanStep[];
  updated_at: string;
}

export interface StreamTokenEvent {
  conversation_id: string;
  message_id: string;
  delta: string;
  kind: "content" | "thinking";
}

export interface AgentStatusEvent {
  conversation_id: string;
  state: string;
  iteration: number;
  max_iterations: number;
  detail: string | null;
}

export interface ToolExecutionEvent {
  conversation_id: string;
  tool_call_id: string;
  tool_name: string;
  arguments: Record<string, unknown>;
  status: "pending_approval" | "running" | "succeeded" | "failed" | "denied";
  result: Record<string, unknown> | null;
  duration_ms: number | null;
  diff_preview: string | null;
}

export interface ApprovalRequestEvent {
  approval_id: string;
  conversation_id: string;
  tool_name: string;
  reason: string;
  risk_level: "medium" | "high";
  arguments: Record<string, unknown>;
  diff_preview: string | null;
}

export interface AgentFinishedEvent {
  conversation_id: string;
  status: "completed" | "cancelled" | "failed" | "max_iterations";
  error: string | null;
}

export interface ModeResolvedEvent {
  conversation_id: string;
  selected_mode: string;
  resolved_mode: AgentMode;
  reason: string;
}

export interface WebSearchResultItem {
  title: string;
  url: string;
  snippet: string;
}

export interface WebSearchResponse {
  query: string;
  source: string;
  count: number;
  results: WebSearchResultItem[];
}

export interface WebPageFetchResponse {
  url: string;
  status: number;
  content_type: string;
  title: string;
  total_chars: number;
  start_offset: number;
  truncated: boolean;
  content: string;
  links: { text: string; url: string }[];
}

export interface CommandOutputRecord {
  command: string;
  working_dir: string;
  exit_code: number;
  success: boolean;
  stdout: string;
  stderr: string;
  duration_ms: number;
}

// ---- Plugins ----

export type PluginKind = "tool" | "skill" | "hybrid";

export interface McpServerConfig {
  command: string;
  args: string[];
  env: Record<string, string>;
}

export interface PluginToolManifest {
  name: string;
  description: string;
  mutating: boolean;
  parameters: Record<string, unknown>;
  cli_command: string | null;
  cli_args: string[];
}

export interface LoadedSkillDoc {
  file_name: string;
  content: string;
}

export interface DiscoveredPlugin {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string | null;
  kind: PluginKind;
  scope: "global" | "workspace";
  install_path: string;
  enabled_global: boolean;
  enabled_project: boolean | null;
  effective_enabled: boolean;
  mcp_server: McpServerConfig | null;
  tools: PluginToolManifest[];
  skill_docs: LoadedSkillDoc[];
  error: string | null;
}

// ---- Agent Swarm ----

export interface SwarmWorkerSpec {
  name: string;
  role: "researcher" | "coder" | "reviewer" | "custom";
  model?: string | null;
  task_prompt: string;
}

export interface SwarmSessionRecord {
  id: string;
  conversation_id: string | null;
  project_id: string | null;
  goal: string;
  coordinator_model: string;
  status: "planning" | "running" | "paused" | "completed" | "cancelled" | "failed";
  max_concurrency: number;
  summary: string | null;
  created_at: string;
  updated_at: string;
}

export interface SwarmWorkerRecord {
  id: string;
  session_id: string;
  name: string;
  role: string;
  model: string;
  task_prompt: string;
  workspace_mode: "shared_readonly" | "isolated_worktree" | "isolated_staging";
  work_dir: string;
  branch_name: string | null;
  status:
    | "queued"
    | "running"
    | "paused"
    | "completed"
    | "failed"
    | "cancelled"
    | "merged"
    | "discarded";
  result_summary: string | null;
  diff_preview: string | null;
  merged: boolean;
  error: string | null;
  created_at: string;
  updated_at: string;
}

export interface SwarmMessageRecord {
  id: string;
  session_id: string;
  sender: string;
  recipient: string | null;
  content: string;
  kind: "brief" | "update" | "finding" | "review" | "user" | "system";
  created_at: string;
}

export interface SwarmDetailPayload {
  session: SwarmSessionRecord;
  workers: SwarmWorkerRecord[];
  messages: SwarmMessageRecord[];
}

// ---- Interactive PTY Terminal ----

export interface ShellOption {
  id: string;
  label: string;
  program: string;
  args: string[];
}

export interface PtySessionInfo {
  session_id: string;
  shell_label: string;
  cwd: string;
}

export interface PtyOutputEvent {
  session_id: string;
  data: string;
}

export interface PtyExitEvent {
  session_id: string;
}

// ---- Checkpoints / Rollback ----

export interface CheckpointRecord {
  id: string;
  conversation_id: string;
  message_id: string | null;
  label: string;
  file_count: number;
  created_at: string;
}

// ---- Local RAG / Semantic Search ----

export interface RagStatus {
  indexed_files: number;
  chunk_count: number;
  embedding_model: string | null;
}

export interface RagIndexReport {
  files_scanned: number;
  files_indexed: number;
  files_skipped: number;
  files_removed: number;
  chunks_stored: number;
  embedding_model: string | null;
  used_embeddings: boolean;
}

export interface RagSearchResult {
  rel_path: string;
  start_line: number;
  end_line: number;
  score: number;
  snippet: string;
}

// ---- Diagnostics & Test Runner ----

export interface DiagnosticItem {
  file: string;
  line: number;
  column: number;
  severity: "error" | "warning" | "info";
  code: string | null;
  message: string;
  source: string;
}

export interface DiagnosticsReport {
  project_type: string;
  command: string;
  items: DiagnosticItem[];
  error_count: number;
  warning_count: number;
  raw_output: string;
}

export interface TestCaseResult {
  name: string;
  suite: string | null;
  status: "passed" | "failed" | "ignored";
  duration_ms: number | null;
  output: string | null;
}

export interface TestRunReport {
  command: string;
  success: boolean;
  passed: number;
  failed: number;
  ignored: number;
  duration_ms: number;
  tests: TestCaseResult[];
  raw_output: string;
}

export interface WorkspaceSymbolItem {
  name: string;
  kind: string;
  file: string;
  line: number;
}

export const EMPTY_GEN_PARAMS: GenerationParams = {
  temperature: null,
  top_p: null,
  top_k: null,
  min_p: null,
  repeat_penalty: null,
  repeat_last_n: null,
  seed: null,
  num_predict: null,
  stop: null,
  mirostat: null,
  mirostat_tau: null,
  mirostat_eta: null,
  typical_p: null,
  presence_penalty: null,
  frequency_penalty: null,
};

export const EMPTY_RES_PARAMS: ResourceParams = {
  num_ctx: null,
  num_gpu: null,
  num_thread: null,
  num_batch: null,
  keep_alive: null,
};
