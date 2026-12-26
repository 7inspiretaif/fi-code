import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  BookOpen,
  FolderPlus,
  Plus,
  Puzzle,
  RefreshCw,
  Trash2,
  Wrench,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import { api } from "../services/api";
import type { DiscoveredPlugin, PluginToolManifest } from "../types";

export function PluginsPage() {
  const plugins = useAppStore((s) => s.plugins);
  const activeProject = useAppStore((s) => s.activeProject);
  const refreshPlugins = useAppStore((s) => s.refreshPlugins);
  const setPluginEnabled = useAppStore((s) => s.setPluginEnabled);
  const installPlugin = useAppStore((s) => s.installPlugin);
  const uninstallPlugin = useAppStore((s) => s.uninstallPlugin);

  const [sourcePath, setSourcePath] = useState("");
  const [installScope, setInstallScope] = useState<"global" | "workspace">(
    "global"
  );
  const [busy, setBusy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [mcpPreview, setMcpPreview] = useState<
    Record<string, PluginToolManifest[]>
  >({});
  const [expandedId, setExpandedId] = useState<string | null>(null);

  const browseFolder = async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: "Select Plugin Folder (containing plugin.json)",
    });
    if (typeof selected === "string" && selected) {
      setSourcePath(selected);
    }
  };

  const handleInstall = async () => {
    const path = sourcePath.trim();
    if (!path || busy) return;
    setBusy(true);
    setErrorMsg(null);
    setStatusMsg(null);
    try {
      const installed = await installPlugin(path, installScope);
      setSourcePath("");
      setStatusMsg(`Installed plugin '${installed.name}' (${installed.scope}).`);
    } catch (e) {
      setErrorMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleToggle = async (p: DiscoveredPlugin, targetScope: string, next: boolean) => {
    setErrorMsg(null);
    try {
      await setPluginEnabled(p.id, targetScope, next, p.install_path);
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  const handleSyncMcp = async (p: DiscoveredPlugin) => {
    setErrorMsg(null);
    try {
      const discovered = await api.syncPluginMcpTools(p.id, p.install_path);
      setMcpPreview((prev) => ({ ...prev, [p.id]: discovered }));
      setStatusMsg(`MCP server returned ${discovered.length} tool(s).`);
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  return (
    <div className="main-area">
      <header className="topbar">
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <Puzzle size={16} color="var(--accent)" />
          <span style={{ fontWeight: 600, fontSize: 14 }}>
            Plugins & MCP Extensions
          </span>
          <span className="badge">{plugins.length} discovered</span>
        </div>
        <button className="btn btn-sm" onClick={() => void refreshPlugins()}>
          <RefreshCw size={13} /> Rescan Plugins
        </button>
      </header>

      <div className="page-container">
        <div className="page-inner">
          {/* Install Local Plugin Card */}
          <div className="card" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <div>
              <strong style={{ fontSize: 13.5 }}>Install Local Plugin</strong>
              <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                Select a local directory containing <code>plugin.json</code> (with MCP stdio server, CLI tools, or <code>SKILL.md</code> / <code>rules.md</code>). Discovered automatically from global app data and workspace <code>.ficode/plugins/</code>.
              </div>
            </div>

            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
              <input
                className="input"
                style={{ flex: 1, minWidth: 260 }}
                placeholder="Path to local plugin folder..."
                value={sourcePath}
                onChange={(e) => setSourcePath(e.target.value)}
              />
              <button className="btn btn-sm" onClick={() => void browseFolder()}>
                <FolderPlus size={13} /> Browse
              </button>
              <select
                className="select"
                value={installScope}
                onChange={(e) =>
                  setInstallScope(e.target.value as "global" | "workspace")
                }
              >
                <option value="global">Global Scope</option>
                <option value="workspace" disabled={!activeProject}>
                  Workspace (.ficode/plugins)
                </option>
              </select>
              <button
                className="btn btn-primary btn-sm"
                disabled={!sourcePath.trim() || busy}
                onClick={() => void handleInstall()}
              >
                <Plus size={13} /> Install
              </button>
            </div>

            {errorMsg && (
              <div className="badge badge-danger" style={{ borderRadius: 6, padding: "6px 10px" }}>
                <AlertTriangle size={13} /> {errorMsg}
              </div>
            )}
            {statusMsg && (
              <div className="badge badge-success" style={{ borderRadius: 6, padding: "6px 10px" }}>
                {statusMsg}
              </div>
            )}
          </div>

          {/* Installed Plugins List */}
          {plugins.length === 0 ? (
            <div className="card" style={{ color: "var(--text-secondary)", fontSize: 12.5 }}>
              No plugins discovered yet. Drop a plugin folder into <code>.ficode/plugins/</code> inside your project or install one above.
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
              {plugins.map((p) => {
                const isExpanded = expandedId === `${p.scope}:${p.id}`;
                const syncedTools = mcpPreview[p.id];
                const tools = syncedTools ?? p.tools;

                return (
                  <div
                    key={`${p.scope}:${p.id}`}
                    className="card"
                    style={{
                      display: "flex",
                      flexDirection: "column",
                      gap: 10,
                      borderColor: p.effective_enabled
                        ? "var(--border-strong)"
                        : "var(--border-subtle)",
                      opacity: p.effective_enabled ? 1 : 0.72,
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "flex-start",
                        gap: 12,
                        flexWrap: "wrap",
                      }}
                    >
                      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                          <strong style={{ fontSize: 14 }}>{p.name}</strong>
                          <code style={{ fontSize: 11, color: "var(--text-muted)" }}>
                            {p.id}@{p.version}
                          </code>
                          <span className="badge badge-accent">{p.kind}</span>
                          <span className="badge">{p.scope}</span>
                          {p.mcp_server && (
                            <span className="badge badge-purple">MCP stdio</span>
                          )}
                          <span
                            className={`badge ${
                              p.effective_enabled ? "badge-success" : "badge-danger"
                            }`}
                          >
                            {p.effective_enabled ? "Enabled" : "Disabled"}
                          </span>
                        </div>
                        {p.description && (
                          <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                            {p.description}
                          </div>
                        )}
                        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                          Path: {p.install_path}
                        </div>
                        {p.error && (
                          <div style={{ fontSize: 12, color: "#fca5a5" }}>
                            Manifest Error: {p.error}
                          </div>
                        )}
                      </div>

                      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                        <label
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 5,
                            fontSize: 12,
                            cursor: "pointer",
                          }}
                        >
                          <input
                            type="checkbox"
                            checked={p.enabled_global}
                            onChange={(e) =>
                              void handleToggle(p, "global", e.target.checked)
                            }
                          />
                          Global
                        </label>

                        {activeProject && (
                          <label
                            style={{
                              display: "flex",
                              alignItems: "center",
                              gap: 5,
                              fontSize: 12,
                              cursor: "pointer",
                            }}
                          >
                            <input
                              type="checkbox"
                              checked={p.enabled_project ?? p.enabled_global}
                              onChange={(e) =>
                                void handleToggle(
                                  p,
                                  activeProject.id,
                                  e.target.checked
                                )
                              }
                            />
                            Project ({activeProject.name})
                          </label>
                        )}

                        {p.mcp_server && (
                          <button
                            className="btn btn-sm"
                            onClick={() => void handleSyncMcp(p)}
                            title="Probe tools/list from MCP stdio server"
                          >
                            <RefreshCw size={12} /> Probe MCP
                          </button>
                        )}

                        <button
                          className="btn btn-sm"
                          onClick={() =>
                            setExpandedId(isExpanded ? null : `${p.scope}:${p.id}`)
                          }
                        >
                          {isExpanded ? "Hide Details" : `Details (${tools.length} tools, ${p.skill_docs.length} docs)`}
                        </button>

                        {p.install_path.startsWith("builtin://") ? (
                          <span className="badge badge-accent">Built-in</span>
                        ) : (
                          <button
                            className="btn btn-danger btn-sm"
                            onClick={() => void uninstallPlugin(p.id, p.install_path)}
                            title="Uninstall plugin"
                          >
                            <Trash2 size={12} />
                          </button>
                        )}
                      </div>
                    </div>

                    {isExpanded && (
                      <div
                        style={{
                          paddingTop: 10,
                          borderTop: "1px solid var(--border-subtle)",
                          display: "flex",
                          flexDirection: "column",
                          gap: 10,
                        }}
                      >
                        {tools.length > 0 && (
                          <div>
                            <div
                              style={{
                                fontSize: 11,
                                color: "var(--text-muted)",
                                marginBottom: 6,
                                display: "flex",
                                alignItems: "center",
                                gap: 5,
                              }}
                            >
                              <Wrench size={11} /> REGISTERED TOOLS ({tools.length})
                            </div>
                            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                              {tools.map((t) => (
                                <div
                                  key={t.name}
                                  style={{
                                    padding: 8,
                                    borderRadius: 6,
                                    background: "var(--bg-root)",
                                    border: "1px solid var(--border-subtle)",
                                  }}
                                >
                                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                                    <code style={{ fontSize: 12 }}>{t.name}</code>
                                    <div style={{ display: "flex", gap: 5 }}>
                                      <span className={`badge ${t.mutating ? "badge-warning" : "badge-success"}`}>
                                        {t.mutating ? "mutating" : "read-only"}
                                      </span>
                                      {t.cli_command && (
                                        <span className="badge">CLI: {t.cli_command}</span>
                                      )}
                                    </div>
                                  </div>
                                  {t.description && (
                                    <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 3 }}>
                                      {t.description}
                                    </div>
                                  )}
                                </div>
                              ))}
                            </div>
                          </div>
                        )}

                        {p.skill_docs.length > 0 && (
                          <div>
                            <div
                              style={{
                                fontSize: 11,
                                color: "var(--text-muted)",
                                marginBottom: 6,
                                display: "flex",
                                alignItems: "center",
                                gap: 5,
                              }}
                            >
                              <BookOpen size={11} /> SKILL & RULE DOCUMENTS ({p.skill_docs.length})
                            </div>
                            {p.skill_docs.map((doc) => (
                              <div key={doc.file_name} style={{ marginBottom: 8 }}>
                                <div style={{ fontSize: 11.5, fontWeight: 600, marginBottom: 4 }}>
                                  {doc.file_name}
                                </div>
                                <pre
                                  style={{
                                    margin: 0,
                                    padding: 8,
                                    borderRadius: 6,
                                    background: "var(--bg-root)",
                                    border: "1px solid var(--border-subtle)",
                                    fontFamily: "var(--font-mono)",
                                    fontSize: 11,
                                    maxHeight: 160,
                                    overflow: "auto",
                                    whiteSpace: "pre-wrap",
                                  }}
                                >
                                  {doc.content}
                                </pre>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
