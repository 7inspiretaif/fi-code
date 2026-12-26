import { useEffect, useMemo, useState } from "react";
import {
  Braces,
  FileCode2,
  GitBranch,
  Slash,
  Terminal,
} from "lucide-react";
import { api } from "../services/api";
import type { FileNode, WorkspaceSymbolItem } from "../types";

export interface AutocompleteItem {
  id: string;
  label: string;
  detail: string;
  insertText: string;
  kind: "file" | "symbol" | "terminal" | "git" | "slash";
  action?: () => void;
}

function flattenFiles(nodes: FileNode[], out: string[] = []): string[] {
  for (const n of nodes) {
    if (n.is_dir && n.children) {
      flattenFiles(n.children, out);
    } else if (!n.is_dir) {
      out.push(n.path);
    }
  }
  return out;
}

export const SLASH_COMMANDS: { cmd: string; desc: string }[] = [
  { cmd: "/auto", desc: "Switch to Auto mode (routes best workflow)" },
  { cmd: "/agent", desc: "Switch to autonomous Agent mode" },
  { cmd: "/plan", desc: "Switch to Plan mode (read-only planning)" },
  { cmd: "/ask", desc: "Switch to Ask mode (Q&A only)" },
  { cmd: "/debug", desc: "Switch to Debug mode (diagnose & fix)" },
  { cmd: "/review", desc: "Switch to Review mode (code & diff review)" },
  { cmd: "/swarm", desc: "Open Agent Swarm workbench tab" },
  { cmd: "/index", desc: "Index workspace for local RAG semantic search" },
  { cmd: "/clear", desc: "Start a new conversation" },
];

export function ComposerAutocomplete({
  input,
  fileTree,
  hasWorkspace,
  onSelect,
  onSlashAction,
}: {
  input: string;
  fileTree: FileNode[];
  hasWorkspace: boolean;
  onSelect: (replacementInput: string, attachFile?: string) => void;
  onSlashAction: (cmd: string) => void;
}) {
  const [symbols, setSymbols] = useState<WorkspaceSymbolItem[]>([]);
  const [selectedIndex, setSelectedIndex] = useState(0);

  // Detect active trigger token at the end of the prompt
  const trigger = useMemo(() => {
    const trimmedStart = input.trimStart();
    if (trimmedStart.startsWith("/") && !trimmedStart.includes(" ")) {
      return { type: "slash" as const, query: trimmedStart.slice(1).toLowerCase(), startIdx: input.indexOf("/") };
    }
    const atMatch = input.match(/(?:^|\s)(@[^\s]*)$/);
    if (atMatch) {
      const token = atMatch[1];
      return {
        type: "at" as const,
        query: token.slice(1).toLowerCase(),
        startIdx: input.length - token.length,
      };
    }
    return null;
  }, [input]);

  // Fetch workspace symbols lazily when user types `@symbol`
  useEffect(() => {
    if (!trigger || trigger.type !== "at" || !hasWorkspace) return;
    if (!trigger.query.startsWith("symbol")) return;
    const symQuery = trigger.query.replace(/^symbol:?/, "");
    let cancelled = false;
    void api
      .listWorkspaceSymbols(symQuery || undefined)
      .then((res) => {
        if (!cancelled) setSymbols(res);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [trigger?.type, trigger?.query, hasWorkspace]);

  const items = useMemo<AutocompleteItem[]>(() => {
    if (!trigger) return [];
    if (trigger.type === "slash") {
      return SLASH_COMMANDS.filter(
        (c) =>
          !trigger.query ||
          c.cmd.slice(1).toLowerCase().includes(trigger.query) ||
          c.desc.toLowerCase().includes(trigger.query)
      ).map((c) => ({
        id: c.cmd,
        label: c.cmd,
        detail: c.desc,
        insertText: "",
        kind: "slash",
        action: () => onSlashAction(c.cmd),
      }));
    }

    const q = trigger.query;
    const out: AutocompleteItem[] = [];

    if ("terminal".includes(q) || q === "") {
      out.push({
        id: "@terminal",
        label: "@terminal",
        detail: "Insert recent active PTY terminal output",
        insertText: "@terminal",
        kind: "terminal",
      });
    }
    if ("git".includes(q) || q === "") {
      out.push({
        id: "@git",
        label: "@git",
        detail: "Insert current git status & diff summary",
        insertText: "@git",
        kind: "git",
      });
    }

    if (q.startsWith("symbol")) {
      for (const s of symbols.slice(0, 12)) {
        out.push({
          id: `sym-${s.file}:${s.line}:${s.name}`,
          label: `@symbol:${s.name}`,
          detail: `${s.kind} · ${s.file}:${s.line}`,
          insertText: `\`${s.name}\` (${s.file}:${s.line}) `,
          kind: "symbol",
        });
      }
      return out;
    }

    const fileQuery = q.startsWith("file:") ? q.slice(5) : q;
    const allFiles = flattenFiles(fileTree);
    const matchingFiles = allFiles
      .filter((p) => !fileQuery || p.toLowerCase().includes(fileQuery))
      .slice(0, 10);

    for (const f of matchingFiles) {
      out.push({
        id: `file-${f}`,
        label: `@file:${f}`,
        detail: "Attach file context",
        insertText: `@file:${f} `,
        kind: "file",
      });
    }

    return out;
  }, [trigger, fileTree, symbols, onSlashAction]);

  useEffect(() => {
    setSelectedIndex(0);
  }, [trigger?.type, trigger?.query]);

  if (!trigger || items.length === 0) return null;

  const applyItem = (item: AutocompleteItem) => {
    if (item.kind === "slash" && item.action) {
      item.action();
      return;
    }
    const prefix = input.slice(0, trigger.startIdx);
    if (item.kind === "file") {
      const path = item.label.replace(/^@file:/, "");
      onSelect(prefix, path);
    } else if (item.kind === "terminal") {
      onSelect(prefix + "@terminal ");
    } else if (item.kind === "git") {
      onSelect(prefix + "@git ");
    } else {
      onSelect(prefix + item.insertText);
    }
  };

  return (
    <div
      style={{
        background: "var(--bg-elevated, #151923)",
        border: "1px solid var(--border-subtle)",
        borderRadius: 10,
        padding: 4,
        maxHeight: 220,
        overflowY: "auto",
        boxShadow: "0 10px 30px rgba(0, 0, 0, 0.45)",
        display: "flex",
        flexDirection: "column",
        gap: 2,
      }}
    >
      {items.map((item, idx) => {
        const active = idx === selectedIndex;
        return (
          <button
            key={item.id}
            type="button"
            onMouseEnter={() => setSelectedIndex(idx)}
            onMouseDown={(e) => {
              e.preventDefault();
              applyItem(item);
            }}
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              padding: "6px 9px",
              borderRadius: 7,
              border: "none",
              textAlign: "left",
              cursor: "pointer",
              background: active ? "rgba(76, 139, 245, 0.16)" : "transparent",
              color: "var(--text-primary)",
              fontSize: 12,
            }}
          >
            <span style={{ display: "inline-flex", alignItems: "center", gap: 7, minWidth: 0 }}>
              {item.kind === "file" && <FileCode2 size={13} color="var(--accent)" />}
              {item.kind === "symbol" && <Braces size={13} color="var(--purple)" />}
              {item.kind === "terminal" && <Terminal size={13} color="var(--success)" />}
              {item.kind === "git" && <GitBranch size={13} color="var(--warning)" />}
              {item.kind === "slash" && <Slash size={12} color="var(--accent)" />}
              <code style={{ fontSize: 12, overflow: "hidden", textOverflow: "ellipsis" }}>
                {item.label}
              </code>
            </span>
            <span
              style={{
                fontSize: 11,
                color: "var(--text-muted)",
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
              }}
            >
              {item.detail}
            </span>
          </button>
        );
      })}
    </div>
  );
}
