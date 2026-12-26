import { useEffect, useState } from "react";
import {
  Brain,
  Code2,
  Cpu,
  Download,
  Eye,
  Info,
  MessageSquare,
  PowerOff,
  RefreshCw,
  Search,
  Sliders,
  Trash2,
  Wrench,
  X,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import { api } from "../services/api";
import {
  EMPTY_GEN_PARAMS,
  EMPTY_RES_PARAMS,
  type LibraryModelEntry,
  type ModelConfig,
  type ModelShowDetails,
} from "../types";

type ManagerTab = "installed" | "browse" | "queue" | "details" | "settings";

function formatBytes(bytes: number | null | undefined): string {
  if (!bytes) return "0 B";
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) return `${gb.toFixed(2)} GB`;
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(1)} MB`;
}

export function ModelManagerPage() {
  const [tab, setTab] = useState<ManagerTab>("installed");
  const installedModels = useAppStore((s) => s.installedModels);
  const selectedModel = useAppStore((s) => s.selectedModel);
  const setSelectedModel = useAppStore((s) => s.setSelectedModel);
  const pullQueue = useAppStore((s) => s.pullQueue);
  const profiles = useAppStore((s) => s.profiles);
  const refreshConnectionAndModels = useAppStore(
    (s) => s.refreshConnectionAndModels
  );
  const refreshSettingsAndProfiles = useAppStore(
    (s) => s.refreshSettingsAndProfiles
  );

  const [inspectModelName, setInspectModelName] = useState<string>(
    selectedModel || installedModels[0]?.name || ""
  );
  const [modelDetails, setModelDetails] = useState<ModelShowDetails | null>(
    null
  );
  const [detailsLoading, setDetailsLoading] = useState(false);

  const [modelCfg, setModelCfg] = useState<ModelConfig | null>(null);
  const [cfgDirty, setCfgDirty] = useState(false);
  const [cfgSavedMsg, setCfgSavedMsg] = useState<string | null>(null);

  const [browseQuery, setBrowseQuery] = useState("");
  const [browseResults, setBrowseResults] = useState<LibraryModelEntry[]>([]);
  const [browseLoading, setBrowseLoading] = useState(false);
  const [browseError, setBrowseError] = useState<string | null>(null);
  const [manualPullName, setManualPullName] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);

  useEffect(() => {
    if (!inspectModelName && installedModels.length > 0) {
      setInspectModelName(selectedModel || installedModels[0].name);
    }
  }, [installedModels, selectedModel, inspectModelName]);

  useEffect(() => {
    if (!inspectModelName) return;
    setDetailsLoading(true);
    void api
      .showModelDetails(inspectModelName)
      .then(setModelDetails)
      .catch(() => setModelDetails(null))
      .finally(() => setDetailsLoading(false));

    void api.getModelConfig(inspectModelName).then((c) => {
      setModelCfg(c);
      setCfgDirty(false);
    });
  }, [inspectModelName]);

  const searchLibrary = async (q: string) => {
    setBrowseLoading(true);
    setBrowseError(null);
    try {
      const list = await api.browseOllamaLibrary(q);
      setBrowseResults(list);
    } catch (e) {
      setBrowseError(String(e));
    } finally {
      setBrowseLoading(false);
    }
  };

  useEffect(() => {
    if (tab === "browse" && browseResults.length === 0 && !browseError) {
      void searchLibrary("");
    }
  }, [tab]);

  const startPull = async (name: string) => {
    const trimmed = name.trim();
    if (!trimmed) return;
    await api.pullModel(trimmed);
    setTab("queue");
  };

  const handleSaveModelCfg = async () => {
    if (!modelCfg) return;
    const saved = await api.saveModelConfig(modelCfg);
    setModelCfg(saved);
    setCfgDirty(false);
    setCfgSavedMsg("Saved and applied to subsequent inference requests.");
    await refreshSettingsAndProfiles();
    setTimeout(() => setCfgSavedMsg(null), 2500);
  };

  const activePulls = Object.values(pullQueue);

  return (
    <div className="main-area">
      <header className="topbar">
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <Cpu size={16} color="var(--accent)" />
          <span style={{ fontWeight: 600, fontSize: 14 }}>
            Ollama Model Manager
          </span>
          <span className="badge">{installedModels.length} installed</span>
        </div>
        <button
          className="btn btn-sm"
          onClick={() => void refreshConnectionAndModels()}
        >
          <RefreshCw size={13} /> Refresh Models
        </button>
      </header>

      <div className="tab-bar" style={{ paddingLeft: 20, background: "var(--bg-surface)" }}>
        {(
          [
            ["installed", "Installed Models"],
            ["browse", "Browse Library"],
            ["queue", `Download Queue (${activePulls.length})`],
            ["details", "Model Details"],
            ["settings", "Model Settings"],
          ] as [ManagerTab, string][]
        ).map(([id, label]) => (
          <button
            key={id}
            className={`tab-btn ${tab === id ? "active" : ""}`}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>

      <div className="page-container">
        <div className="page-inner">
          {tab === "installed" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              {installedModels.length === 0 ? (
                <div className="card">
                  <div style={{ fontWeight: 600, marginBottom: 4 }}>
                    No local Ollama models detected
                  </div>
                  <div style={{ color: "var(--text-secondary)", fontSize: 12.5 }}>
                    Ensure Ollama is running at your configured endpoint or pull a model from the Browse Library tab.
                  </div>
                </div>
              ) : (
                installedModels.map((m) => (
                  <div
                    key={m.name}
                    className="card"
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: 16,
                      borderColor:
                        m.name === selectedModel
                          ? "var(--accent)"
                          : "var(--border-subtle)",
                    }}
                  >
                    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                        <strong style={{ fontSize: 14 }}>{m.name}</strong>
                        {m.name === selectedModel && (
                          <span className="badge badge-accent">Active</span>
                        )}
                        {m.is_loaded && (
                          <span className="badge badge-success">
                            Loaded · VRAM {formatBytes(m.size_vram)}
                          </span>
                        )}
                      </div>

                      <div
                        style={{
                          display: "flex",
                          gap: 14,
                          fontSize: 12,
                          color: "var(--text-secondary)",
                          flexWrap: "wrap",
                        }}
                      >
                        <span>Size: {formatBytes(m.size)}</span>
                        {m.details.family && <span>Family: {m.details.family}</span>}
                        {m.details.parameter_size && (
                          <span>Params: {m.details.parameter_size}</span>
                        )}
                        {m.details.quantization_level && (
                          <span>Quant: {m.details.quantization_level}</span>
                        )}
                        {m.details.context_length && (
                          <span>
                            Max Ctx: {m.details.context_length.toLocaleString()}
                          </span>
                        )}
                      </div>

                      <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                        {m.capabilities.chat && (
                          <span className="badge">
                            <MessageSquare size={10} /> Chat
                          </span>
                        )}
                        {m.capabilities.coding && (
                          <span className="badge">
                            <Code2 size={10} /> Coding
                          </span>
                        )}
                        {m.capabilities.native_tools ? (
                          <span className="badge badge-accent">
                            <Wrench size={10} /> Native Tools
                          </span>
                        ) : (
                          <span className="badge badge-warning">
                            Fallback Tool Engine
                          </span>
                        )}
                        {m.capabilities.thinking && (
                          <span className="badge">
                            <Brain size={10} /> Thinking
                          </span>
                        )}
                        {m.capabilities.vision && (
                          <span className="badge">
                            <Eye size={10} /> Vision
                          </span>
                        )}
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6, flexShrink: 0, flexWrap: "wrap" }}>
                      {m.name !== selectedModel && (
                        <button
                          className="btn btn-primary btn-sm"
                          onClick={() => void setSelectedModel(m.name)}
                        >
                          Use Model
                        </button>
                      )}
                      <button
                        className="btn btn-sm"
                        onClick={() => {
                          setInspectModelName(m.name);
                          setTab("details");
                        }}
                      >
                        <Info size={12} /> Details
                      </button>
                      <button
                        className="btn btn-sm"
                        onClick={() => {
                          setInspectModelName(m.name);
                          setTab("settings");
                        }}
                      >
                        <Sliders size={12} /> Configure
                      </button>
                      {m.is_loaded && (
                        <button
                          className="btn btn-sm"
                          onClick={() =>
                            void api
                              .unloadModel(m.name)
                              .then(refreshConnectionAndModels)
                          }
                          title="Unload model from VRAM/RAM"
                        >
                          <PowerOff size={12} /> Unload
                        </button>
                      )}
                      <button
                        className="btn btn-danger btn-sm"
                        onClick={() => setConfirmDelete(m.name)}
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  </div>
                ))
              )}
            </div>
          )}

          {tab === "browse" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div className="card" style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <div style={{ display: "flex", flex: 1, gap: 8, minWidth: 260 }}>
                  <input
                    className="input"
                    style={{ flex: 1 }}
                    placeholder="Search Ollama library (e.g. qwen, llama, deepseek, codestral)..."
                    value={browseQuery}
                    onChange={(e) => setBrowseQuery(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void searchLibrary(browseQuery);
                    }}
                  />
                  <button
                    className="btn btn-primary"
                    disabled={browseLoading}
                    onClick={() => void searchLibrary(browseQuery)}
                  >
                    <Search size={13} /> Search
                  </button>
                </div>

                <div style={{ display: "flex", gap: 6, minWidth: 260 }}>
                  <input
                    className="input"
                    style={{ flex: 1 }}
                    placeholder="Or pull exact tag (e.g. qwen2.5-coder:7b)"
                    value={manualPullName}
                    onChange={(e) => setManualPullName(e.target.value)}
                  />
                  <button
                    className="btn"
                    disabled={!manualPullName.trim()}
                    onClick={() => void startPull(manualPullName)}
                  >
                    <Download size={13} /> Pull
                  </button>
                </div>
              </div>

              {browseError && (
                <div
                  className="card"
                  style={{
                    background: "var(--warning-muted)",
                    borderColor: "rgba(245,158,11,0.4)",
                    color: "#fcd34d",
                  }}
                >
                  {browseError}
                </div>
              )}

              {browseLoading ? (
                <div style={{ color: "var(--text-secondary)" }}>
                  Fetching Ollama model library...
                </div>
              ) : (
                <div className="grid-2">
                  {browseResults.map((item) => (
                    <div
                      key={item.name}
                      className="card"
                      style={{
                        display: "flex",
                        flexDirection: "column",
                        justifyContent: "space-between",
                        gap: 10,
                      }}
                    >
                      <div>
                        <div
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center",
                          }}
                        >
                          <strong style={{ fontSize: 14 }}>{item.name}</strong>
                          {item.pulls && (
                            <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                              {item.pulls} pulls
                            </span>
                          )}
                        </div>
                        <p
                          style={{
                            margin: "6px 0",
                            fontSize: 12,
                            color: "var(--text-secondary)",
                          }}
                        >
                          {item.description}
                        </p>
                        <div style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
                          {item.capabilities.map((c) => (
                            <span key={c} className="badge badge-accent">
                              {c}
                            </span>
                          ))}
                          {item.tags.slice(0, 6).map((t) => (
                            <span key={t} className="badge">
                              {t}
                            </span>
                          ))}
                        </div>
                      </div>

                      <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                        <button
                          className="btn btn-primary btn-sm"
                          onClick={() => void startPull(item.name)}
                        >
                          <Download size={12} /> Pull latest
                        </button>
                        {item.tags.slice(0, 3).map((tag) => (
                          <button
                            key={tag}
                            className="btn btn-sm"
                            onClick={() => void startPull(`${item.name}:${tag}`)}
                          >
                            :{tag}
                          </button>
                        ))}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {tab === "queue" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              {activePulls.length === 0 ? (
                <div className="card" style={{ color: "var(--text-muted)" }}>
                  No model downloads in queue.
                </div>
              ) : (
                activePulls.map((p) => (
                  <div key={p.model} className="card">
                    <div
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        marginBottom: 8,
                      }}
                    >
                      <div>
                        <strong>{p.model}</strong>
                        <span
                          style={{
                            marginLeft: 10,
                            fontSize: 12,
                            color: "var(--text-secondary)",
                          }}
                        >
                          {p.status}
                        </span>
                      </div>
                      {!p.done && (
                        <button
                          className="btn btn-danger btn-sm"
                          onClick={() => void api.cancelPull(p.model)}
                        >
                          <X size={12} /> Cancel
                        </button>
                      )}
                    </div>

                    <div
                      style={{
                        height: 8,
                        borderRadius: 4,
                        background: "var(--bg-root)",
                        overflow: "hidden",
                        marginBottom: 6,
                      }}
                    >
                      <div
                        style={{
                          width: `${p.percent ?? (p.done ? 100 : 10)}%`,
                          height: "100%",
                          background: p.error
                            ? "var(--danger)"
                            : p.done
                            ? "var(--success)"
                            : "var(--accent)",
                          transition: "width 0.2s",
                        }}
                      />
                    </div>

                    <div
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        fontSize: 11.5,
                        color: "var(--text-muted)",
                      }}
                    >
                      <span>
                        {p.completed ? formatBytes(p.completed) : ""}
                        {p.total ? ` / ${formatBytes(p.total)}` : ""}
                        {p.percent !== null ? ` (${p.percent.toFixed(1)}%)` : ""}
                      </span>
                      <span>
                        {p.speed_bytes_per_sec
                          ? `${formatBytes(p.speed_bytes_per_sec)}/s`
                          : ""}
                      </span>
                    </div>
                    {p.error && (
                      <div style={{ marginTop: 6, color: "#fca5a5", fontSize: 12 }}>
                        {p.error}
                      </div>
                    )}
                  </div>
                ))
              )}
            </div>
          )}

          {tab === "details" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              <div className="card" style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <span style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  Inspect Model:
                </span>
                <select
                  className="select"
                  value={inspectModelName}
                  onChange={(e) => setInspectModelName(e.target.value)}
                >
                  {installedModels.map((m) => (
                    <option key={m.name} value={m.name}>
                      {m.name}
                    </option>
                  ))}
                </select>
              </div>

              {detailsLoading ? (
                <div className="card">Loading /api/show metadata...</div>
              ) : modelDetails ? (
                <>
                  <div className="card grid-3">
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>FAMILY</div>
                      <div>{modelDetails.details.family || "-"}</div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>PARAMETERS</div>
                      <div>{modelDetails.details.parameter_size || "-"}</div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>QUANTIZATION</div>
                      <div>{modelDetails.details.quantization_level || "-"}</div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>CONTEXT LENGTH</div>
                      <div>{modelDetails.context_length?.toLocaleString() || "-"}</div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>RUNNER</div>
                      <div>{modelDetails.details.runner || "-"}</div>
                    </div>
                    <div>
                      <div style={{ fontSize: 11, color: "var(--text-muted)" }}>NATIVE TOOLS</div>
                      <div>
                        {modelDetails.capabilities.native_tools
                          ? "Supported"
                          : "Fallback Required"}
                      </div>
                    </div>
                  </div>

                  {modelDetails.default_options.length > 0 && (
                    <div className="card">
                      <strong style={{ fontSize: 13 }}>Model Default Parameters</strong>
                      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 8 }}>
                        {modelDetails.default_options.map(([k, v]) => (
                          <span key={k} className="badge">
                            {k}: {v}
                          </span>
                        ))}
                      </div>
                    </div>
                  )}

                  {modelDetails.template && (
                    <div className="card">
                      <strong style={{ fontSize: 13 }}>Template</strong>
                      <pre
                        style={{
                          margin: "8px 0 0",
                          padding: 10,
                          background: "var(--bg-root)",
                          borderRadius: 6,
                          fontFamily: "var(--font-mono)",
                          fontSize: 11.5,
                          maxHeight: 200,
                          overflow: "auto",
                        }}
                      >
                        {modelDetails.template}
                      </pre>
                    </div>
                  )}
                </>
              ) : (
                <div className="card">Select an installed model to inspect details.</div>
              )}
            </div>
          )}

          {tab === "settings" && modelCfg && (
            <div className="card" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 8 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                  <span style={{ fontWeight: 600 }}>Per-Model Configuration:</span>
                  <select
                    className="select"
                    value={inspectModelName}
                    onChange={(e) => setInspectModelName(e.target.value)}
                  >
                    {installedModels.map((m) => (
                      <option key={m.name} value={m.name}>
                        {m.name}
                      </option>
                    ))}
                  </select>
                  {cfgDirty && <span className="badge badge-warning">Unsaved changes</span>}
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    className="btn btn-sm"
                    onClick={() => {
                      setModelCfg({
                        ...modelCfg,
                        profile_id: null,
                        custom_system_prompt: null,
                        generation_params: { ...EMPTY_GEN_PARAMS },
                        resource_params: { ...EMPTY_RES_PARAMS },
                      });
                      setCfgDirty(true);
                    }}
                  >
                    Reset Overrides
                  </button>
                  <button
                    className="btn btn-primary btn-sm"
                    onClick={() => void handleSaveModelCfg()}
                  >
                    Save & Apply
                  </button>
                </div>
              </div>

              {cfgSavedMsg && (
                <div className="badge badge-success">{cfgSavedMsg}</div>
              )}

              <div className="grid-3">
                <div className="field-row">
                  <label className="field-label">Assigned Profile</label>
                  <select
                    className="select"
                    value={modelCfg.profile_id ?? ""}
                    onChange={(e) => {
                      setModelCfg({ ...modelCfg, profile_id: e.target.value || null });
                      setCfgDirty(true);
                    }}
                  >
                    <option value="">Use Global Default Profile</option>
                    {profiles.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="field-row">
                  <label className="field-label">Temperature (blank = inherit)</label>
                  <input
                    type="number"
                    step={0.05}
                    min={0}
                    max={2}
                    className="input"
                    placeholder="Inherit"
                    value={modelCfg.generation_params.temperature ?? ""}
                    onChange={(e) => {
                      setModelCfg({
                        ...modelCfg,
                        generation_params: {
                          ...modelCfg.generation_params,
                          temperature: e.target.value === "" ? null : parseFloat(e.target.value),
                        },
                      });
                      setCfgDirty(true);
                    }}
                  />
                </div>

                <div className="field-row">
                  <label className="field-label">Context Length (num_ctx)</label>
                  <input
                    type="number"
                    step={1024}
                    min={512}
                    className="input"
                    placeholder="Inherit"
                    value={modelCfg.resource_params.num_ctx ?? ""}
                    onChange={(e) => {
                      setModelCfg({
                        ...modelCfg,
                        resource_params: {
                          ...modelCfg.resource_params,
                          num_ctx: e.target.value === "" ? null : parseInt(e.target.value, 10),
                        },
                      });
                      setCfgDirty(true);
                    }}
                  />
                </div>

                <div className="field-row">
                  <label className="field-label">Top P</label>
                  <input
                    type="number"
                    step={0.05}
                    min={0.01}
                    max={1}
                    className="input"
                    placeholder="Inherit"
                    value={modelCfg.generation_params.top_p ?? ""}
                    onChange={(e) => {
                      setModelCfg({
                        ...modelCfg,
                        generation_params: {
                          ...modelCfg.generation_params,
                          top_p: e.target.value === "" ? null : parseFloat(e.target.value),
                        },
                      });
                      setCfgDirty(true);
                    }}
                  />
                </div>

                <div className="field-row">
                  <label className="field-label">Top K</label>
                  <input
                    type="number"
                    min={0}
                    className="input"
                    placeholder="Inherit"
                    value={modelCfg.generation_params.top_k ?? ""}
                    onChange={(e) => {
                      setModelCfg({
                        ...modelCfg,
                        generation_params: {
                          ...modelCfg.generation_params,
                          top_k: e.target.value === "" ? null : parseInt(e.target.value, 10),
                        },
                      });
                      setCfgDirty(true);
                    }}
                  />
                </div>

                <div className="field-row">
                  <label className="field-label">Repeat Penalty</label>
                  <input
                    type="number"
                    step={0.05}
                    min={0}
                    max={3}
                    className="input"
                    placeholder="Inherit"
                    value={modelCfg.generation_params.repeat_penalty ?? ""}
                    onChange={(e) => {
                      setModelCfg({
                        ...modelCfg,
                        generation_params: {
                          ...modelCfg.generation_params,
                          repeat_penalty: e.target.value === "" ? null : parseFloat(e.target.value),
                        },
                      });
                      setCfgDirty(true);
                    }}
                  />
                </div>
              </div>

              <div className="field-row">
                <div className="field-label">
                  <span>Custom Behavioral System Prompt for {modelCfg.model_name}</span>
                  <span>{(modelCfg.custom_system_prompt ?? "").length} chars</span>
                </div>
                <textarea
                  className="textarea"
                  rows={4}
                  placeholder="Optional custom behavioral prompt for this model (leave blank to inherit). FI Code core tool & safety rules always remain protected."
                  value={modelCfg.custom_system_prompt ?? ""}
                  onChange={(e) => {
                    setModelCfg({
                      ...modelCfg,
                      custom_system_prompt: e.target.value || null,
                    });
                    setCfgDirty(true);
                  }}
                />
              </div>
            </div>
          )}
        </div>
      </div>

      {confirmDelete && (
        <div className="modal-backdrop">
          <div className="modal-card" style={{ maxWidth: 440, padding: 18, gap: 14 }}>
            <strong style={{ fontSize: 15 }}>Delete Local Model</strong>
            <div style={{ color: "var(--text-secondary)", fontSize: 13 }}>
              Are you sure you want to delete <code>{confirmDelete}</code> from your local Ollama storage?
            </div>
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button className="btn" onClick={() => setConfirmDelete(null)}>
                Cancel
              </button>
              <button
                className="btn btn-danger"
                onClick={() => {
                  const target = confirmDelete;
                  setConfirmDelete(null);
                  void api.deleteModel(target).then(refreshConnectionAndModels);
                }}
              >
                Delete Model
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
