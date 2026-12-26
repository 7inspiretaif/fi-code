import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Bot,
  Check,
  Copy,
  Cpu,
  Download,
  Gauge,
  Layers,
  MessageSquareCode,
  Plus,
  RotateCcw,
  Save,
  Search,
  Settings,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Trash2,
  Upload,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import { api } from "../services/api";
import {
  EMPTY_GEN_PARAMS,
  EMPTY_RES_PARAMS,
  type ExportedConfiguration,
  type GenerationParams,
  type GlobalSettings,
  type ModelConfig,
  type ModelProfile,
  type PermissionLevel,
  type ResourceParams,
  type ThemeMode,
} from "../types";

type SettingsTab =
  | "general"
  | "models"
  | "generation"
  | "resources"
  | "prompts"
  | "profiles"
  | "agent"
  | "advanced";

const PARAM_TOOLTIPS: Record<string, string> = {
  temperature: "Controls randomness (0.0 = deterministic, 1.0+ = creative).",
  top_p: "Nucleus sampling cutoff probability (0.0 - 1.0).",
  top_k: "Limits token choices to the top K highest-probability tokens.",
  min_p: "Minimum probability threshold relative to the top token.",
  repeat_penalty: "Penalizes repeating recently generated tokens (1.0 = off).",
  repeat_last_n: "Number of recent tokens checked for repetition penalty (-1 = full ctx).",
  seed: "Fixed RNG seed for reproducible outputs (leave empty for random).",
  num_predict: "Maximum tokens to generate per response (-1 = unlimited).",
  stop: "Comma-separated stop sequences that halt generation.",
  mirostat: "Mirostat sampling mode: 0 = disabled, 1 = Mirostat 1, 2 = Mirostat 2.",
  mirostat_tau: "Target entropy balance for Mirostat.",
  mirostat_eta: "Learning rate for Mirostat entropy adjustment.",
  typical_p: "Locally typical sampling threshold (1.0 = disabled).",
  presence_penalty: "Penalizes tokens that have appeared at all.",
  frequency_penalty: "Penalizes tokens proportionally to how often they appear.",
};

export function SettingsPage() {
  const [tab, setTab] = useState<SettingsTab>("general");
  const globalSettings = useAppStore((s) => s.globalSettings);
  const profiles = useAppStore((s) => s.profiles);
  const installedModels = useAppStore((s) => s.installedModels);
  const selectedModel = useAppStore((s) => s.selectedModel);
  const activeProject = useAppStore((s) => s.activeProject);
  const effectiveConfig = useAppStore((s) => s.effectiveConfig);
  const connection = useAppStore((s) => s.connection);
  const setActivePage = useAppStore((s) => s.setActivePage);
  const refreshSettingsAndProfiles = useAppStore(
    (s) => s.refreshSettingsAndProfiles
  );
  const refreshConnectionAndModels = useAppStore(
    (s) => s.refreshConnectionAndModels
  );
  const ragStatus = useAppStore((s) => s.ragStatus);
  const ragIndexing = useAppStore((s) => s.ragIndexing);
  const indexWorkspaceRag = useAppStore((s) => s.indexWorkspaceRag);

  const [draftGlobal, setDraftGlobal] = useState<GlobalSettings | null>(null);
  const [dirty, setDirty] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Scope for editing generation/resources/prompts: "global" or specific model name
  const [targetScope, setTargetScope] = useState<string>("global");
  const [draftModelCfg, setDraftModelCfg] = useState<ModelConfig | null>(null);

  // Project prompt draft
  const [projectProfileId, setProjectProfileId] = useState<string>(
    activeProject?.default_profile_id ?? ""
  );
  const [projectPrompt, setProjectPrompt] = useState<string>(
    activeProject?.custom_system_prompt ?? ""
  );

  // Profile editor state
  const [editingProfile, setEditingProfile] = useState<ModelProfile | null>(null);
  const [navSearch, setNavSearch] = useState("");

  useEffect(() => {
    if (globalSettings) {
      setDraftGlobal(structuredClone(globalSettings));
      setDirty(false);
    }
  }, [globalSettings]);

  useEffect(() => {
    setProjectProfileId(activeProject?.default_profile_id ?? "");
    setProjectPrompt(activeProject?.custom_system_prompt ?? "");
  }, [activeProject]);

  useEffect(() => {
    if (targetScope !== "global") {
      void api.getModelConfig(targetScope).then((c) => {
        setDraftModelCfg(c);
        setDirty(false);
      });
    } else {
      setDraftModelCfg(null);
    }
  }, [targetScope]);

  const showToast = (msg: string) => {
    setErrorMsg(null);
    setStatusMsg(msg);
    setTimeout(() => setStatusMsg(null), 3000);
  };

  const saveAll = async () => {
    try {
      if (draftGlobal) {
        await api.saveGlobalSettings(draftGlobal);
      }
      if (targetScope !== "global" && draftModelCfg) {
        await api.saveModelConfig(draftModelCfg);
      }
      if (activeProject) {
        await api.updateProjectSettings(
          activeProject.id,
          projectProfileId || null,
          projectPrompt || null
        );
      }
      await refreshSettingsAndProfiles();
      await refreshConnectionAndModels();
      setDirty(false);
      showToast("Settings saved and applied.");
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  const resetDefaults = async () => {
    if (targetScope === "global" && draftGlobal) {
      setDraftGlobal({
        ...draftGlobal,
        generation_defaults: {
          temperature: 0.2,
          top_p: 0.9,
          top_k: 40,
          min_p: 0.05,
          repeat_penalty: 1.1,
          repeat_last_n: 64,
          seed: null,
          num_predict: 4096,
          stop: null,
          mirostat: 0,
          mirostat_tau: 5.0,
          mirostat_eta: 0.1,
          typical_p: 1.0,
          presence_penalty: null,
          frequency_penalty: null,
        },
        resource_defaults: {
          num_ctx: 16384,
          num_gpu: null,
          num_thread: null,
          num_batch: null,
          keep_alive: "10m",
        },
      });
      setDirty(true);
    } else if (draftModelCfg) {
      setDraftModelCfg({
        ...draftModelCfg,
        generation_params: { ...EMPTY_GEN_PARAMS },
        resource_params: { ...EMPTY_RES_PARAMS },
        custom_system_prompt: null,
      });
      setDirty(true);
    }
  };

  const handleExport = async () => {
    const bundle = await api.exportConfiguration();
    const blob = new Blob([JSON.stringify(bundle, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `fi-code-config-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    URL.revokeObjectURL(url);
    showToast("Configuration exported.");
  };

  const handleImport = async (file: File) => {
    try {
      const text = await file.text();
      const bundle = JSON.parse(text) as ExportedConfiguration;
      await api.importConfiguration(bundle);
      await refreshSettingsAndProfiles();
      await refreshConnectionAndModels();
      showToast("Configuration imported and applied.");
    } catch (e) {
      setErrorMsg(`Import failed: ${String(e)}`);
    }
  };

  const activeGen: GenerationParams | null =
    targetScope === "global"
      ? draftGlobal?.generation_defaults ?? null
      : draftModelCfg?.generation_params ?? null;

  const activeRes: ResourceParams | null =
    targetScope === "global"
      ? draftGlobal?.resource_defaults ?? null
      : draftModelCfg?.resource_params ?? null;

  const updateGenField = <K extends keyof GenerationParams>(
    key: K,
    val: GenerationParams[K]
  ) => {
    if (targetScope === "global" && draftGlobal) {
      setDraftGlobal({
        ...draftGlobal,
        generation_defaults: { ...draftGlobal.generation_defaults, [key]: val },
      });
      setDirty(true);
    } else if (draftModelCfg) {
      setDraftModelCfg({
        ...draftModelCfg,
        generation_params: { ...draftModelCfg.generation_params, [key]: val },
      });
      setDirty(true);
    }
  };

  const updateResField = <K extends keyof ResourceParams>(
    key: K,
    val: ResourceParams[K]
  ) => {
    if (targetScope === "global" && draftGlobal) {
      setDraftGlobal({
        ...draftGlobal,
        resource_defaults: { ...draftGlobal.resource_defaults, [key]: val },
      });
      setDirty(true);
    } else if (draftModelCfg) {
      setDraftModelCfg({
        ...draftModelCfg,
        resource_params: { ...draftModelCfg.resource_params, [key]: val },
      });
      setDirty(true);
    }
  };

  if (!draftGlobal) return null;

  const navGroups: {
    label: string;
    items: {
      id: SettingsTab;
      title: string;
      desc: string;
      icon: typeof Settings;
      keywords: string;
    }[];
  }[] = [
    {
      label: "App & Experience",
      items: [
        {
          id: "general",
          title: "General",
          desc: "Ollama connection, default model, embeddings, and UI feel.",
          icon: Settings,
          keywords: "ollama url default model embedding rag animation permission profile",
        },
        {
          id: "agent",
          title: "Agent Behavior",
          desc: "Autonomy limits, swarm concurrency, retries, and web browsing.",
          icon: Bot,
          keywords: "iterations swarm concurrency retry compaction web browsing",
        },
      ],
    },
    {
      label: "Models & Tuning",
      items: [
        {
          id: "models",
          title: "Models",
          desc: "Inspect installed local Ollama models and manage shortcuts.",
          icon: Cpu,
          keywords: "installed local ollama library",
        },
        {
          id: "generation",
          title: "Generation",
          desc: "Tune temperature, top-p, repetition penalty, and output length.",
          icon: SlidersHorizontal,
          keywords: "temperature top_p top_k min_p repeat seed mirostat",
        },
        {
          id: "resources",
          title: "Performance",
          desc: "Context window, GPU layers, threads, batch size, and keep-alive.",
          icon: Gauge,
          keywords: "num_ctx gpu thread batch keep_alive vram ram",
        },
        {
          id: "prompts",
          title: "System Prompts",
          desc: "Customize how FI Agent behaves globally, per model, or per project.",
          icon: MessageSquareCode,
          keywords: "system prompt instructions behavior",
        },
        {
          id: "profiles",
          title: "Profiles",
          desc: "Reusable presets like Coding Balanced or Deep Reasoning.",
          icon: Sparkles,
          keywords: "profile preset builtin custom",
        },
      ],
    },
    {
      label: "System",
      items: [
        {
          id: "advanced",
          title: "Advanced & Backup",
          desc: "Export/import JSON configuration and inspect override precedence.",
          icon: Layers,
          keywords: "export import backup json precedence override",
        },
      ],
    },
  ];

  const allItems = navGroups.flatMap((g) => g.items);
  const activeMeta = allItems.find((i) => i.id === tab) ?? allItems[0];
  const q = navSearch.trim().toLowerCase();

  return (
    <div className="settings-shell">
      {/* Left Navigation Sidebar */}
      <aside className="settings-nav">
        <div style={{ padding: "2px 6px" }}>
          <div style={{ fontSize: 15, fontWeight: 600, letterSpacing: "-0.015em" }}>
            Settings
          </div>
          <div style={{ fontSize: 11.5, color: "var(--text-muted)", marginTop: 2 }}>
            FI Code preferences
          </div>
        </div>

        <div style={{ position: "relative" }}>
          <Search
            size={13}
            color="var(--text-muted)"
            style={{
              position: "absolute",
              left: 10,
              top: "50%",
              transform: "translateY(-50%)",
              pointerEvents: "none",
            }}
          />
          <input
            className="input"
            style={{ width: "100%", paddingLeft: 30, fontSize: 12, borderRadius: 9 }}
            placeholder="Find a setting..."
            value={navSearch}
            onChange={(e) => setNavSearch(e.target.value)}
          />
        </div>

        {navGroups.map((group) => {
          const visible = group.items.filter(
            (item) =>
              !q ||
              item.title.toLowerCase().includes(q) ||
              item.desc.toLowerCase().includes(q) ||
              item.keywords.includes(q)
          );
          if (visible.length === 0) return null;
          return (
            <div key={group.label} className="settings-nav-group">
              <div className="settings-nav-label">{group.label}</div>
              {visible.map((item) => {
                const Icon = item.icon;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={`settings-nav-item ${tab === item.id ? "active" : ""}`}
                    onClick={() => setTab(item.id)}
                  >
                    <Icon size={15} />
                    <span>{item.title}</span>
                  </button>
                );
              })}
            </div>
          );
        })}
      </aside>

      {/* Main Content Area */}
      <div className="settings-main">
        <header className="settings-header">
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
              <h2 style={{ margin: 0, fontSize: 17, fontWeight: 600, letterSpacing: "-0.015em" }}>
                {activeMeta.title}
              </h2>
              {dirty && <span className="badge badge-warning">Unsaved</span>}
              {statusMsg && (
                <span className="badge badge-success">
                  <Check size={11} /> {statusMsg}
                </span>
              )}
            </div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)", marginTop: 2 }}>
              {activeMeta.desc}
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
            <button className="btn btn-sm" onClick={() => void resetDefaults()}>
              <RotateCcw size={13} /> Reset
            </button>
            <button
              className={`btn btn-sm ${dirty ? "btn-primary" : ""}`}
              onClick={() => void saveAll()}
            >
              <Save size={13} /> Save Changes
            </button>
          </div>
        </header>

        <div className="settings-scroll">
          <div className="settings-inner">
          {errorMsg && (
            <div
              className="card"
              style={{
                background: "var(--danger-muted)",
                borderColor: "rgba(239,68,68,0.4)",
                color: "#fca5a5",
              }}
            >
              {errorMsg}
            </div>
          )}

          {effectiveConfig && effectiveConfig.validation_errors.length > 0 && (
            <div
              className="card"
              style={{
                background: "var(--danger-muted)",
                borderColor: "rgba(239,68,68,0.4)",
                color: "#fca5a5",
                display: "flex",
                gap: 8,
                alignItems: "center",
              }}
            >
              <AlertTriangle size={16} />
              <div>
                <strong>Validation Error: </strong>
                {effectiveConfig.validation_errors.join("; ")}
              </div>
            </div>
          )}

          {tab === "general" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
              {/* Group 1: Appearance */}
              <section className="settings-group">
                <div className="settings-group-title">Appearance</div>
                <div className="settings-list">
                  <div className="settings-row">
                    <div className="settings-row-info">
                      <div className="settings-row-label">Theme</div>
                      <div className="settings-row-desc">
                        Follow your OS preference with System, or lock Light or Dark
                      </div>
                    </div>
                    <div className="settings-row-control">
                      <div className="ag-segmented">
                        {(
                          [
                            ["system", "System"],
                            ["light", "Light"],
                            ["dark", "Dark"],
                          ] as [ThemeMode, string][]
                        ).map(([id, label]) => {
                          const active = (draftGlobal.theme_mode ?? "dark") === id;
                          return (
                            <button
                              key={id}
                              type="button"
                              className={`ag-seg-btn ${active ? "active" : ""}`}
                              onClick={() => {
                                setDraftGlobal({ ...draftGlobal, theme_mode: id });
                                if (id === "system") {
                                  const prefersDark = window.matchMedia(
                                    "(prefers-color-scheme: dark)"
                                  ).matches;
                                  document.documentElement.dataset.theme = prefersDark
                                    ? "dark"
                                    : "light";
                                } else {
                                  document.documentElement.dataset.theme = id;
                                }
                                setDirty(true);
                              }}
                            >
                              {label}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="settings-row-info">
                      <div className="settings-row-label">Smooth animations</div>
                      <div className="settings-row-desc">
                        Subtle UI transitions and fades (turn off to save GPU and CPU)
                      </div>
                    </div>
                    <div className="settings-row-control">
                      <label className="fi-switch" title="Toggle smooth animations">
                        <input
                          type="checkbox"
                          checked={draftGlobal.smooth_animations ?? true}
                          onChange={(e) => {
                            const next = e.target.checked;
                            setDraftGlobal({
                              ...draftGlobal,
                              smooth_animations: next,
                            });
                            document.documentElement.dataset.animations = next
                              ? "on"
                              : "off";
                            setDirty(true);
                          }}
                        />
                        <span className="fi-switch-track" />
                        <span className="fi-switch-thumb" />
                      </label>
                    </div>
                  </div>
                </div>
              </section>

              {/* Group 2: Connection & Models */}
              <section className="settings-group">
                <div className="settings-group-title">Connection and models</div>
                <div className="settings-list">
                  <div className="settings-row">
                    <div className="settings-row-info">
                      <div className="settings-row-label">Ollama server URL</div>
                      <div className="settings-row-desc" style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        <span
                          className={`status-dot ${connection?.connected ? "online" : "offline"}`}
                        />
                        <span>
                          {connection?.connected ? "Connected" : "Offline"} · default http://localhost:11434
                        </span>
                      </div>
                    </div>
                    <div className="settings-row-control">
                      <input
                        className="input"
                        style={{ width: 260 }}
                        value={draftGlobal.ollama_url}
                        onChange={(e) => {
                          setDraftGlobal({ ...draftGlobal, ollama_url: e.target.value });
                          setDirty(true);
                        }}
                      />
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="settings-row-info">
                      <div className="settings-row-label">Default model</div>
                      <div className="settings-row-desc">
                        Used automatically for new conversations
                      </div>
                    </div>
                    <div className="settings-row-control">
                      <select
                        className="select"
                        style={{ width: 260 }}
                        value={draftGlobal.default_model ?? ""}
                        onChange={(e) => {
                          setDraftGlobal({
                            ...draftGlobal,
                            default_model: e.target.value || null,
                          });
                          setDirty(true);
                        }}
                      >
                        <option value="">Auto-select first available</option>
                        {installedModels.map((m) => (
                          <option key={m.name} value={m.name}>
                            {m.name}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>

                  <div className="settings-row" style={{ flexWrap: "wrap" }}>
                    <div className="settings-row-info" style={{ minWidth: 200 }}>
                      <div className="settings-row-label">Embedding model (local RAG)</div>
                      <div className="settings-row-desc">
                        {ragStatus
                          ? `${ragStatus.indexed_files} files, ${ragStatus.chunk_count} chunks${ragStatus.embedding_model ? ` · ${ragStatus.embedding_model}` : " · keyword fallback"}`
                          : "Auto-detect an embedding model or use keyword search"}
                      </div>
                    </div>
                    <div className="settings-row-control">
                      <select
                        className="select"
                        style={{ width: 240 }}
                        value={draftGlobal.embedding_model ?? ""}
                        onChange={(e) => {
                          setDraftGlobal({
                            ...draftGlobal,
                            embedding_model: e.target.value || null,
                          });
                          setDirty(true);
                        }}
                      >
                        <option value="">Auto-detect (keyword fallback)</option>
                        {installedModels.map((m) => (
                          <option key={m.name} value={m.name}>
                            {m.name}
                            {m.capabilities.embedding ? " (embedding)" : ""}
                          </option>
                        ))}
                      </select>
                      <button
                        className="btn btn-sm"
                        style={{ whiteSpace: "nowrap" }}
                        disabled={!activeProject || ragIndexing}
                        onClick={() =>
                          void indexWorkspaceRag().then((rep) => {
                            if (rep) {
                              showToast(
                                `Indexed ${rep.files_indexed} files (${rep.chunks_stored} chunks${rep.used_embeddings ? " with embeddings" : ", keyword mode"})`
                              );
                            }
                          })
                        }
                      >
                        {ragIndexing ? "Indexing..." : "Index workspace"}
                      </button>
                    </div>
                  </div>
                </div>
              </section>

              {/* Group 3: Agent Defaults */}
              <section className="settings-group">
                <div className="settings-group-title">Agent defaults</div>
                <div className="settings-list">
                  <div className="settings-row">
                    <div className="settings-row-info">
                      <div className="settings-row-label">Default profile</div>
                      <div className="settings-row-desc">
                        Starting generation and context preset for new tasks
                      </div>
                    </div>
                    <div className="settings-row-control">
                      <select
                        className="select"
                        style={{ width: 260 }}
                        value={draftGlobal.default_profile_id ?? ""}
                        onChange={(e) => {
                          setDraftGlobal({
                            ...draftGlobal,
                            default_profile_id: e.target.value || null,
                          });
                          setDirty(true);
                        }}
                      >
                        {profiles.map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.name}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>

                  <div className="settings-row">
                    <div className="settings-row-info">
                      <div className="settings-row-label">Default permission level</div>
                      <div className="settings-row-desc">
                        Controls when FI Agent asks for approval before editing or running commands
                      </div>
                    </div>
                    <div className="settings-row-control">
                      <select
                        className="select"
                        style={{ width: 260 }}
                        value={draftGlobal.default_permission_level}
                        onChange={(e) => {
                          setDraftGlobal({
                            ...draftGlobal,
                            default_permission_level: e.target.value as PermissionLevel,
                          });
                          setDirty(true);
                        }}
                      >
                        <option value="ask_before_actions">Ask Before Actions</option>
                        <option value="standard_autonomy">Standard Autonomy</option>
                        <option value="full_workspace_autonomy">
                          Full Workspace Autonomy
                        </option>
                      </select>
                    </div>
                  </div>
                </div>
              </section>
            </div>
          )}

          {tab === "models" && (
            <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <div>
                  <strong style={{ fontSize: 14 }}>Local Models & Active Memory</strong>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                    {installedModels.length} installed models ·{" "}
                    {connection?.loaded_models.length ?? 0} currently loaded in Ollama
                  </div>
                </div>
                <button
                  className="btn btn-primary btn-sm"
                  onClick={() => setActivePage("models")}
                >
                  Open Full Model Manager
                </button>
              </div>

              {connection?.loaded_models.map((rm) => (
                <div
                  key={rm.name}
                  style={{
                    padding: 10,
                    borderRadius: 6,
                    background: "var(--bg-root)",
                    border: "1px solid var(--border-subtle)",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <div>
                    <strong>{rm.name}</strong>
                    <div style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                      VRAM: {(rm.size_vram / (1024 * 1024 * 1024)).toFixed(2)} GB · Total:{" "}
                      {(rm.size / (1024 * 1024 * 1024)).toFixed(2)} GB
                    </div>
                  </div>
                  <button
                    className="btn btn-sm"
                    onClick={() =>
                      void api
                        .unloadModel(rm.name)
                        .then(refreshConnectionAndModels)
                    }
                  >
                    Unload
                  </button>
                </div>
              ))}
            </div>
          )}

          {(tab === "generation" || tab === "resources") && (
            <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <div>
                  <strong style={{ fontSize: 13.5 }}>Configuration Layer Scope</strong>
                  <div style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
                    Edit global defaults or per-model overrides (leave blank on a model to inherit).
                  </div>
                </div>
                <select
                  className="select"
                  value={targetScope}
                  onChange={(e) => setTargetScope(e.target.value)}
                >
                  <option value="global">Global Defaults</option>
                  {installedModels.map((m) => (
                    <option key={m.name} value={m.name}>
                      Model: {m.name}
                    </option>
                  ))}
                </select>
              </div>

              {tab === "generation" && activeGen && (
                <div className="grid-3">
                  {(
                    [
                      ["temperature", "Temperature", 0, 2, 0.05],
                      ["top_p", "Top P", 0.01, 1, 0.05],
                      ["top_k", "Top K", 0, 200, 1],
                      ["min_p", "Min P", 0, 1, 0.01],
                      ["repeat_penalty", "Repeat Penalty", 0, 3, 0.05],
                      ["repeat_last_n", "Repeat Last N", -1, 512, 8],
                      ["num_predict", "Num Predict (Max Tokens)", -1, 32768, 256],
                      ["seed", "Seed", 0, 999999999, 1],
                      ["mirostat", "Mirostat Mode (0/1/2)", 0, 2, 1],
                      ["mirostat_tau", "Mirostat Tau", 0, 20, 0.5],
                      ["mirostat_eta", "Mirostat Eta", 0, 1, 0.05],
                      ["typical_p", "Typical P", 0, 1, 0.05],
                      ["presence_penalty", "Presence Penalty", -2, 2, 0.1],
                      ["frequency_penalty", "Frequency Penalty", -2, 2, 0.1],
                    ] as [keyof GenerationParams, string, number, number, number][]
                  ).map(([key, label, min, max, step]) => (
                    <div key={key} className="field-row" title={PARAM_TOOLTIPS[key]}>
                      <label className="field-label">
                        <span>{label}</span>
                        <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
                          {activeGen[key] ?? "inherit"}
                        </span>
                      </label>
                      <input
                        type="number"
                        className="input"
                        min={min}
                        max={max}
                        step={step}
                        placeholder={targetScope === "global" ? "Unset" : "Inherit"}
                        value={(activeGen[key] as number | null) ?? ""}
                        onChange={(e) => {
                          const raw = e.target.value;
                          const isInt =
                            key === "top_k" ||
                            key === "repeat_last_n" ||
                            key === "num_predict" ||
                            key === "seed" ||
                            key === "mirostat";
                          updateGenField(
                            key,
                            raw === ""
                              ? null
                              : ((isInt
                                  ? parseInt(raw, 10)
                                  : parseFloat(raw)) as never)
                          );
                        }}
                      />
                    </div>
                  ))}

                  <div className="field-row" title={PARAM_TOOLTIPS.stop}>
                    <label className="field-label">Stop Sequences (comma-separated)</label>
                    <input
                      className="input"
                      placeholder="e.g. <|endoftext|>, ###"
                      value={activeGen.stop?.join(", ") ?? ""}
                      onChange={(e) => {
                        const arr = e.target.value
                          .split(",")
                          .map((s) => s.trim())
                          .filter(Boolean);
                        updateGenField("stop", arr.length ? arr : null);
                      }}
                    />
                  </div>
                </div>
              )}

              {tab === "resources" && activeRes && (
                <>
                  <div className="grid-3">
                    <div className="field-row">
                      <label className="field-label">Context Length (num_ctx)</label>
                      <input
                        type="number"
                        className="input"
                        min={512}
                        step={1024}
                        placeholder="Inherit"
                        value={activeRes.num_ctx ?? ""}
                        onChange={(e) =>
                          updateResField(
                            "num_ctx",
                            e.target.value === "" ? null : parseInt(e.target.value, 10)
                          )
                        }
                      />
                    </div>
                    <div className="field-row">
                      <label className="field-label">GPU Layers (num_gpu)</label>
                      <input
                        type="number"
                        className="input"
                        min={-1}
                        placeholder="Auto"
                        value={activeRes.num_gpu ?? ""}
                        onChange={(e) =>
                          updateResField(
                            "num_gpu",
                            e.target.value === "" ? null : parseInt(e.target.value, 10)
                          )
                        }
                      />
                    </div>
                    <div className="field-row">
                      <label className="field-label">CPU Threads (num_thread)</label>
                      <input
                        type="number"
                        className="input"
                        min={1}
                        placeholder="Auto"
                        value={activeRes.num_thread ?? ""}
                        onChange={(e) =>
                          updateResField(
                            "num_thread",
                            e.target.value === "" ? null : parseInt(e.target.value, 10)
                          )
                        }
                      />
                    </div>
                    <div className="field-row">
                      <label className="field-label">Batch Size (num_batch)</label>
                      <input
                        type="number"
                        className="input"
                        min={1}
                        step={64}
                        placeholder="Auto"
                        value={activeRes.num_batch ?? ""}
                        onChange={(e) =>
                          updateResField(
                            "num_batch",
                            e.target.value === "" ? null : parseInt(e.target.value, 10)
                          )
                        }
                      />
                    </div>
                    <div className="field-row">
                      <label className="field-label">Keep Alive Duration</label>
                      <input
                        className="input"
                        placeholder="e.g. 10m, 30m, 0, -1"
                        value={activeRes.keep_alive ?? ""}
                        onChange={(e) =>
                          updateResField("keep_alive", e.target.value || null)
                        }
                      />
                    </div>
                  </div>
                  <div
                    style={{
                      fontSize: 12,
                      color: "var(--text-secondary)",
                      background: "var(--bg-root)",
                      padding: 10,
                      borderRadius: 6,
                      border: "1px solid var(--border-subtle)",
                    }}
                  >
                    Note: Ollama controls parallel request concurrency server-side via the{" "}
                    <code>OLLAMA_NUM_PARALLEL</code> environment variable rather than per-request API options.
                  </div>
                </>
              )}
            </div>
          )}

          {tab === "prompts" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div
                className="card"
                style={{
                  borderColor: "rgba(59,130,246,0.35)",
                  background: "var(--accent-muted)",
                  display: "flex",
                  gap: 10,
                  alignItems: "flex-start",
                }}
              >
                <ShieldCheck size={18} color="var(--accent)" style={{ flexShrink: 0 }} />
                <div style={{ fontSize: 12.5 }}>
                  <strong>Protected Core Agent Layer:</strong> FI Code keeps its core tool schemas, workspace sandboxing, mode restrictions, and safety rules in an immutable layer. Customizing prompts below adjusts behavioral style without ever disabling safety or tool definitions.
                </div>
              </div>

              <div className="card field-row">
                <div className="field-label">
                  <span>Global Default Behavioral Prompt</span>
                  <span>{draftGlobal.default_system_prompt.length} chars</span>
                </div>
                <textarea
                  className="textarea"
                  rows={5}
                  value={draftGlobal.default_system_prompt}
                  onChange={(e) => {
                    setDraftGlobal({
                      ...draftGlobal,
                      default_system_prompt: e.target.value,
                    });
                    setDirty(true);
                  }}
                />
              </div>

              {activeProject && (
                <div className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <div className="field-row">
                    <label className="field-label">
                      Project Default Profile ({activeProject.name})
                    </label>
                    <select
                      className="select"
                      value={projectProfileId}
                      onChange={(e) => {
                        setProjectProfileId(e.target.value);
                        setDirty(true);
                      }}
                    >
                      <option value="">Inherit Model / Global Profile</option>
                      {profiles.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="field-row">
                    <div className="field-label">
                      <span>Project Custom Prompt Override ({activeProject.name})</span>
                      <span>{projectPrompt.length} chars</span>
                    </div>
                    <textarea
                      className="textarea"
                      rows={4}
                      placeholder="Optional project-specific behavioral instructions (in addition to AGENTS.md)."
                      value={projectPrompt}
                      onChange={(e) => {
                        setProjectPrompt(e.target.value);
                        setDirty(true);
                      }}
                    />
                  </div>
                </div>
              )}
            </div>
          )}

          {tab === "profiles" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <span style={{ color: "var(--text-secondary)", fontSize: 12.5 }}>
                  Create, customize, duplicate, or assign parameter profiles to models and projects.
                </span>
                <button
                  className="btn btn-primary btn-sm"
                  onClick={() =>
                    setEditingProfile({
                      id: "",
                      name: "New Custom Profile",
                      description: "Custom coding configuration",
                      is_builtin: false,
                      is_default: false,
                      generation_params: { ...EMPTY_GEN_PARAMS, temperature: 0.2, top_p: 0.9 },
                      resource_params: { ...EMPTY_RES_PARAMS, num_ctx: 16384 },
                      system_prompt_suffix: null,
                      created_at: "",
                      updated_at: "",
                    })
                  }
                >
                  <Plus size={13} /> New Profile
                </button>
              </div>

              {editingProfile && (
                <div className="card" style={{ borderColor: "var(--accent)", display: "flex", flexDirection: "column", gap: 10 }}>
                  <strong>{editingProfile.id ? `Edit Profile: ${editingProfile.name}` : "Create Profile"}</strong>
                  <div className="grid-2">
                    <div className="field-row">
                      <label className="field-label">Name</label>
                      <input
                        className="input"
                        value={editingProfile.name}
                        onChange={(e) =>
                          setEditingProfile({ ...editingProfile, name: e.target.value })
                        }
                      />
                    </div>
                    <div className="field-row">
                      <label className="field-label">Description</label>
                      <input
                        className="input"
                        value={editingProfile.description}
                        onChange={(e) =>
                          setEditingProfile({ ...editingProfile, description: e.target.value })
                        }
                      />
                    </div>
                    <div className="field-row">
                      <label className="field-label">Temperature</label>
                      <input
                        type="number"
                        step={0.05}
                        className="input"
                        value={editingProfile.generation_params.temperature ?? ""}
                        onChange={(e) =>
                          setEditingProfile({
                            ...editingProfile,
                            generation_params: {
                              ...editingProfile.generation_params,
                              temperature:
                                e.target.value === "" ? null : parseFloat(e.target.value),
                            },
                          })
                        }
                      />
                    </div>
                    <div className="field-row">
                      <label className="field-label">Context Length (num_ctx)</label>
                      <input
                        type="number"
                        step={1024}
                        className="input"
                        value={editingProfile.resource_params.num_ctx ?? ""}
                        onChange={(e) =>
                          setEditingProfile({
                            ...editingProfile,
                            resource_params: {
                              ...editingProfile.resource_params,
                              num_ctx:
                                e.target.value === "" ? null : parseInt(e.target.value, 10),
                            },
                          })
                        }
                      />
                    </div>
                  </div>
                  <div className="field-row">
                    <label className="field-label">System Prompt Suffix</label>
                    <input
                      className="input"
                      value={editingProfile.system_prompt_suffix ?? ""}
                      onChange={(e) =>
                        setEditingProfile({
                          ...editingProfile,
                          system_prompt_suffix: e.target.value || null,
                        })
                      }
                    />
                  </div>
                  <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
                    <button className="btn btn-sm" onClick={() => setEditingProfile(null)}>
                      Cancel
                    </button>
                    <button
                      className="btn btn-primary btn-sm"
                      onClick={() => {
                        void api.saveModelProfile(editingProfile).then(async () => {
                          setEditingProfile(null);
                          await refreshSettingsAndProfiles();
                          showToast("Profile saved.");
                        });
                      }}
                    >
                      Save Profile
                    </button>
                  </div>
                </div>
              )}

              <div className="grid-2">
                {profiles.map((p) => (
                  <div key={p.id} className="card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      <strong>{p.name}</strong>
                      <div style={{ display: "flex", gap: 4 }}>
                        {p.is_default && <span className="badge badge-success">Default</span>}
                        {p.is_builtin && <span className="badge">Built-in</span>}
                      </div>
                    </div>
                    <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                      {p.description}
                    </div>
                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      <span className="badge">
                        T: {p.generation_params.temperature ?? "-"}
                      </span>
                      <span className="badge">
                        TopP: {p.generation_params.top_p ?? "-"}
                      </span>
                      <span className="badge">
                        Ctx: {p.resource_params.num_ctx ?? "-"}
                      </span>
                    </div>
                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 4 }}>
                      {!p.is_default && (
                        <button
                          className="btn btn-sm"
                          onClick={() =>
                            void api
                              .setDefaultProfile(p.id)
                              .then(refreshSettingsAndProfiles)
                          }
                        >
                          Set Default
                        </button>
                      )}
                      {selectedModel && (
                        <button
                          className="btn btn-sm"
                          onClick={async () => {
                            const cfg = await api.getModelConfig(selectedModel);
                            await api.saveModelConfig({ ...cfg, profile_id: p.id });
                            await refreshSettingsAndProfiles();
                            showToast(`Applied ${p.name} to ${selectedModel}.`);
                          }}
                        >
                          Apply to {selectedModel}
                        </button>
                      )}
                      <button
                        className="btn btn-sm"
                        onClick={() => setEditingProfile({ ...p })}
                      >
                        Edit
                      </button>
                      <button
                        className="btn btn-sm"
                        onClick={() =>
                          setEditingProfile({
                            ...p,
                            id: "",
                            name: `${p.name} (Copy)`,
                            is_builtin: false,
                            is_default: false,
                          })
                        }
                        title="Duplicate profile"
                      >
                        <Copy size={12} />
                      </button>
                      {!p.is_builtin && (
                        <button
                          className="btn btn-danger btn-sm"
                          onClick={() =>
                            void api
                              .deleteModelProfile(p.id)
                              .then(refreshSettingsAndProfiles)
                          }
                        >
                          <Trash2 size={12} />
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {tab === "agent" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div className="card grid-2">
                <div className="field-row">
                  <label className="field-label">Max Agent Iterations</label>
                  <input
                    type="number"
                    className="input"
                    min={1}
                    max={50}
                    value={draftGlobal.max_agent_iterations}
                    onChange={(e) => {
                      setDraftGlobal({
                        ...draftGlobal,
                        max_agent_iterations: parseInt(e.target.value || "25", 10),
                      });
                      setDirty(true);
                    }}
                  />
                </div>
                <div className="field-row">
                  <label className="field-label">Max Swarm Concurrency (1–6)</label>
                  <input
                    type="number"
                    className="input"
                    min={1}
                    max={6}
                    value={draftGlobal.max_swarm_concurrency ?? 2}
                    onChange={(e) => {
                      setDraftGlobal({
                        ...draftGlobal,
                        max_swarm_concurrency: Math.min(
                          6,
                          Math.max(1, parseInt(e.target.value || "2", 10))
                        ),
                      });
                      setDirty(true);
                    }}
                  />
                </div>
                <div className="field-row">
                  <label className="field-label">Tool Retry Limit</label>
                  <input
                    type="number"
                    className="input"
                    min={0}
                    max={3}
                    value={draftGlobal.tool_retry_limit}
                    onChange={(e) => {
                      setDraftGlobal({
                        ...draftGlobal,
                        tool_retry_limit: parseInt(e.target.value || "2", 10),
                      });
                      setDirty(true);
                    }}
                  />
                </div>
                <div className="field-row">
                  <label className="field-label">Context Compaction Threshold</label>
                  <input
                    type="number"
                    className="input"
                    step={0.05}
                    min={0.4}
                    max={0.95}
                    value={draftGlobal.context_auto_summarize_threshold}
                    onChange={(e) => {
                      setDraftGlobal({
                        ...draftGlobal,
                        context_auto_summarize_threshold: parseFloat(
                          e.target.value || "0.78"
                        ),
                      });
                      setDirty(true);
                    }}
                  />
                </div>
              </div>

              <div
                className="card"
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  gap: 12,
                }}
              >
                <div>
                  <strong style={{ fontSize: 13.5 }}>AI Web Browsing</strong>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                    Allow the agent to search the web (`web_search`) and read web pages (`fetch_webpage`) for documentation and error lookup.
                  </div>
                </div>
                <label className="fi-switch" title="Toggle AI Web Browsing">
                  <input
                    type="checkbox"
                    checked={draftGlobal.web_browsing_enabled}
                    onChange={(e) => {
                      setDraftGlobal({
                        ...draftGlobal,
                        web_browsing_enabled: e.target.checked,
                      });
                      setDirty(true);
                    }}
                  />
                  <span className="fi-switch-track" />
                  <span className="fi-switch-thumb" />
                </label>
              </div>
            </div>
          )}

          {tab === "advanced" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div className="card" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 10 }}>
                <div>
                  <strong style={{ fontSize: 13.5 }}>Configuration Export / Import</strong>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                    Backup or share global defaults, custom profiles, and per-model settings.
                  </div>
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button className="btn btn-sm" onClick={() => void handleExport()}>
                    <Download size={13} /> Export JSON
                  </button>
                  <label className="btn btn-sm" style={{ cursor: "pointer" }}>
                    <Upload size={13} /> Import JSON
                    <input
                      type="file"
                      accept="application/json"
                      style={{ display: "none" }}
                      onChange={(e) => {
                        const f = e.target.files?.[0];
                        if (f) void handleImport(f);
                      }}
                    />
                  </label>
                </div>
              </div>

              {effectiveConfig && (
                <div className="card" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <strong style={{ fontSize: 13.5 }}>
                      Effective Configuration Precedence ({effectiveConfig.model_name})
                    </strong>
                    <span className="badge badge-accent">
                      Profile: {effectiveConfig.active_profile_name || "None"}
                    </span>
                  </div>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                    Precedence order: Global Defaults &lt; Profile &lt; Model-Specific &lt; Project Override &lt; Conversation Override
                  </div>
                  <div className="grid-3">
                    {Object.entries(effectiveConfig.sources).map(([param, layer]) => (
                      <div
                        key={param}
                        style={{
                          padding: "6px 10px",
                          borderRadius: 6,
                          background: "var(--bg-root)",
                          border: "1px solid var(--border-subtle)",
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          fontSize: 12,
                        }}
                      >
                        <code>{param}</code>
                        <span className="badge">{layer}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
          </div>
        </div>
      </div>
    </div>
  );
}
