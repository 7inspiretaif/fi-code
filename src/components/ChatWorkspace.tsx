import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  ArrowUp,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FileCode2,
  Globe,
  History,
  ImagePlus,
  Layers,
  ListChecks,
  Paperclip,
  Plus,
  RotateCcw,
  Shield,
  Sparkles,
  Square,
  Users,
  Wrench,
  X,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import { api } from "../services/api";
import { DiffViewer, MarkdownRenderer } from "./MarkdownRenderer";
import { ModelSelector } from "./ModelSelector";
import { QuickSettingsPopover } from "./QuickSettingsPopover";
import { ComposerAutocomplete } from "./ComposerAutocomplete";
import type {
  AgentMode,
  CheckpointRecord,
  MessageRecord,
  PermissionLevel,
} from "../types";

function parseMessageImages(attachmentsJson: string | null): string[] {
  if (!attachmentsJson) return [];
  try {
    const parsed = JSON.parse(attachmentsJson) as unknown;
    if (
      parsed &&
      typeof parsed === "object" &&
      !Array.isArray(parsed) &&
      Array.isArray((parsed as { images?: unknown }).images)
    ) {
      return (parsed as { images: unknown[] }).images
        .filter((x): x is string => typeof x === "string" && x.length > 0)
        .map((s) => (s.startsWith("data:") ? s : `data:image/png;base64,${s}`));
    }
  } catch {
    // ignore
  }
  return [];
}

function ToolMessageCard({
  msg,
  onOpenFile,
}: {
  msg: MessageRecord;
  onOpenFile: (path: string) => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const parsed = useMemo(() => {
    try {
      return JSON.parse(msg.content) as Record<string, unknown>;
    } catch {
      return null;
    }
  }, [msg.content]);

  const diff = typeof parsed?.diff === "string" ? parsed.diff : null;
  const hasError = typeof parsed?.error === "string";
  const filePath = typeof parsed?.path === "string" ? parsed.path : null;
  const isWebTool =
    msg.tool_name === "web_search" || msg.tool_name === "fetch_webpage";

  const webResults =
    msg.tool_name === "web_search" && Array.isArray(parsed?.results)
      ? (parsed.results as { title?: string; url?: string; snippet?: string }[])
      : null;

  return (
    <div className="tool-step-item">
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          cursor: "pointer",
          gap: 6,
        }}
        onClick={() => setExpanded((e) => !e)}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
          {expanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
          {isWebTool ? (
            <Globe size={12} color={hasError ? "var(--danger)" : "var(--purple)"} />
          ) : (
            <Wrench size={12} color={hasError ? "var(--danger)" : "var(--accent)"} />
          )}
          <code style={{ fontSize: 11.5 }}>{msg.tool_name || "tool"}</code>
          {filePath && (
            <span
              style={{
                fontSize: 11,
                color: "var(--text-secondary)",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
            >
              {filePath}
            </span>
          )}
          {msg.tool_name === "web_search" && typeof parsed?.query === "string" && (
            <span
              style={{
                fontSize: 11,
                color: "var(--text-secondary)",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
            >
              “{parsed.query}”
            </span>
          )}
          <span className={`badge ${hasError ? "badge-danger" : "badge-success"}`}>
            {hasError ? "error" : "ok"}
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
          {filePath && !hasError && msg.tool_name !== "delete_file" && (
            <button
              className="btn-icon"
              title="Open file in Center Workbench"
              onClick={(e) => {
                e.stopPropagation();
                onOpenFile(filePath);
              }}
            >
              <FileCode2 size={12} color="var(--accent)" />
            </button>
          )}
          <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
            {expanded ? "Hide" : "Output"}
          </span>
        </div>
      </div>

      {webResults && webResults.length > 0 && !expanded && (
        <div style={{ marginTop: 6, display: "flex", gap: 5, flexWrap: "wrap" }}>
          {webResults.slice(0, 3).map((r, i) => (
            <a
              key={i}
              href={r.url}
              target="_blank"
              rel="noreferrer"
              className="badge"
              style={{ textDecoration: "none", maxWidth: 200 }}
              title={r.url}
            >
              <ExternalLink size={10} />
              <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {r.title || r.url}
              </span>
            </a>
          ))}
        </div>
      )}

      {diff && (
        <div style={{ marginTop: 7 }}>
          <DiffViewer diff={diff} />
        </div>
      )}

      {expanded && (
        <pre
          style={{
            margin: "7px 0 0",
            padding: 8,
            borderRadius: 6,
            background: "var(--bg-root)",
            fontFamily: "var(--font-mono)",
            fontSize: 11,
            maxHeight: 220,
            overflow: "auto",
            whiteSpace: "pre-wrap",
          }}
        >
          {parsed ? JSON.stringify(parsed, null, 2) : msg.content}
        </pre>
      )}
    </div>
  );
}

function ToolGroupTimeline({
  tools,
  onOpenFile,
}: {
  tools: MessageRecord[];
  onOpenFile: (path: string) => void;
}) {
  const [open, setOpen] = useState(tools.length === 1);

  const errorCount = useMemo(
    () =>
      tools.filter((t) => {
        try {
          const p = JSON.parse(t.content) as Record<string, unknown>;
          return typeof p?.error === "string";
        } catch {
          return false;
        }
      }).length,
    [tools]
  );

  if (tools.length === 1) {
    return (
      <div className="message-card tool">
        <ToolMessageCard msg={tools[0]} onOpenFile={onOpenFile} />
      </div>
    );
  }

  return (
    <div className="message-card tool">
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          cursor: "pointer",
        }}
        onClick={() => setOpen((o) => !o)}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 7, flexWrap: "wrap" }}>
          {open ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
          <Layers size={12} color="var(--accent)" />
          <span style={{ fontWeight: 600, fontSize: 12, color: "var(--text-primary)" }}>
            Ran {tools.length} actions
          </span>
          <span className={`badge ${errorCount > 0 ? "badge-warning" : "badge-success"}`}>
            {tools.length - errorCount}/{tools.length} ok
          </span>
        </div>
        <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
          {open ? "Collapse" : "Expand"}
        </span>
      </div>

      {!open && (
        <div style={{ display: "flex", gap: 4, flexWrap: "wrap", marginTop: 6 }}>
          {tools.map((t) => (
            <span key={t.id} className="badge" style={{ fontFamily: "var(--font-mono)", fontSize: 10.5 }}>
              {t.tool_name || "tool"}
            </span>
          ))}
        </div>
      )}

      {open && (
        <div className="tool-timeline-list">
          {tools.map((t) => (
            <ToolMessageCard key={t.id} msg={t} onOpenFile={onOpenFile} />
          ))}
        </div>
      )}
    </div>
  );
}

type RenderGroup =
  | { kind: "message"; msg: MessageRecord }
  | { kind: "tool_group"; id: string; tools: MessageRecord[] };

export function ChatWorkspace() {
  const layoutMode = useAppStore((s) => s.layoutMode);
  const setLayoutMode = useAppStore((s) => s.setLayoutMode);
  const setActiveCenterTab = useAppStore((s) => s.setActiveCenterTab);
  const openFilePreview = useAppStore((s) => s.openFilePreview);
  const createNewConversation = useAppStore((s) => s.createNewConversation);

  const activeConversation = useAppStore((s) => s.activeConversation);
  const messages = useAppStore((s) => s.messages);
  const taskPlan = useAppStore((s) => s.taskPlan);
  const isStreaming = useAppStore((s) => s.isStreaming);
  const streamingContent = useAppStore((s) => s.streamingContent);
  const streamingThinking = useAppStore((s) => s.streamingThinking);
  const agentStatus = useAppStore((s) => s.agentStatus);
  const resolvedMode = useAppStore((s) => s.resolvedMode);
  const liveToolEvents = useAppStore((s) => s.liveToolEvents);
  const attachedFiles = useAppStore((s) => s.attachedFiles);
  const removeAttachedFile = useAppStore((s) => s.removeAttachedFile);
  const addAttachedFile = useAppStore((s) => s.addAttachedFile);
  const attachedImages = useAppStore((s) => s.attachedImages);
  const addAttachedImage = useAppStore((s) => s.addAttachedImage);
  const removeAttachedImage = useAppStore((s) => s.removeAttachedImage);
  const fileTree = useAppStore((s) => s.fileTree);
  const installedModels = useAppStore((s) => s.installedModels);
  const selectedModel = useAppStore((s) => s.selectedModel);
  const checkpoints = useAppStore((s) => s.checkpoints);
  const restoreCheckpointById = useAppStore((s) => s.restoreCheckpointById);
  const indexWorkspaceRag = useAppStore((s) => s.indexWorkspaceRag);
  const effectiveConfig = useAppStore((s) => s.effectiveConfig);
  const globalSettings = useAppStore((s) => s.globalSettings);
  const toggleWebBrowsing = useAppStore((s) => s.toggleWebBrowsing);
  const lastError = useAppStore((s) => s.lastError);
  const activeProject = useAppStore((s) => s.activeProject);

  const sendPrompt = useAppStore((s) => s.sendPrompt);
  const cancelActiveRun = useAppStore((s) => s.cancelActiveRun);
  const updateActiveConversationMeta = useAppStore(
    (s) => s.updateActiveConversationMeta
  );

  const [paneWidth, setPaneWidth] = useState<number>(() => {
    const saved = Number(localStorage.getItem("ficode_agent_pane_width"));
    return Number.isFinite(saved) && saved >= 340 && saved <= 720 ? saved : 460;
  });
  const draggingRef = useRef(false);

  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (!draggingRef.current) return;
      const next = Math.min(720, Math.max(340, window.innerWidth - e.clientX));
      setPaneWidth(next);
    };
    const onUp = () => {
      if (draggingRef.current) {
        draggingRef.current = false;
        document.body.style.cursor = "";
        localStorage.setItem("ficode_agent_pane_width", String(paneWidth));
      }
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [paneWidth]);

  const prompt = useAppStore((s) => s.draftPrompt);
  const setPrompt = useAppStore((s) => s.setDraftPrompt);
  const [attachInputOpen, setAttachInputOpen] = useState(false);
  const [attachPath, setAttachPath] = useState("");
  const [checkpointsOpen, setCheckpointsOpen] = useState(false);
  const [previewCheckpoint, setPreviewCheckpoint] = useState<{
    cp: CheckpointRecord;
    diff: string;
  } | null>(null);
  const [dragActive, setDragActive] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  const selectedModelInfo = useMemo(
    () => installedModels.find((m) => m.name === selectedModel) ?? null,
    [installedModels, selectedModel]
  );
  const modelSupportsVision = selectedModelInfo?.capabilities.vision ?? false;

  const ingestImageFiles = (files: FileList | File[]) => {
    Array.from(files).forEach((file) => {
      if (!file.type.startsWith("image/")) return;
      const reader = new FileReader();
      reader.onload = () => {
        const dataUrl = String(reader.result || "");
        const base64 = dataUrl.includes(";base64,")
          ? dataUrl.split(";base64,")[1]
          : dataUrl;
        addAttachedImage({
          id: `img-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          name: file.name || "pasted-image.png",
          mimeType: file.type,
          dataUrl,
          base64,
        });
      };
      reader.readAsDataURL(file);
    });
  };

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const raf = requestAnimationFrame(() => {
      el.scrollTop = el.scrollHeight;
    });
    return () => cancelAnimationFrame(raf);
  }, [messages.length, streamingContent, streamingThinking, liveToolEvents.length]);

  const groupedMessages = useMemo<RenderGroup[]>(() => {
    const groups: RenderGroup[] = [];
    for (const m of messages) {
      if (m.role === "tool") {
        const prev = groups[groups.length - 1];
        if (prev && prev.kind === "tool_group") {
          prev.tools.push(m);
        } else {
          groups.push({ kind: "tool_group", id: `tg-${m.id}`, tools: [m] });
        }
      } else {
        groups.push({ kind: "message", msg: m });
      }
    }
    return groups;
  }, [messages]);

  const baseHistoryChars = useMemo(
    () => messages.reduce((acc, m) => acc + m.content.length, 0),
    [messages]
  );
  const estTokens = Math.ceil((baseHistoryChars + streamingContent.length) / 3.6);
  const maxCtx = effectiveConfig?.resources.num_ctx ?? 16384;

  const handleSend = async () => {
    if ((!prompt.trim() && attachedImages.length === 0) || isStreaming) return;
    let text = prompt;
    // Expand @terminal and @git mentions inline before sending
    if (text.includes("@terminal")) {
      try {
        const snap = await api.readPtyOutput(null, 100);
        text = text.replace(
          /@terminal\b/g,
          `\n\n### Active Terminal Output (${snap.shell})\n\`\`\`\n${snap.output}\n\`\`\`\n`
        );
      } catch {
        // leave literal if no terminal is active
      }
    }
    if (text.includes("@git") && activeProject) {
      try {
        const [st, df] = await Promise.all([
          api.getWorkspaceGitStatus(),
          api.getWorkspaceGitDiff(),
        ]);
        text = text.replace(
          /@git\b/g,
          `\n\n### Git Status (branch: ${st.branch})\nModified: ${st.modified.join(", ") || "none"}\nUntracked: ${st.untracked.join(", ") || "none"}\n\`\`\`diff\n${(df.diff || "").slice(0, 4000)}\n\`\`\`\n`
        );
      } catch {
        // ignore
      }
    }
    setPrompt("");
    void sendPrompt(text);
  };

  const handleSlashAction = (cmd: string) => {
    setPrompt("");
    switch (cmd) {
      case "/auto":
      case "/agent":
      case "/plan":
      case "/ask":
      case "/debug":
      case "/review":
        void updateActiveConversationMeta({ mode: cmd.slice(1) as AgentMode });
        break;
      case "/swarm":
        setLayoutMode("ide");
        setActiveCenterTab("swarm");
        break;
      case "/index":
        void indexWorkspaceRag();
        break;
      case "/clear":
        void createNewConversation();
        break;
    }
  };

  const currentMode: AgentMode = activeConversation?.mode ?? "auto";
  const currentPerm: PermissionLevel =
    activeConversation?.permission_level ?? "standard_autonomy";
  const webEnabled = globalSettings?.web_browsing_enabled ?? true;
  const isFullManager = layoutMode === "manager";

  const starterPrompts = activeProject
    ? [
        {
          title: "Analyze Codebase",
          sub: "Map architecture, dependencies & entry points",
          prompt:
            "Analyze this project's architecture, dependencies, and entry points, then summarize how everything fits together.",
        },
        {
          title: "Run Build & Fix Errors",
          sub: "Verify project build and diagnose issues",
          prompt:
            "Run the project build/checks and inspect if there are any compiler or test errors to fix.",
        },
        {
          title: "Review Git Diff",
          sub: "Inspect uncommitted changes for bugs & security",
          prompt:
            "Review the current git status and diff for potential bugs, performance issues, or security concerns.",
        },
        {
          title: "Web Docs Research",
          sub: "Browse online documentation for project crates",
          prompt:
            "Search the web for best practices or latest documentation relevant to this project's main dependencies.",
        },
      ]
    : [
        {
          title: "Browse Web Docs",
          sub: "Search & read technical references online",
          prompt:
            "Search the web for the latest Rust Tauri 2 IPC best practices and summarize the key patterns.",
        },
        {
          title: "Design Architecture Plan",
          sub: "Plan implementation steps before coding",
          prompt:
            "Create a detailed implementation plan for a clean CLI tool in Rust with SQLite persistence and tests.",
        },
      ];

  const completedSteps =
    taskPlan?.steps.filter((s) => s.status === "completed").length ?? 0;

  return (
    <section
      className={`ag-agent-pane ${isFullManager ? "full-manager" : ""}`}
      style={isFullManager ? undefined : { width: paneWidth }}
    >
      {!isFullManager && (
        <div
          className="resize-handle"
          title="Drag to resize Agent pane"
          onMouseDown={() => {
            draggingRef.current = true;
            document.body.style.cursor = "col-resize";
          }}
        />
      )}

      {/* Agent Header */}
      <div className="ag-agent-header">
        <div style={{ display: "flex", alignItems: "center", gap: 7, minWidth: 0 }}>
          <Sparkles size={14} color="var(--purple)" />
          <span
            style={{
              fontWeight: 600,
              fontSize: 12.5,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {activeConversation?.title || "Agent"}
          </span>
          <span
            className={`badge ${
              currentMode === "auto" ? "badge-purple" : "badge-accent"
            }`}
            title={resolvedMode?.reason || "Active agent mode"}
            style={{ fontSize: 10 }}
          >
            {currentMode === "auto" && resolvedMode
              ? `AUTO → ${resolvedMode.resolved_mode.toUpperCase()}`
              : currentMode.toUpperCase()}
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6, flexShrink: 0 }}>
          {effectiveConfig && (
            <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
              {estTokens >= 1000
                ? `${(estTokens / 1000).toFixed(1)}k`
                : estTokens}
              /{Math.round(maxCtx / 1000)}k
            </span>
          )}
          {checkpoints.length > 0 && (
            <button
              className="btn-icon"
              title={`Checkpoints (${checkpoints.length})`}
              onClick={() => setCheckpointsOpen((o) => !o)}
              style={{
                color: checkpointsOpen ? "var(--accent)" : undefined,
              }}
            >
              <History size={13} />
            </button>
          )}
          <button
            className="btn-icon"
            title="Open Agent Swarm"
            onClick={() => {
              setLayoutMode("ide");
              setActiveCenterTab("swarm");
            }}
          >
            <Users size={13} color="var(--purple)" />
          </button>
          <button
            className="btn-icon"
            title="New Agent Task"
            onClick={() => void createNewConversation()}
          >
            <Plus size={14} />
          </button>
        </div>
      </div>

      {/* Checkpoints / Rollback Strip */}
      {checkpointsOpen && checkpoints.length > 0 && (
        <div
          style={{
            padding: "8px 12px",
            borderBottom: "1px solid var(--border-subtle)",
            background: "var(--bg-card)",
            display: "flex",
            flexDirection: "column",
            gap: 6,
            maxHeight: 220,
            overflowY: "auto",
          }}
        >
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ fontSize: 12, fontWeight: 500, color: "var(--text-muted)" }}>
              Checkpoints ({checkpoints.length})
            </span>
            <button
              className="btn-icon"
              style={{ padding: 2 }}
              onClick={() => {
                setCheckpointsOpen(false);
                setPreviewCheckpoint(null);
              }}
            >
              <X size={12} />
            </button>
          </div>
          {checkpoints.map((cp) => (
            <div
              key={cp.id}
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: 6,
                fontSize: 11.5,
                padding: "4px 6px",
                borderRadius: 6,
                background: "var(--bg-root)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              <div style={{ minWidth: 0, flex: 1 }}>
                <div
                  style={{
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  {cp.label}
                </div>
                <div style={{ fontSize: 10, color: "var(--text-muted)" }}>
                  {cp.file_count} file(s) ·{" "}
                  {new Date(cp.created_at).toLocaleTimeString([], {
                    hour: "2-digit",
                    minute: "2-digit",
                  })}
                </div>
              </div>
              <button
                className="btn btn-sm"
                style={{ padding: "2px 6px", fontSize: 10.5 }}
                onClick={() => {
                  void api.getCheckpointDiff(cp.id).then((diff) => {
                    setPreviewCheckpoint({ cp, diff });
                  });
                }}
              >
                Diff
              </button>
              <button
                className="btn btn-sm"
                style={{ padding: "2px 6px", fontSize: 10.5 }}
                onClick={() => {
                  void restoreCheckpointById(cp.id).then(() => {
                    setPreviewCheckpoint(null);
                  });
                }}
              >
                <RotateCcw size={10} /> Restore
              </button>
            </div>
          ))}
          {previewCheckpoint && (
            <div style={{ marginTop: 4 }}>
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  marginBottom: 4,
                  fontSize: 11,
                }}
              >
                <strong>Revert preview: {previewCheckpoint.cp.label}</strong>
                <button
                  className="btn-icon"
                  style={{ padding: 2 }}
                  onClick={() => setPreviewCheckpoint(null)}
                >
                  <X size={11} />
                </button>
              </div>
              <DiffViewer
                diff={previewCheckpoint.diff || "(No differences from checkpoint)"}
              />
            </div>
          )}
        </div>
      )}

      {/* Antigravity Task Plan Strip */}
      {taskPlan && (
        <div className="ag-plan-strip">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              cursor: "pointer",
            }}
            onClick={() => {
              setLayoutMode("ide");
              setActiveCenterTab("plan");
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
              <ListChecks size={13} color="var(--accent)" />
              <span
                style={{
                  fontSize: 12,
                  fontWeight: 500,
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {taskPlan.title}
              </span>
            </div>
            <span className="badge badge-accent" style={{ fontSize: 10 }}>
              {completedSteps}/{taskPlan.steps.length}
            </span>
          </div>
        </div>
      )}

      {/* Agent Stream / Conversation Feed */}
      <div ref={scrollRef} className="messages-scroll">
        {messages.length === 0 && !isStreaming && (
          <div
            style={{
              margin: "auto 0",
              padding: "18px 8px",
              display: "flex",
              flexDirection: "column",
              gap: 10,
              textAlign: "center",
            }}
          >
            <div style={{ fontSize: 16, fontWeight: 600, letterSpacing: "-0.015em" }}>
              What should we build next?
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              Local Ollama autonomous agent with Auto Mode routing, Swarm orchestration, MCP plugins & web browsing.
            </div>
            <div className="starter-grid">
              {starterPrompts.map((item) => (
                <button
                  key={item.title}
                  type="button"
                  className="starter-chip"
                  onClick={() => setPrompt(item.prompt)}
                >
                  <span style={{ fontWeight: 600, fontSize: 12, color: "var(--text-primary)" }}>
                    {item.title}
                  </span>
                  <span style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                    {item.sub}
                  </span>
                </button>
              ))}
            </div>
          </div>
        )}

        {groupedMessages.map((item) => {
          if (item.kind === "tool_group") {
            return (
              <ToolGroupTimeline
                key={item.id}
                tools={item.tools}
                onOpenFile={(p) => {
                  setLayoutMode("ide");
                  void openFilePreview(p);
                }}
              />
            );
          }
          const m = item.msg;
          return (
            <div key={m.id} className={`message-card ${m.role}`}>
              <div className="message-role">
                <span>{m.role === "user" ? "You" : "FI Agent"}</span>
                <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
                  {new Date(m.created_at).toLocaleTimeString([], {
                    hour: "2-digit",
                    minute: "2-digit",
                  })}
                </span>
              </div>
              {m.thinking && (
                <details className="thinking-box">
                  <summary style={{ cursor: "pointer", fontWeight: 500 }}>
                    Thought Process ({m.thinking.length} chars)
                  </summary>
                  <div style={{ marginTop: 6, whiteSpace: "pre-wrap" }}>
                    {m.thinking}
                  </div>
                </details>
              )}
              {m.role === "user" ? (
                <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                  {parseMessageImages(m.attachments_json).length > 0 && (
                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      {parseMessageImages(m.attachments_json).map((src, i) => (
                        <img
                          key={i}
                          src={src}
                          alt="Attached"
                          style={{
                            maxWidth: 180,
                            maxHeight: 140,
                            borderRadius: 8,
                            border: "1px solid var(--border-subtle)",
                            objectFit: "cover",
                          }}
                        />
                      ))}
                    </div>
                  )}
                  <div style={{ whiteSpace: "pre-wrap", fontSize: 13 }}>
                    {m.content}
                  </div>
                </div>
              ) : (
                <MarkdownRenderer content={m.content || "(Tool call step)"} />
              )}
            </div>
          );
        })}

        {isStreaming && (
          <div className="message-card assistant">
            <div className="message-role">
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <span className="status-dot pulsing" />
                <span>{agentStatus?.state || "thinking"}</span>
                {resolvedMode && currentMode === "auto" && (
                  <span className="badge badge-purple" title={resolvedMode.reason}>
                    <Sparkles size={10} /> {resolvedMode.resolved_mode.toUpperCase()}
                  </span>
                )}
              </span>
              {agentStatus?.detail && (
                <span
                  style={{
                    fontSize: 10.5,
                    color: "var(--text-muted)",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                    maxWidth: 200,
                  }}
                >
                  {agentStatus.detail}
                </span>
              )}
            </div>

            {streamingThinking && (
              <div className="thinking-box">
                <div style={{ fontWeight: 500, marginBottom: 4 }}>Thinking...</div>
                <div style={{ whiteSpace: "pre-wrap" }}>{streamingThinking}</div>
              </div>
            )}

            {streamingContent ? (
              <MarkdownRenderer content={streamingContent} />
            ) : (
              <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
                Generating response...
              </div>
            )}

            {liveToolEvents.length > 0 && (
              <div
                style={{
                  marginTop: 8,
                  display: "flex",
                  flexDirection: "column",
                  gap: 5,
                }}
              >
                {liveToolEvents.map((t) => (
                  <div
                    key={t.tool_call_id}
                    style={{
                      padding: "6px 9px",
                      borderRadius: 7,
                      background: "var(--bg-root)",
                      border: "1px solid var(--border-subtle)",
                      display: "flex",
                      flexDirection: "column",
                      gap: 5,
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                      }}
                    >
                      <code style={{ fontSize: 11.5 }}>{t.tool_name}</code>
                      <span
                        className={`badge ${
                          t.status === "succeeded"
                            ? "badge-success"
                            : t.status === "failed" || t.status === "denied"
                            ? "badge-danger"
                            : "badge-accent"
                        }`}
                      >
                        {t.status}
                      </span>
                    </div>
                    {t.diff_preview && <DiffViewer diff={t.diff_preview} />}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {lastError && (
          <div
            className="message-card"
            style={{
              borderColor: "rgba(248, 113, 113, 0.4)",
              background: "var(--danger-muted)",
              color: "#fca5a5",
              display: "flex",
              alignItems: "center",
              gap: 8,
              fontSize: 12,
            }}
          >
            <AlertCircle size={15} />
            <span>{lastError}</span>
          </div>
        )}
      </div>

      {/* Antigravity Floating Composer Card */}
      <div
        className="composer-wrap"
        onDragOver={(e) => {
          e.preventDefault();
          if (!dragActive) setDragActive(true);
        }}
        onDragLeave={() => setDragActive(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragActive(false);
          if (e.dataTransfer.files?.length) {
            ingestImageFiles(e.dataTransfer.files);
          }
        }}
      >
        <div className="composer-inner">
          <ComposerAutocomplete
            input={prompt}
            fileTree={fileTree}
            hasWorkspace={Boolean(activeProject)}
            onSelect={(nextInput, attachFile) => {
              setPrompt(nextInput);
              if (attachFile) addAttachedFile(attachFile);
            }}
            onSlashAction={handleSlashAction}
          />

          {attachedImages.length > 0 && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                {attachedImages.map((img) => (
                  <div
                    key={img.id}
                    style={{
                      position: "relative",
                      width: 60,
                      height: 60,
                      borderRadius: 8,
                      overflow: "hidden",
                      border: "1px solid var(--border-subtle)",
                    }}
                  >
                    <img
                      src={img.dataUrl}
                      alt={img.name}
                      style={{ width: "100%", height: "100%", objectFit: "cover" }}
                    />
                    <button
                      type="button"
                      className="btn-icon"
                      onClick={() => removeAttachedImage(img.id)}
                      style={{
                        position: "absolute",
                        top: 2,
                        right: 2,
                        background: "rgba(0,0,0,0.7)",
                        color: "#fff",
                        borderRadius: 999,
                        padding: 2,
                      }}
                    >
                      <X size={10} />
                    </button>
                  </div>
                ))}
              </div>
              {selectedModel && !modelSupportsVision && (
                <div style={{ fontSize: 11, color: "var(--warning, #fbbf24)" }}>
                  ⚠ <strong>{selectedModel}</strong> does not advertise vision support. Switch to a vision model (e.g. <code>qwen3.5:4b</code>) to analyze images.
                </div>
              )}
            </div>
          )}

          {attachedFiles.length > 0 && (
            <div style={{ display: "flex", gap: 5, flexWrap: "wrap" }}>
              {attachedFiles.map((f) => (
                <span key={f} className="badge badge-accent">
                  @{f}
                  <button
                    className="btn-icon"
                    style={{ padding: 0 }}
                    onClick={() => removeAttachedFile(f)}
                  >
                    <X size={11} />
                  </button>
                </span>
              ))}
            </div>
          )}

          {attachInputOpen && (
            <div style={{ display: "flex", gap: 6 }}>
              <input
                className="input"
                style={{ flex: 1, fontSize: 12 }}
                placeholder="Relative workspace file path..."
                value={attachPath}
                onChange={(e) => setAttachPath(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && attachPath.trim()) {
                    addAttachedFile(attachPath.trim());
                    setAttachPath("");
                    setAttachInputOpen(false);
                  }
                }}
              />
              <button
                className="btn btn-sm"
                onClick={() => {
                  if (attachPath.trim()) addAttachedFile(attachPath.trim());
                  setAttachPath("");
                  setAttachInputOpen(false);
                }}
              >
                Attach
              </button>
            </div>
          )}

          <div
            className="composer-box"
            style={
              dragActive
                ? { borderColor: "var(--accent)", boxShadow: "0 0 0 2px rgba(76,139,245,0.25)" }
                : undefined
            }
          >
            <input
              ref={fileInputRef}
              type="file"
              accept="image/*"
              multiple
              style={{ display: "none" }}
              onChange={(e) => {
                if (e.target.files?.length) {
                  ingestImageFiles(e.target.files);
                  e.target.value = "";
                }
              }}
            />
            <textarea
              className="composer-textarea"
              placeholder="Ask, @ for context, / for commands"
              value={prompt}
              onChange={(e) => setPrompt(e.target.value)}
              onPaste={(e) => {
                const items = e.clipboardData?.files;
                if (items && items.length > 0) {
                  const hasImg = Array.from(items).some((f) =>
                    f.type.startsWith("image/")
                  );
                  if (hasImg) {
                    ingestImageFiles(items);
                  }
                }
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  void handleSend();
                }
              }}
            />

            <div className="composer-toolbar">
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 5,
                  flexWrap: "wrap",
                }}
              >
                <button
                  type="button"
                  className="btn-icon"
                  onClick={() => setAttachInputOpen((o) => !o)}
                  title="Attach workspace file (@)"
                >
                  <Paperclip size={13} />
                </button>
                <button
                  type="button"
                  className="btn-icon"
                  onClick={() => fileInputRef.current?.click()}
                  title="Attach image (Vision)"
                >
                  <ImagePlus size={13} />
                </button>

                <select
                  className="ag-pill-select"
                  value={currentMode}
                  onChange={(e) =>
                    void updateActiveConversationMeta({
                      mode: e.target.value as AgentMode,
                    })
                  }
                  title="Agent Mode"
                >
                  <option value="auto">Auto</option>
                  <option value="agent">Agent</option>
                  <option value="plan">Plan</option>
                  <option value="ask">Ask</option>
                  <option value="debug">Debug</option>
                  <option value="review">Review</option>
                </select>

                <ModelSelector />

                <div style={{ display: "inline-flex", alignItems: "center", gap: 3 }}>
                  <Shield size={11} color="var(--text-muted)" />
                  <select
                    className="ag-pill-select"
                    value={currentPerm}
                    onChange={(e) =>
                      void updateActiveConversationMeta({
                        permission_level: e.target.value as PermissionLevel,
                      })
                    }
                    title="Permission Policy"
                  >
                    <option value="ask_before_actions">Ask</option>
                    <option value="standard_autonomy">Standard</option>
                    <option value="full_workspace_autonomy">Full</option>
                  </select>
                </div>

                <button
                  type="button"
                  className="btn-icon"
                  onClick={() => void toggleWebBrowsing()}
                  title={webEnabled ? "Web Browsing On" : "Web Browsing Off"}
                  style={{
                    color: webEnabled ? "var(--purple)" : "var(--text-muted)",
                  }}
                >
                  <Globe size={13} />
                </button>

                <QuickSettingsPopover />
              </div>

              <div>
                {isStreaming ? (
                  <button
                    type="button"
                    className="btn btn-danger btn-sm"
                    style={{ borderRadius: 999, padding: "5px 10px" }}
                    onClick={() => void cancelActiveRun()}
                    title="Stop Agent"
                  >
                    <Square size={11} /> Stop
                  </button>
                ) : (
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    style={{
                      borderRadius: 999,
                      width: 28,
                      height: 28,
                      padding: 0,
                    }}
                    disabled={!prompt.trim() && attachedImages.length === 0}
                    onClick={() => void handleSend()}
                    title="Send prompt (Enter)"
                  >
                    <ArrowUp size={14} />
                  </button>
                )}
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
