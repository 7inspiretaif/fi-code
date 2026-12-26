import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Terminal as XTerm } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import {
  Plus,
  Sparkles,
  Terminal as TerminalIcon,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../services/api";
import { useAppStore } from "../stores/useAppStore";
import type { PtyExitEvent, PtyOutputEvent, ShellOption } from "../types";

interface TermTab {
  id: string;
  label: string;
  shellId: string;
  exited: boolean;
}

export function PtyTerminalPanel() {
  const sendTerminalToAgent = useAppStore((s) => s.sendTerminalToAgent);
  const activeProject = useAppStore((s) => s.activeProject);

  const [shells, setShells] = useState<ShellOption[]>([]);
  const [selectedShellId, setSelectedShellId] = useState<string>("");
  const [tabs, setTabs] = useState<TermTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const containerRef = useRef<HTMLDivElement>(null);
  const xtermsRef = useRef<
    Map<string, { term: XTerm; fit: FitAddon; el: HTMLDivElement }>
  >(new Map());
  const spawnedOnceRef = useRef(false);

  const createTab = async (shellIdOverride?: string) => {
    setErrorMsg(null);
    const sid = `pty-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    const chosenId = shellIdOverride || selectedShellId || shells[0]?.id;
    const shellObj = shells.find((s) => s.id === chosenId) || shells[0];

    const host = containerRef.current;
    if (!host) return;

    const el = document.createElement("div");
    el.style.width = "100%";
    el.style.height = "100%";
    el.style.display = "none";
    host.appendChild(el);

    const term = new XTerm({
      cursorBlink: true,
      fontSize: 12.5,
      fontFamily:
        '"JetBrains Mono", "Cascadia Code", "Fira Code", Consolas, monospace',
      theme: {
        background: "#0b0d12",
        foreground: "#e8ecf4",
        cursor: "#4c8bf5",
        selectionBackground: "rgba(76, 139, 245, 0.3)",
        black: "#181c24",
        red: "#f87171",
        green: "#34d399",
        yellow: "#fbbf24",
        blue: "#60a5fa",
        magenta: "#c084fc",
        cyan: "#22d3ee",
        white: "#e2e8f0",
      },
      allowProposedApi: true,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(el);

    // Copy on Ctrl+C if selection exists, Paste on Ctrl+V
    term.attachCustomKeyEventHandler((ev) => {
      if (ev.type === "keydown" && (ev.ctrlKey || ev.metaKey)) {
        if (ev.key.toLowerCase() === "c" && term.hasSelection()) {
          void navigator.clipboard.writeText(term.getSelection());
          term.clearSelection();
          return false;
        }
        if (ev.key.toLowerCase() === "v") {
          void navigator.clipboard.readText().then((txt) => {
            if (txt) void api.writePtySession(sid, txt);
          });
          return false;
        }
      }
      return true;
    });

    term.onData((data) => {
      void api.writePtySession(sid, data);
    });

    xtermsRef.current.set(sid, { term, fit, el });

    const newTab: TermTab = {
      id: sid,
      label: shellObj?.label || "Shell",
      shellId: chosenId || "",
      exited: false,
    };

    setTabs((prev) => [...prev, newTab]);
    setActiveTabId(sid);

    // Show & fit before spawning so backend gets accurate cols/rows
    el.style.display = "block";
    fit.fit();

    try {
      const info = await api.spawnPtySession({
        sessionId: sid,
        shellId: chosenId || null,
        cols: term.cols || 100,
        rows: term.rows || 24,
      });
      setTabs((prev) =>
        prev.map((t) => (t.id === sid ? { ...t, label: info.shell_label } : t))
      );
    } catch (e) {
      setErrorMsg(String(e));
      term.writeln(`\r\n\x1b[31mFailed to start shell: ${String(e)}\x1b[0m`);
    }
  };

  // Load available shells and auto-open first tab
  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;
    void api.listAvailableShells().then((list) => {
      if (cancelled) return;
      setShells(list);
      if (list.length > 0) {
        setSelectedShellId(list[0].id);
        if (!spawnedOnceRef.current) {
          spawnedOnceRef.current = true;
          timer = setTimeout(() => {
            if (!cancelled) void createTab(list[0].id);
          }, 30);
        }
      }
    });
    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
  }, []);

  // Subscribe to PTY output & exit events
  useEffect(() => {
    let disposed = false;
    let unlistenOut: (() => void) | null = null;
    let unlistenExit: (() => void) | null = null;

    void listen<PtyOutputEvent>("pty_output", (ev) => {
      const entry = xtermsRef.current.get(ev.payload.session_id);
      if (entry) {
        entry.term.write(ev.payload.data);
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenOut = fn;
      }
    });

    void listen<PtyExitEvent>("pty_exit", (ev) => {
      const entry = xtermsRef.current.get(ev.payload.session_id);
      if (entry) {
        entry.term.writeln("\r\n\x1b[90m[Process exited]\x1b[0m");
      }
      setTabs((prev) =>
        prev.map((t) =>
          t.id === ev.payload.session_id ? { ...t, exited: true } : t
        )
      );
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenExit = fn;
      }
    });

    return () => {
      disposed = true;
      unlistenOut?.();
      unlistenExit?.();
    };
  }, []);

  // Toggle visible DOM element and fit on active tab switch
  useEffect(() => {
    if (!activeTabId) return;
    void api.setActivePtySession(activeTabId).catch(() => {});
    for (const [id, entry] of xtermsRef.current.entries()) {
      entry.el.style.display = id === activeTabId ? "block" : "none";
      if (id === activeTabId) {
        setTimeout(() => {
          entry.fit.fit();
          entry.term.focus();
          void api
            .resizePtySession(id, entry.term.cols, entry.term.rows)
            .catch(() => {});
        }, 15);
      }
    }
  }, [activeTabId]);

  // Auto-resize active PTY when drawer height or window changes (rAF-throttled + deduped IPC)
  useEffect(() => {
    const host = containerRef.current;
    if (!host) return;
    let rafId: number | null = null;
    let lastCols = 0;
    let lastRows = 0;
    const ro = new ResizeObserver(() => {
      if (rafId !== null) return;
      rafId = requestAnimationFrame(() => {
        rafId = null;
        if (!activeTabId) return;
        const entry = xtermsRef.current.get(activeTabId);
        if (!entry) return;
        entry.fit.fit();
        const cols = entry.term.cols;
        const rows = entry.term.rows;
        if (cols === lastCols && rows === lastRows) return;
        lastCols = cols;
        lastRows = rows;
        void api.resizePtySession(activeTabId, cols, rows).catch(() => {});
      });
    });
    ro.observe(host);
    return () => {
      if (rafId !== null) cancelAnimationFrame(rafId);
      ro.disconnect();
    };
  }, [activeTabId]);

  // Cleanup PTYs on unmount
  useEffect(() => {
    return () => {
      for (const [id, entry] of xtermsRef.current.entries()) {
        void api.closePtySession(id).catch(() => {});
        entry.term.dispose();
        entry.el.remove();
      }
      xtermsRef.current.clear();
    };
  }, []);

  const closeTab = async (sid: string) => {
    await api.closePtySession(sid).catch(() => {});
    const entry = xtermsRef.current.get(sid);
    if (entry) {
      entry.term.dispose();
      entry.el.remove();
      xtermsRef.current.delete(sid);
    }
    setTabs((prev) => {
      const next = prev.filter((t) => t.id !== sid);
      if (activeTabId === sid) {
        setActiveTabId(next.length > 0 ? next[next.length - 1].id : null);
      }
      return next;
    });
  };

  const handleAskAgentToFix = async () => {
    if (!activeTabId) return;
    const entry = xtermsRef.current.get(activeTabId);
    const tab = tabs.find((t) => t.id === activeTabId);
    const selection = entry?.term.getSelection().trim();
    if (selection) {
      sendTerminalToAgent(selection, tab?.label);
      return;
    }
    try {
      const res = await api.readPtyOutput(activeTabId, 80);
      if (res.output.trim()) {
        sendTerminalToAgent(res.output, res.shell);
      } else {
        setErrorMsg("Terminal buffer is empty.");
      }
    } catch (e) {
      setErrorMsg(String(e));
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%", gap: 6 }}>
      {/* PTY Toolbar */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 4, flexWrap: "wrap" }}>
          {tabs.map((t, idx) => (
            <div
              key={t.id}
              className={`ag-tab ${t.id === activeTabId ? "active" : ""}`}
              style={{
                height: 26,
                padding: "0 8px",
                border: "1px solid var(--border-subtle)",
                background:
                  t.id === activeTabId ? "var(--bg-root)" : "var(--bg-elevated)",
              }}
              onClick={() => setActiveTabId(t.id)}
            >
              <TerminalIcon size={11} color="var(--accent)" />
              <span style={{ fontSize: 11.5 }}>
                {idx + 1}: {t.label}
                {t.exited ? " (exited)" : ""}
              </span>
              <span
                className="btn-icon"
                style={{ padding: 1 }}
                onClick={(e) => {
                  e.stopPropagation();
                  void closeTab(t.id);
                }}
              >
                <X size={11} />
              </span>
            </div>
          ))}

          <select
            className="ag-pill-select"
            style={{ fontSize: 11, padding: "2px 7px" }}
            value={selectedShellId}
            onChange={(e) => setSelectedShellId(e.target.value)}
            title="Select shell for new terminal tab"
          >
            {shells.map((s) => (
              <option key={s.id} value={s.id}>
                {s.label}
              </option>
            ))}
          </select>

          <button
            className="btn btn-sm"
            style={{ padding: "3px 8px" }}
            onClick={() => void createTab()}
            title="Open new PTY terminal tab"
          >
            <Plus size={12} /> New
          </button>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
          {activeProject && (
            <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
              cwd: {activeProject.name}
            </span>
          )}
          <button
            className="btn btn-sm"
            style={{
              padding: "3px 8px",
              borderColor: "rgba(157, 123, 247, 0.45)",
              background: "var(--purple-muted)",
              color: "#e9d5ff",
            }}
            disabled={!activeTabId}
            onClick={() => void handleAskAgentToFix()}
            title="Send selected text or last 80 lines of terminal output to Agent"
          >
            <Sparkles size={11} /> Ask Agent to Fix
          </button>
          <button
            className="btn-icon"
            disabled={!activeTabId}
            onClick={() => {
              if (activeTabId) xtermsRef.current.get(activeTabId)?.term.clear();
            }}
            title="Clear terminal viewport"
          >
            <Trash2 size={12} />
          </button>
        </div>
      </div>

      {errorMsg && (
        <div style={{ fontSize: 11.5, color: "#fca5a5" }}>{errorMsg}</div>
      )}

      {/* xterm.js Mount Container */}
      <div
        ref={containerRef}
        style={{
          flex: 1,
          minHeight: 0,
          borderRadius: 8,
          background: "#0b0d12",
          border: "1px solid var(--border-subtle)",
          padding: "6px 8px",
          overflow: "hidden",
        }}
      />
    </div>
  );
}
