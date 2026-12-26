import { useEffect, useMemo, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  Check,
  CheckCircle2,
  Circle,
  Clock,
  Copy,
  Cpu,
  Database,
  ExternalLink,
  FileCode2,
  FileText,
  FolderOpen,
  GitBranch,
  Globe,
  Layers,
  ListChecks,
  Paperclip,
  Puzzle,
  Save,
  Search,
  Users,
  X,
  XCircle,
} from "lucide-react";
import { type BottomPanelTab, useAppStore } from "../stores/useAppStore";
import { api } from "../services/api";
import { DiffViewer } from "./MarkdownRenderer";
import { PtyTerminalPanel } from "./PtyTerminalPanel";
import { SwarmPanel } from "./SwarmPanel";
import { CodeMirrorEditor, type EditorDiagnostic } from "./CodeMirrorEditor";
import { ProblemsPanel } from "./ProblemsPanel";
import { TestRunnerPanel } from "./TestRunnerPanel";
import type { WebPageFetchResponse, WebSearchResponse } from "../types";

function CodeTabViewer({
  path,
  content,
  dirty,
  onChange,
  onSave,
  onAttach,
  diagnostics,
  jumpToLine,
}: {
  path: string;
  content: string;
  dirty: boolean;
  onChange: (next: string) => void;
  onSave: (content: string) => void;
  onAttach: () => void;
  diagnostics?: EditorDiagnostic[];
  jumpToLine?: { line: number; ts: number } | null;
}) {
  const [copied, setCopied] = useState(false);
  const lineCount = useMemo(() => content.split("\n").length, [content]);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 10, height: "100%" }}>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          gap: 10,
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <FileCode2 size={15} color="var(--accent)" />
          <code style={{ fontSize: 12.5 }}>
            {path}
            {dirty ? " ●" : ""}
          </code>
          <span className="badge">{lineCount} lines</span>
          {dirty && <span className="badge badge-accent">Unsaved</span>}
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          <button
            className={`btn btn-sm ${dirty ? "btn-primary" : ""}`}
            disabled={!dirty}
            onClick={() => onSave(content)}
            title="Save file (Ctrl+S)"
          >
            <Save size={12} /> Save
          </button>
          <button className="btn btn-sm" onClick={onAttach}>
            <Paperclip size={12} /> Attach to Agent
          </button>
          <button
            className="btn btn-sm"
            onClick={() => {
              void navigator.clipboard.writeText(content);
              setCopied(true);
              setTimeout(() => setCopied(false), 1500);
            }}
          >
            {copied ? <Check size={12} /> : <Copy size={12} />}
            <span>{copied ? "Copied" : "Copy"}</span>
          </button>
        </div>
      </div>

      <div style={{ flex: 1, minHeight: 360 }}>
        <CodeMirrorEditor
          path={path}
          value={content}
          onChange={onChange}
          onSave={onSave}
          diagnostics={diagnostics}
          jumpToLine={jumpToLine}
        />
      </div>
    </div>
  );
}

export function CenterWorkbench() {
  const activeProject = useAppStore((s) => s.activeProject);
  const projectContext = useAppStore((s) => s.projectContext);
  const openFiles = useAppStore((s) => s.openFiles);
  const updateOpenFileContent = useAppStore((s) => s.updateOpenFileContent);
  const saveOpenFile = useAppStore((s) => s.saveOpenFile);
  const editorJump = useAppStore((s) => s.editorJump);
  const diagnostics = useAppStore((s) => s.diagnostics);
  const ragStatus = useAppStore((s) => s.ragStatus);
  const ragIndexing = useAppStore((s) => s.ragIndexing);
  const indexWorkspaceRag = useAppStore((s) => s.indexWorkspaceRag);
  const activeCenterTab = useAppStore((s) => s.activeCenterTab);
  const setActiveCenterTab = useAppStore((s) => s.setActiveCenterTab);
  const closeFileTab = useAppStore((s) => s.closeFileTab);
  const addAttachedFile = useAppStore((s) => s.addAttachedFile);
  const openWorkspacePath = useAppStore((s) => s.openWorkspacePath);
  const recentProjects = useAppStore((s) => s.recentProjects);
  const setActivePage = useAppStore((s) => s.setActivePage);

  const taskPlan = useAppStore((s) => s.taskPlan);
  const activeSwarm = useAppStore((s) => s.activeSwarm);
  const installedModels = useAppStore((s) => s.installedModels);
  const plugins = useAppStore((s) => s.plugins);
  const gitStatus = useAppStore((s) => s.gitStatus);
  const toolLogs = useAppStore((s) => s.toolLogs);
  const liveTools = useAppStore((s) => s.liveToolEvents);

  const bottomPanelOpen = useAppStore((s) => s.bottomPanelOpen);
  const setBottomPanelOpen = useAppStore((s) => s.setBottomPanelOpen);
  const bottomPanelTab = useAppStore((s) => s.bottomPanelTab);
  const setBottomPanelTab = useAppStore((s) => s.setBottomPanelTab);
  const webActivity = useAppStore((s) => s.webActivity);
  const addWebActivity = useAppStore((s) => s.addWebActivity);
  const globalSettings = useAppStore((s) => s.globalSettings);

  const [drawerHeight, setDrawerHeight] = useState<number>(() => {
    const saved = Number(localStorage.getItem("ficode_bottom_drawer_height"));
    return Number.isFinite(saved) && saved >= 160 && saved <= 560 ? saved : 270;
  });
  const drawerDraggingRef = useRef(false);

  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (!drawerDraggingRef.current) return;
      const next = Math.min(560, Math.max(160, window.innerHeight - e.clientY));
      setDrawerHeight(next);
    };
    const onUp = () => {
      if (drawerDraggingRef.current) {
        drawerDraggingRef.current = false;
        document.body.style.cursor = "";
        localStorage.setItem("ficode_bottom_drawer_height", String(drawerHeight));
      }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [drawerHeight]);

  const [gitDiff, setGitDiff] = useState<string | null>(null);

  const [webInput, setWebInput] = useState("");
  const [webLoading, setWebLoading] = useState(false);
  const [webError, setWebError] = useState<string | null>(null);
  const [searchPreview, setSearchPreview] = useState<WebSearchResponse | null>(
    null
  );
  const [pagePreview, setPagePreview] = useState<WebPageFetchResponse | null>(
    null
  );

  const pickFolder = async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      title: "Select Project Workspace Folder",
    });
    if (typeof selected === "string" && selected) {
      await openWorkspacePath(selected);
    }
  };

  const loadGitDiff = async (path?: string) => {
    try {
      const res = await api.getWorkspaceGitDiff(path);
      setGitDiff(res.diff || "(No unstaged diff)");
      setActiveCenterTab("diff");
    } catch (e) {
      setGitDiff(String(e));
      setActiveCenterTab("diff");
    }
  };

  const runWebAction = async (raw?: string) => {
    const val = (raw ?? webInput).trim();
    if (!val || webLoading) return;
    setWebLoading(true);
    setWebError(null);
    try {
      if (val.startsWith("http://") || val.startsWith("https://")) {
        const page = await api.fetchWebpageDirect(val);
        setPagePreview(page);
        setSearchPreview(null);
        addWebActivity({
          id: `manual-${Date.now()}`,
          kind: "fetch",
          queryOrUrl: page.url,
          title: page.title || undefined,
          summary: `${page.total_chars} chars fetched`,
          timestamp: new Date().toISOString(),
        });
      } else {
        const res = await api.webSearchDirect(val);
        setSearchPreview(res);
        setPagePreview(null);
        addWebActivity({
          id: `manual-${Date.now()}`,
          kind: "search",
          queryOrUrl: res.query,
          summary: `${res.count} results`,
          urls: res.results,
          timestamp: new Date().toISOString(),
        });
      }
    } catch (e) {
      setWebError(String(e));
    } finally {
      setWebLoading(false);
    }
  };

  const openFile = activeCenterTab.startsWith("file:")
    ? openFiles.find((f) => `file:${f.path}` === activeCenterTab)
    : undefined;
  const webEnabled = globalSettings?.web_browsing_enabled ?? true;
  const enabledPlugins = plugins.filter((p) => p.effective_enabled).length;

  return (
    <main className="ag-workbench">
      {/* Center Workbench Tabs */}
      <div className="ag-tabs-bar">
        <button
          className={`ag-tab ${activeCenterTab === "overview" ? "active" : ""}`}
          onClick={() => setActiveCenterTab("overview")}
        >
          <Layers size={13} color="var(--accent)" />
          <span>Overview</span>
        </button>

        {taskPlan && (
          <button
            className={`ag-tab ${activeCenterTab === "plan" ? "active" : ""}`}
            onClick={() => setActiveCenterTab("plan")}
          >
            <ListChecks size={13} color="var(--success)" />
            <span>Task Plan</span>
          </button>
        )}

        {activeCenterTab === "swarm" && (
          <button
            className="ag-tab active"
            onClick={() => setActiveCenterTab("swarm")}
          >
            <Users size={13} strokeWidth={1.5} />
            <span>Agent Swarm</span>
            {activeSwarm && (
              <span className="badge" style={{ padding: "0 5px", fontSize: 10 }}>
                {activeSwarm.workers.length}
              </span>
            )}
            <span
              className="btn-icon"
              style={{ padding: 1 }}
              onClick={(e) => {
                e.stopPropagation();
                setActiveCenterTab("overview");
              }}
            >
              <X size={11} />
            </span>
          </button>
        )}

        {gitDiff !== null && (
          <button
            className={`ag-tab ${activeCenterTab === "diff" ? "active" : ""}`}
            onClick={() => setActiveCenterTab("diff")}
          >
            <GitBranch size={13} color="var(--warning)" />
            <span>Git Diff</span>
            <span
              className="btn-icon"
              style={{ padding: 1 }}
              onClick={(e) => {
                e.stopPropagation();
                setGitDiff(null);
                if (activeCenterTab === "diff") setActiveCenterTab("overview");
              }}
            >
              <X size={11} />
            </span>
          </button>
        )}

        {openFiles.map((f) => {
          const tabId = `file:${f.path}`;
          const base = f.path.split("/").pop() || f.path;
          return (
            <button
              key={tabId}
              className={`ag-tab ${activeCenterTab === tabId ? "active" : ""}`}
              onClick={() => setActiveCenterTab(tabId)}
              title={f.path}
            >
              <FileCode2 size={13} color="var(--text-muted)" />
              <span>
                {base}
                {f.dirty ? " ●" : ""}
              </span>
              <span
                className="btn-icon"
                style={{ padding: 1 }}
                onClick={(e) => {
                  e.stopPropagation();
                  closeFileTab(f.path);
                }}
              >
                <X size={11} />
              </span>
            </button>
          );
        })}
      </div>

      {/* Main Workbench Canvas */}
      <div className="ag-workbench-body">
        {activeCenterTab === "overview" && (
          <div style={{ maxWidth: 920, margin: "0 auto", display: "flex", flexDirection: "column", gap: 16 }}>
            <div
              className="card"
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: 14,
                flexWrap: "wrap",
              }}
            >
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <div style={{ fontSize: 17, fontWeight: 600, letterSpacing: "-0.015em" }}>
                  {projectContext ? projectContext.name : "FI Code Workbench"}
                </div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  {projectContext
                    ? `${projectContext.project_type} · ${projectContext.file_count} indexed files`
                    : "Open a local project folder to unlock autonomous file edits, tree-sitter symbols, git diffs, and terminal tools."}
                </div>
                {projectContext && (
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 4 }}>
                    {projectContext.detected_ecosystems.map((e) => (
                      <span key={e} className="badge">
                        {e}
                      </span>
                    ))}
                    {projectContext.has_agents_md && (
                      <span className="badge badge-success">
                        <FileText size={10} /> AGENTS.md Loaded
                      </span>
                    )}
                  </div>
                )}
              </div>

              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <button className="btn btn-primary btn-sm" onClick={() => void pickFolder()}>
                  <FolderOpen size={13} /> {activeProject ? "Switch Folder" : "Open Workspace"}
                </button>
                {activeProject && (
                  <>
                    <button
                      className="btn btn-sm"
                      disabled={ragIndexing}
                      onClick={() => void indexWorkspaceRag()}
                      title={
                        ragStatus
                          ? `${ragStatus.indexed_files} files / ${ragStatus.chunk_count} chunks (${ragStatus.embedding_model ?? "keyword fallback"})`
                          : "Index workspace for local RAG semantic search"
                      }
                    >
                      <Database size={13} />{" "}
                      {ragIndexing
                        ? "Indexing..."
                        : ragStatus && ragStatus.chunk_count > 0
                          ? `RAG Indexed (${ragStatus.chunk_count})`
                          : "Index Workspace (RAG)"}
                    </button>
                    <button className="btn btn-sm" onClick={() => void loadGitDiff()}>
                      <GitBranch size={13} /> Inspect Git Diff
                    </button>
                  </>
                )}
              </div>
            </div>

            {/* Antigravity Quick Telemetry Grid */}
            <div className="grid-3">
              <div
                className="card"
                style={{ cursor: "pointer" }}
                onClick={() => setActivePage("models")}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, color: "var(--text-muted)" }}>
                  <Cpu size={14} strokeWidth={1.5} /> Local models
                </div>
                <div style={{ fontSize: 19, fontWeight: 600, marginTop: 6 }}>
                  {installedModels.length} Installed
                </div>
                <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 2 }}>
                  Ollama local inference & capability routing
                </div>
              </div>

              <div
                className="card"
                style={{ cursor: "pointer" }}
                onClick={() => setActiveCenterTab("swarm")}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, color: "var(--text-muted)" }}>
                  <Users size={14} strokeWidth={1.5} /> Agent swarm
                </div>
                <div style={{ fontSize: 19, fontWeight: 600, marginTop: 6 }}>
                  {activeSwarm ? activeSwarm.session.status.toUpperCase() : "Ready"}
                </div>
                <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 2 }}>
                  Multi-agent Researcher, Coder & Reviewer
                </div>
              </div>

              <div
                className="card"
                style={{ cursor: "pointer" }}
                onClick={() => setActivePage("plugins")}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, color: "var(--text-muted)" }}>
                  <Puzzle size={14} strokeWidth={1.5} /> Plugins and MCP
                </div>
                <div style={{ fontSize: 19, fontWeight: 600, marginTop: 6 }}>
                  {enabledPlugins} Active
                </div>
                <div style={{ fontSize: 11.5, color: "var(--text-secondary)", marginTop: 2 }}>
                  Local MCP stdio tools & SKILL.md rules
                </div>
              </div>
            </div>

            {projectContext?.agents_md_content && (
              <div className="card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div style={{ fontSize: 12, fontWeight: 500, color: "var(--text-muted)" }}>
                  Workspace instructions (AGENTS.md)
                </div>
                <pre
                  style={{
                    margin: 0,
                    padding: 10,
                    borderRadius: 8,
                    background: "var(--bg-root)",
                    border: "1px solid var(--border-subtle)",
                    fontFamily: "var(--font-mono)",
                    fontSize: 11.5,
                    whiteSpace: "pre-wrap",
                    maxHeight: 200,
                    overflowY: "auto",
                  }}
                >
                  {projectContext.agents_md_content}
                </pre>
              </div>
            )}

            {!activeProject && recentProjects.length > 0 && (
              <div className="card" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div style={{ fontSize: 12, fontWeight: 500, color: "var(--text-muted)" }}>
                  Recent projects
                </div>
                <div className="grid-2">
                  {recentProjects.slice(0, 6).map((p) => (
                    <div
                      key={p.id}
                      className="starter-chip"
                      onClick={() => void openWorkspacePath(p.root_path)}
                    >
                      <strong style={{ fontSize: 13 }}>{p.name}</strong>
                      <span style={{ fontSize: 11, color: "var(--text-muted)", overflow: "hidden", textOverflow: "ellipsis" }}>
                        {p.root_path}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        {activeCenterTab === "plan" && taskPlan && (
          <div style={{ maxWidth: 820, margin: "0 auto", display: "flex", flexDirection: "column", gap: 12 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div>
                <div style={{ fontSize: 11, color: "var(--text-muted)" }}>ARTIFACT · IMPLEMENTATION PLAN</div>
                <h2 style={{ margin: "2px 0 0", fontSize: 17 }}>{taskPlan.title}</h2>
              </div>
              <span className="badge badge-accent">
                {taskPlan.steps.filter((s) => s.status === "completed").length}/{taskPlan.steps.length} done
              </span>
            </div>
            {taskPlan.steps.map((step, i) => (
              <div
                key={step.id}
                className="card"
                style={{ display: "flex", alignItems: "flex-start", gap: 10 }}
              >
                {step.status === "completed" ? (
                  <CheckCircle2 size={16} color="var(--success)" />
                ) : step.status === "failed" ? (
                  <XCircle size={16} color="var(--danger)" />
                ) : step.status === "in_progress" ? (
                  <Clock size={16} color="var(--accent)" />
                ) : (
                  <Circle size={16} color="var(--text-muted)" />
                )}
                <div style={{ flex: 1 }}>
                  <div style={{ fontWeight: 600, fontSize: 13 }}>
                    {i + 1}. {step.title}
                  </div>
                  {step.detail && (
                    <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 3 }}>
                      {step.detail}
                    </div>
                  )}
                </div>
                <span className="badge">{step.status}</span>
              </div>
            ))}
          </div>
        )}

        {activeCenterTab === "swarm" && (
          <div style={{ maxWidth: 920, margin: "0 auto" }}>
            <SwarmPanel />
          </div>
        )}

        {activeCenterTab === "diff" && gitDiff !== null && (
          <div style={{ maxWidth: 960, margin: "0 auto", display: "flex", flexDirection: "column", gap: 10 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <strong style={{ fontSize: 14 }}>Workspace Git Diff</strong>
              <button className="btn btn-sm" onClick={() => void loadGitDiff()}>
                Refresh Diff
              </button>
            </div>
            <DiffViewer diff={gitDiff} />
          </div>
        )}

        {openFile && (
          <CodeTabViewer
            path={openFile.path}
            content={openFile.content}
            dirty={openFile.dirty}
            onChange={(next) => updateOpenFileContent(openFile.path, next)}
            onSave={(content) => void saveOpenFile(openFile.path, content)}
            onAttach={() => addAttachedFile(openFile.path)}
            diagnostics={diagnostics?.items
              .filter(
                (d) =>
                  d.file === openFile.path ||
                  openFile.path.endsWith(d.file) ||
                  d.file.endsWith(openFile.path)
              )
              .map((d) => ({
                line: d.line,
                column: d.column,
                severity: d.severity,
                message: d.code ? `[${d.code}] ${d.message}` : d.message,
              }))}
            jumpToLine={
              editorJump && editorJump.path === openFile.path
                ? { line: editorJump.line, ts: editorJump.ts }
                : null
            }
          />
        )}
      </div>

      {/* Collapsible Bottom Drawer (PTY Terminal, Tool Logs, Web, Git) */}
      {bottomPanelOpen && (
        <section className="ag-bottom-drawer" style={{ height: drawerHeight }}>
          <div
            className="ag-bottom-resize-handle"
            title="Drag to resize bottom drawer"
            onMouseDown={() => {
              drawerDraggingRef.current = true;
              document.body.style.cursor = "row-resize";
            }}
          />
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              borderBottom: "1px solid var(--border-subtle)",
              paddingRight: 10,
            }}
          >
            <div className="tab-bar" style={{ borderBottom: "none" }}>
              {(
                [
                  ["terminal", "Terminal (PTY)"],
                  [
                    "problems",
                    `Problems${diagnostics && diagnostics.items.length > 0 ? ` (${diagnostics.items.length})` : ""}`,
                  ],
                  ["tests", "Tests"],
                  ["logs", `Tool Logs (${liveTools.length + toolLogs.length})`],
                  ["web", "Web"],
                  ["git", "Source Control"],
                ] as [BottomPanelTab, string][]
              ).map(([id, label]) => (
                <button
                  key={id}
                  className={`tab-btn ${bottomPanelTab === id ? "active" : ""}`}
                  onClick={() => setBottomPanelTab(id)}
                >
                  {label}
                </button>
              ))}
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <span className="kbd">Ctrl+`</span>
              <button
                className="btn-icon"
                onClick={() => setBottomPanelOpen(false)}
                title="Close bottom drawer"
              >
                <X size={14} />
              </button>
            </div>
          </div>

          <div
            style={{
              flex: 1,
              minHeight: 0,
              overflowY: bottomPanelTab === "terminal" ? "hidden" : "auto",
              padding: bottomPanelTab === "terminal" ? "8px 10px" : 12,
            }}
          >
            {bottomPanelTab === "terminal" && <PtyTerminalPanel />}
            {bottomPanelTab === "problems" && <ProblemsPanel />}
            {bottomPanelTab === "tests" && <TestRunnerPanel />}

            {bottomPanelTab === "logs" && (
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                {liveTools.map((t) => (
                  <div key={t.tool_call_id} className="sidebar-item" style={{ background: "var(--bg-card)" }}>
                    <code>{t.tool_name}</code>
                    <span className={`badge ${t.status === "succeeded" ? "badge-success" : "badge-accent"}`}>
                      {t.status}
                    </span>
                  </div>
                ))}
                {toolLogs.map((log) => (
                  <div key={log.id} className="sidebar-item" style={{ background: "var(--bg-card)" }}>
                    <code>{log.tool_name}</code>
                    <span className={`badge ${log.success ? "badge-success" : "badge-danger"}`}>
                      {log.success ? "ok" : "err"} · {log.duration_ms}ms · {log.approved_by}
                    </span>
                  </div>
                ))}
              </div>
            )}

            {bottomPanelTab === "web" && (
              <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
                <div style={{ display: "flex", gap: 6 }}>
                  <input
                    className="input"
                    style={{ flex: 1, fontSize: 12 }}
                    placeholder={
                      webEnabled
                        ? "Search web or enter https:// URL..."
                        : "Web browsing disabled in settings"
                    }
                    disabled={!webEnabled || webLoading}
                    value={webInput}
                    onChange={(e) => setWebInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void runWebAction();
                    }}
                  />
                  <button
                    className="btn btn-primary btn-sm"
                    disabled={!webEnabled || webLoading || !webInput.trim()}
                    onClick={() => void runWebAction()}
                  >
                    <Search size={12} /> Go
                  </button>
                </div>

                {webError && <div style={{ color: "#fca5a5", fontSize: 12 }}>{webError}</div>}

                {searchPreview && (
                  <div className="grid-2">
                    {searchPreview.results.map((r, i) => (
                      <div key={i} className="card" style={{ padding: 9 }}>
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 6 }}>
                          <strong style={{ fontSize: 12 }}>{r.title}</strong>
                          <button
                            className="btn btn-sm"
                            style={{ padding: "2px 6px", fontSize: 10.5 }}
                            onClick={() => {
                              setWebInput(r.url);
                              void runWebAction(r.url);
                            }}
                          >
                            Read
                          </button>
                        </div>
                        <div style={{ fontSize: 11, color: "var(--text-muted)", marginTop: 2 }}>
                          {r.url}
                        </div>
                      </div>
                    ))}
                  </div>
                )}

                {pagePreview && (
                  <div className="card" style={{ padding: 10 }}>
                    <div style={{ display: "flex", justifyContent: "space-between", marginBottom: 4 }}>
                      <strong>{pagePreview.title || pagePreview.url}</strong>
                      <a href={pagePreview.url} target="_blank" rel="noreferrer">
                        <ExternalLink size={12} />
                      </a>
                    </div>
                    <pre style={{ margin: 0, whiteSpace: "pre-wrap", fontSize: 11.5 }}>
                      {pagePreview.content}
                    </pre>
                  </div>
                )}

                {!searchPreview && !pagePreview && webActivity.length > 0 && (
                  <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                    {webActivity.slice(0, 8).map((item) => (
                      <button
                        key={item.id}
                        className="btn btn-sm"
                        onClick={() => {
                          setWebInput(item.queryOrUrl);
                          void runWebAction(item.queryOrUrl);
                        }}
                      >
                        <Globe size={11} color="var(--purple)" />
                        <span>{item.title || item.queryOrUrl}</span>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}

            {bottomPanelTab === "git" && (
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span style={{ fontWeight: 600, fontSize: 12 }}>
                    Branch: {gitStatus?.branch || "N/A"}
                  </span>
                  <button className="btn btn-sm" onClick={() => void loadGitDiff()}>
                    View Full Diff
                  </button>
                </div>
                {gitStatus && !gitStatus.clean ? (
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    {[
                      ...gitStatus.modified.map((f) => ({ f, tag: "M" })),
                      ...gitStatus.added.map((f) => ({ f, tag: "A" })),
                      ...gitStatus.deleted.map((f) => ({ f, tag: "D" })),
                      ...gitStatus.untracked.map((f) => ({ f, tag: "?" })),
                    ].map((item) => (
                      <button
                        key={`${item.tag}-${item.f}`}
                        className="btn btn-sm"
                        onClick={() => void loadGitDiff(item.f)}
                      >
                        <span className="badge">{item.tag}</span> {item.f}
                      </button>
                    ))}
                  </div>
                ) : (
                  <div style={{ color: "var(--text-muted)", fontSize: 12 }}>Working tree clean.</div>
                )}
              </div>
            )}
          </div>
        </section>
      )}
    </main>
  );
}
