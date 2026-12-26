import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  FolderOpen,
  GitBranch,
  LayoutGrid,
  MessageSquare,
  PanelBottom,
  PanelLeft,
  PanelRight,
  RefreshCw,
  Search,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";

export function Titlebar() {
  const activePage = useAppStore((s) => s.activePage);
  const setActivePage = useAppStore((s) => s.setActivePage);
  const layoutMode = useAppStore((s) => s.layoutMode);
  const setLayoutMode = useAppStore((s) => s.setLayoutMode);
  const leftSidebarOpen = useAppStore((s) => s.leftSidebarOpen);
  const setLeftSidebarOpen = useAppStore((s) => s.setLeftSidebarOpen);
  const bottomPanelOpen = useAppStore((s) => s.bottomPanelOpen);
  const setBottomPanelOpen = useAppStore((s) => s.setBottomPanelOpen);
  const agentPaneOpen = useAppStore((s) => s.agentPaneOpen);
  const setAgentPaneOpen = useAppStore((s) => s.setAgentPaneOpen);
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);

  const activeProject = useAppStore((s) => s.activeProject);
  const gitStatus = useAppStore((s) => s.gitStatus);
  const connection = useAppStore((s) => s.connection);
  const openWorkspacePath = useAppStore((s) => s.openWorkspacePath);
  const refreshConnectionAndModels = useAppStore(
    (s) => s.refreshConnectionAndModels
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

  return (
    <header className="ag-titlebar">
      <div className="ag-titlebar-left">
        <div
          className="ag-logo"
          style={{ cursor: "pointer" }}
          onClick={() => setActivePage("chat")}
        >
          <svg
            width="24"
            height="24"
            viewBox="0 0 256 256"
            fill="none"
            aria-hidden="true"
            style={{ flexShrink: 0 }}
          >
            <rect
              x="8"
              y="8"
              width="240"
              height="240"
              rx="52"
              fill="#111113"
              stroke="rgba(237,237,237,0.16)"
              strokeWidth="8"
            />
            <path d="M68 68H156V96H98V118H144V146H98V188H68V68Z" fill="#EDEDED" />
            <rect x="166" y="68" width="28" height="120" rx="4" fill="#5E97F6" />
          </svg>
          <span>FI Code</span>
        </div>

        <button
          type="button"
          className="btn btn-sm"
          style={{
            padding: "3px 9px",
            borderColor: "var(--border-subtle)",
            background: "var(--bg-root)",
          }}
          onClick={() => void pickFolder()}
          title={activeProject?.root_path || "Open workspace folder"}
        >
          <FolderOpen size={14} strokeWidth={1.5} />
          <span
            style={{
              maxWidth: 140,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {activeProject ? activeProject.name : "Open Folder"}
          </span>
        </button>

        {gitStatus?.branch && (
          <span className="badge" style={{ fontFamily: "var(--font-mono)", fontSize: 10.5 }}>
            <GitBranch size={10} color="var(--accent)" />
            {gitStatus.branch.split("...")[0]}
          </span>
        )}
      </div>

      {/* Centered Command / Search Bar */}
      <button
        type="button"
        className="ag-command-bar"
        onClick={() => setCommandPaletteOpen(true)}
        title="Quick Switcher & Commands (Ctrl+K)"
      >
        <span style={{ display: "flex", alignItems: "center", gap: 7 }}>
          <Search size={12} />
          <span>Search</span>
        </span>
        <span className="kbd">Ctrl+K</span>
      </button>

      <div className="ag-titlebar-right">
        {/* Antigravity Editor vs Agent Manager Toggle */}
        <div className="ag-segmented" title="Switch between IDE Split View and Agent Manager View">
          <button
            type="button"
            className={`ag-seg-btn ${
              activePage === "chat" && layoutMode === "ide" ? "active" : ""
            }`}
            onClick={() => {
              setActivePage("chat");
              setLayoutMode("ide");
            }}
          >
            <LayoutGrid size={12} />
            <span>Editor</span>
          </button>
          <button
            type="button"
            className={`ag-seg-btn ${
              activePage === "chat" && layoutMode === "manager" ? "active" : ""
            }`}
            onClick={() => {
              setActivePage("chat");
              setLayoutMode("manager");
              setAgentPaneOpen(true);
            }}
          >
            <MessageSquare size={14} strokeWidth={1.5} />
            <span>Agent</span>
          </button>
        </div>

        {/* Pane Visibility Toggles */}
        {activePage === "chat" && (
          <div style={{ display: "flex", alignItems: "center", gap: 2 }}>
            <button
              className="btn-icon"
              onClick={() => setLeftSidebarOpen(!leftSidebarOpen)}
              title="Toggle Left Sidebar"
              style={{
                color: leftSidebarOpen ? "var(--text-primary)" : "var(--text-muted)",
              }}
            >
              <PanelLeft size={14} />
            </button>
            {layoutMode === "ide" && (
              <>
                <button
                  className="btn-icon"
                  onClick={() => setBottomPanelOpen(!bottomPanelOpen)}
                  title="Toggle Bottom Panel (Terminal / Logs / Web / Git)"
                  style={{
                    color: bottomPanelOpen ? "var(--text-primary)" : "var(--text-muted)",
                  }}
                >
                  <PanelBottom size={14} />
                </button>
                <button
                  className="btn-icon"
                  onClick={() => setAgentPaneOpen(!agentPaneOpen)}
                  title="Toggle Agent Side Pane"
                  style={{
                    color: agentPaneOpen ? "var(--accent)" : "var(--text-muted)",
                  }}
                >
                  <PanelRight size={14} />
                </button>
              </>
            )}
          </div>
        )}

        {/* Ollama Status Pill */}
        <button
          type="button"
          className="badge"
          style={{ cursor: "pointer", padding: "3px 9px" }}
          onClick={() => void refreshConnectionAndModels()}
          title="Click to reconnect / refresh Ollama status"
        >
          <span
            className={`status-dot ${connection?.connected ? "online" : "offline"}`}
          />
          <span>
            {connection?.connected
              ? `Ollama · ${connection.model_count}`
              : "Ollama Offline"}
          </span>
          <RefreshCw size={10} />
        </button>
      </div>
    </header>
  );
}
