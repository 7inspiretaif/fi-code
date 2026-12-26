import { useEffect, useMemo, useState } from "react";
import {
  Cpu,
  Folder,
  Globe,
  MessageSquare,
  PanelRight,
  Plus,
  Puzzle,
  Search,
  Settings,
  Users,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";

interface PaletteItem {
  id: string;
  group: string;
  label: string;
  sub?: string;
  icon: React.ReactNode;
  run: () => void;
}

export function CommandPaletteModal() {
  const open = useAppStore((s) => s.commandPaletteOpen);
  const setOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const setActivePage = useAppStore((s) => s.setActivePage);
  const setLayoutMode = useAppStore((s) => s.setLayoutMode);
  const layoutMode = useAppStore((s) => s.layoutMode);
  const bottomPanelOpen = useAppStore((s) => s.bottomPanelOpen);
  const setBottomPanelOpen = useAppStore((s) => s.setBottomPanelOpen);
  const setBottomPanelTab = useAppStore((s) => s.setBottomPanelTab);
  const setActiveCenterTab = useAppStore((s) => s.setActiveCenterTab);
  const conversations = useAppStore((s) => s.conversations);
  const recentProjects = useAppStore((s) => s.recentProjects);
  const selectConversation = useAppStore((s) => s.selectConversation);
  const openWorkspacePath = useAppStore((s) => s.openWorkspacePath);
  const createNewConversation = useAppStore((s) => s.createNewConversation);
  const toggleWebBrowsing = useAppStore((s) => s.toggleWebBrowsing);
  const globalSettings = useAppStore((s) => s.globalSettings);

  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen(!useAppStore.getState().commandPaletteOpen);
      } else if (e.key === "Escape" && useAppStore.getState().commandPaletteOpen) {
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setOpen]);

  useEffect(() => {
    if (open) {
      setQuery("");
      setSelectedIndex(0);
    }
  }, [open]);

  const items = useMemo<PaletteItem[]>(() => {
    const list: PaletteItem[] = [
      {
        id: "act-new-chat",
        group: "Actions",
        label: "New Conversation",
        sub: "Start a fresh agent session",
        icon: <Plus size={14} color="var(--accent)" />,
        run: () => void createNewConversation(),
      },
      {
        id: "act-swarm",
        group: "Actions",
        label: "Open Agent Swarm Board",
        sub: "Coordinate multi-agent Researcher, Coder & Reviewer workers",
        icon: <Users size={14} color="var(--purple)" />,
        run: () => {
          setActivePage("chat");
          setLayoutMode("ide");
          setActiveCenterTab("swarm");
        },
      },
      {
        id: "act-layout-mode",
        group: "Actions",
        label:
          layoutMode === "ide"
            ? "Switch to Agent Manager View"
            : "Switch to Editor + Agent Split View",
        sub: "Toggle Agent Manager vs Split IDE layout",
        icon: <PanelRight size={14} color="var(--accent)" />,
        run: () => {
          setActivePage("chat");
          setLayoutMode(layoutMode === "ide" ? "manager" : "ide");
        },
      },
      {
        id: "act-toggle-bottom",
        group: "Actions",
        label: bottomPanelOpen
          ? "Hide Bottom Drawer (Terminal / Logs / Web)"
          : "Open Terminal Drawer",
        sub: "Toggle bottom workbench panel",
        icon: <PanelRight size={14} />,
        run: () => {
          setActivePage("chat");
          setLayoutMode("ide");
          if (bottomPanelOpen) {
            setBottomPanelOpen(false);
          } else {
            setBottomPanelTab("terminal");
          }
        },
      },
      {
        id: "act-toggle-web",
        group: "Actions",
        label: globalSettings?.web_browsing_enabled
          ? "Disable AI Web Browsing"
          : "Enable AI Web Browsing",
        sub: "Toggle web_search and fetch_webpage tools",
        icon: <Globe size={14} color="var(--purple)" />,
        run: () => void toggleWebBrowsing(),
      },
      {
        id: "nav-chat",
        group: "Pages",
        label: "Chat Workspace",
        icon: <MessageSquare size={14} />,
        run: () => setActivePage("chat"),
      },
      {
        id: "nav-models",
        group: "Pages",
        label: "Ollama Model Manager",
        icon: <Cpu size={14} />,
        run: () => setActivePage("models"),
      },
      {
        id: "nav-plugins",
        group: "Pages",
        label: "Plugins & MCP Extensions",
        icon: <Puzzle size={14} />,
        run: () => setActivePage("plugins"),
      },
      {
        id: "nav-settings",
        group: "Pages",
        label: "Settings & Profiles",
        icon: <Settings size={14} />,
        run: () => setActivePage("settings"),
      },
    ];

    for (const p of recentProjects) {
      list.push({
        id: `proj-${p.id}`,
        group: "Projects",
        label: p.name,
        sub: p.root_path,
        icon: <Folder size={14} color="#93c5fd" />,
        run: () => {
          setActivePage("chat");
          void openWorkspacePath(p.root_path);
        },
      });
    }

    for (const c of conversations.slice(0, 15)) {
      list.push({
        id: `conv-${c.id}`,
        group: "Conversations",
        label: c.title,
        sub: `${c.mode.toUpperCase()} · ${c.model || "default"}`,
        icon: <MessageSquare size={14} color="var(--text-muted)" />,
        run: () => {
          setActivePage("chat");
          void selectConversation(c.id);
        },
      });
    }

    const q = query.trim().toLowerCase();
    if (!q) return list;
    return list.filter(
      (item) =>
        item.label.toLowerCase().includes(q) ||
        (item.sub && item.sub.toLowerCase().includes(q)) ||
        item.group.toLowerCase().includes(q)
    );
  }, [
    query,
    recentProjects,
    conversations,
    layoutMode,
    bottomPanelOpen,
    globalSettings?.web_browsing_enabled,
    createNewConversation,
    setActivePage,
    setLayoutMode,
    setBottomPanelOpen,
    setBottomPanelTab,
    setActiveCenterTab,
    toggleWebBrowsing,
    openWorkspacePath,
    selectConversation,
  ]);

  if (!open) return null;

  const clampedIdx = Math.min(selectedIndex, Math.max(items.length - 1, 0));

  const execute = (item?: PaletteItem) => {
    if (!item) return;
    setOpen(false);
    item.run();
  };

  return (
    <div
      className="modal-backdrop"
      style={{ alignItems: "flex-start", paddingTop: "11vh" }}
      onClick={() => setOpen(false)}
    >
      <div
        className="modal-card"
        style={{ maxWidth: 560, maxHeight: "68vh" }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          style={{
            padding: "10px 14px",
            borderBottom: "1px solid var(--border-subtle)",
            display: "flex",
            alignItems: "center",
            gap: 10,
          }}
        >
          <Search size={15} color="var(--text-muted)" />
          <input
            autoFocus
            className="input"
            style={{
              border: "none",
              boxShadow: "none",
              background: "transparent",
              padding: "4px 2px",
              flex: 1,
              fontSize: 13.5,
            }}
            placeholder="Jump to page, project, conversation, or action..."
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIndex(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelectedIndex((i) => Math.min(i + 1, items.length - 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelectedIndex((i) => Math.max(i - 1, 0));
              } else if (e.key === "Enter") {
                e.preventDefault();
                execute(items[clampedIdx]);
              }
            }}
          />
          <span className="kbd">ESC</span>
        </div>

        <div style={{ overflowY: "auto", padding: 8, flex: 1 }}>
          {items.length === 0 ? (
            <div
              style={{
                padding: 20,
                textAlign: "center",
                color: "var(--text-muted)",
              }}
            >
              No matching commands or items.
            </div>
          ) : (
            items.map((item, idx) => (
              <div
                key={item.id}
                className={`palette-item ${idx === clampedIdx ? "active" : ""}`}
                onMouseEnter={() => setSelectedIndex(idx)}
                onClick={() => execute(item)}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
                  {item.icon}
                  <div style={{ minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: 13,
                        fontWeight: 500,
                        color: "var(--text-primary)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {item.label}
                    </div>
                    {item.sub && (
                      <div
                        style={{
                          fontSize: 11,
                          color: "var(--text-muted)",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {item.sub}
                      </div>
                    )}
                  </div>
                </div>
                <span className="badge" style={{ fontSize: 10 }}>
                  {item.group}
                </span>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
