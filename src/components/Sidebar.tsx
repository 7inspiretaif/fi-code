import { useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  ChevronDown,
  ChevronRight,
  Cpu,
  FileCode2,
  Files,
  Folder,
  FolderOpen,
  Globe,
  MessageSquare,
  Paperclip,
  Plus,
  Puzzle,
  Settings,
  Trash2,
  Users,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import type { FileNode } from "../types";

function TreeItem({
  node,
  depth,
  activePath,
  onAttach,
  onPreview,
}: {
  node: FileNode;
  depth: number;
  activePath: string | null;
  onAttach: (path: string) => void;
  onPreview: (path: string) => void;
}) {
  const [expanded, setExpanded] = useState(depth < 1);
  const isSelected = activePath === node.path;

  return (
    <div>
      <div
        className={`sidebar-item ${isSelected ? "active" : ""}`}
        style={{ paddingLeft: 6 + depth * 12 }}
        onClick={() => {
          if (node.is_dir) {
            setExpanded((e) => !e);
          } else {
            onPreview(node.path);
          }
        }}
      >
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 5,
            minWidth: 0,
            flex: 1,
          }}
        >
          {node.is_dir ? (
            expanded ? (
              <ChevronDown size={13} color="var(--text-muted)" />
            ) : (
              <ChevronRight size={13} color="var(--text-muted)" />
            )
          ) : (
            <FileCode2 size={13} color="var(--text-muted)" />
          )}
          {node.is_dir && <Folder size={13} color="#7aa7f9" />}
          <span className="sidebar-item-label">{node.name}</span>
        </div>
        {!node.is_dir && (
          <button
            className="btn-icon"
            title="Attach file to Agent prompt"
            onClick={(e) => {
              e.stopPropagation();
              onAttach(node.path);
            }}
          >
            <Paperclip size={11} />
          </button>
        )}
      </div>
      {node.is_dir &&
        expanded &&
        node.children?.map((child) => (
          <TreeItem
            key={child.path}
            node={child}
            depth={depth + 1}
            activePath={activePath}
            onAttach={onAttach}
            onPreview={onPreview}
          />
        ))}
    </div>
  );
}

export function Sidebar() {
  const activePage = useAppStore((s) => s.activePage);
  const setActivePage = useAppStore((s) => s.setActivePage);
  const leftRailTab = useAppStore((s) => s.leftRailTab);
  const setLeftRailTab = useAppStore((s) => s.setLeftRailTab);
  const leftSidebarOpen = useAppStore((s) => s.leftSidebarOpen);
  const setLeftSidebarOpen = useAppStore((s) => s.setLeftSidebarOpen);
  const setActiveCenterTab = useAppStore((s) => s.setActiveCenterTab);
  const activeCenterTab = useAppStore((s) => s.activeCenterTab);
  const setLayoutMode = useAppStore((s) => s.setLayoutMode);

  const activeSwarm = useAppStore((s) => s.activeSwarm);
  const plugins = useAppStore((s) => s.plugins);
  const globalSettings = useAppStore((s) => s.globalSettings);
  const toggleWebBrowsing = useAppStore((s) => s.toggleWebBrowsing);

  const conversations = useAppStore((s) => s.conversations);
  const activeConversation = useAppStore((s) => s.activeConversation);
  const createNewConversation = useAppStore((s) => s.createNewConversation);
  const selectConversation = useAppStore((s) => s.selectConversation);
  const deleteConversation = useAppStore((s) => s.deleteConversation);

  const activeProject = useAppStore((s) => s.activeProject);
  const recentProjects = useAppStore((s) => s.recentProjects);
  const fileTree = useAppStore((s) => s.fileTree);
  const gitStatus = useAppStore((s) => s.gitStatus);
  const openWorkspacePath = useAppStore((s) => s.openWorkspacePath);
  const addAttachedFile = useAppStore((s) => s.addAttachedFile);
  const openFilePreview = useAppStore((s) => s.openFilePreview);

  const [recentOpen, setRecentOpen] = useState(true);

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

  const swarmRunning =
    activeSwarm?.session.status === "running" ||
    activeSwarm?.session.status === "planning" ||
    activeSwarm?.session.status === "paused";
  const enabledPluginCount = plugins.filter((p) => p.effective_enabled).length;
  const webEnabled = globalSettings?.web_browsing_enabled ?? true;
  const activeFilePath = activeCenterTab.startsWith("file:")
    ? activeCenterTab.slice(5)
    : null;

  const toggleRail = (tab: "explorer" | "chats") => {
    if (activePage === "chat" && leftRailTab === tab && leftSidebarOpen) {
      setLeftSidebarOpen(false);
    } else {
      setActivePage("chat");
      setLeftRailTab(tab);
      setLeftSidebarOpen(true);
    }
  };

  return (
    <>
      {/* Far-Left Activity Rail */}
      <nav className="ag-rail" aria-label="Activity Rail">
        <div className="ag-rail-group">
          <button
            className={`ag-rail-btn ${
              activePage === "chat" &&
              leftRailTab === "explorer" &&
              leftSidebarOpen &&
              activeCenterTab !== "swarm"
                ? "active"
                : ""
            }`}
            onClick={() => toggleRail("explorer")}
            title="Workspace Explorer"
          >
            <Files size={17} />
          </button>

          <button
            className={`ag-rail-btn ${
              activePage === "chat" &&
              leftRailTab === "chats" &&
              leftSidebarOpen &&
              activeCenterTab !== "swarm"
                ? "active"
                : ""
            }`}
            onClick={() => toggleRail("chats")}
            title="Agent Conversations"
          >
            <MessageSquare size={17} />
          </button>

          <button
            className={`ag-rail-btn ${
              activePage === "chat" && activeCenterTab === "swarm" ? "active" : ""
            }`}
            onClick={() => {
              if (activePage === "chat" && activeCenterTab === "swarm") {
                setActiveCenterTab("overview");
              } else {
                setActivePage("chat");
                setLayoutMode("ide");
                setActiveCenterTab("swarm");
              }
            }}
            title="Agent Swarm Orchestration"
          >
            <Users size={17} />
            {swarmRunning && <span className="ag-rail-dot" />}
          </button>

          <button
            className={`ag-rail-btn ${activePage === "models" ? "active" : ""}`}
            onClick={() => setActivePage("models")}
            title="Ollama Model Manager"
          >
            <Cpu size={17} />
          </button>

          <button
            className={`ag-rail-btn ${activePage === "plugins" ? "active" : ""}`}
            onClick={() => setActivePage("plugins")}
            title={`Plugins & MCP (${enabledPluginCount} active)`}
          >
            <Puzzle size={17} />
          </button>
        </div>

        <div className="ag-rail-group">
          <button
            className="ag-rail-btn"
            onClick={() => void toggleWebBrowsing()}
            title={webEnabled ? "Web browsing: on" : "Web browsing: off"}
            style={{
              color: webEnabled ? "var(--text-primary)" : "var(--text-muted)",
            }}
          >
            <Globe size={16} strokeWidth={1.5} />
          </button>

          <button
            className={`ag-rail-btn ${activePage === "settings" ? "active" : ""}`}
            onClick={() => setActivePage("settings")}
            title="Settings & Profiles"
          >
            <Settings size={17} />
          </button>
        </div>
      </nav>

      {/* Collapsible Primary Sidebar */}
      {activePage === "chat" && leftSidebarOpen && (
        <aside className="ag-sidebar">
          {leftRailTab === "explorer" ? (
            <>
              <div className="ag-sidebar-header">
                <span>Explorer</span>
                <button
                  className="btn-icon"
                  onClick={() => void pickFolder()}
                  title="Open project folder"
                >
                  <FolderOpen size={13} />
                </button>
              </div>

              <div className="sidebar-scroll">
                {activeProject ? (
                  <div>
                    <div
                      style={{
                        padding: "7px 9px",
                        borderRadius: 7,
                        background: "var(--bg-elevated)",
                        border: "1px solid var(--border-subtle)",
                        marginBottom: 8,
                        display: "flex",
                        flexDirection: "column",
                        gap: 2,
                      }}
                    >
                      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                        <span style={{ fontWeight: 600, fontSize: 12.5 }}>
                          {activeProject.name}
                        </span>
                        {gitStatus && !gitStatus.clean && (
                          <span className="badge badge-warning" style={{ fontSize: 10 }}>
                            {gitStatus.modified.length +
                              gitStatus.added.length +
                              gitStatus.untracked.length}{" "}
                            changed
                          </span>
                        )}
                      </div>
                      <span style={{ fontSize: 10.5, color: "var(--text-muted)" }}>
                        {activeProject.project_type || "Workspace"}
                      </span>
                    </div>

                    {fileTree.map((node) => (
                      <TreeItem
                        key={node.path}
                        node={node}
                        depth={0}
                        activePath={activeFilePath}
                        onAttach={addAttachedFile}
                        onPreview={(p) => void openFilePreview(p)}
                      />
                    ))}
                  </div>
                ) : (
                  <div style={{ padding: 6, display: "flex", flexDirection: "column", gap: 8 }}>
                    <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                      No workspace folder opened yet.
                    </div>
                    <button
                      className="btn btn-primary btn-sm"
                      style={{ width: "100%" }}
                      onClick={() => void pickFolder()}
                    >
                      <FolderOpen size={13} /> Open Folder
                    </button>
                  </div>
                )}

                {recentProjects.length > 0 && (
                  <div>
                    <div
                      className="sidebar-section-title"
                      style={{ cursor: "pointer" }}
                      onClick={() => setRecentOpen((o) => !o)}
                    >
                      <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
                        {recentOpen ? <ChevronDown size={11} /> : <ChevronRight size={11} />}
                        Recent Workspaces
                      </span>
                      <span>{recentProjects.length}</span>
                    </div>
                    {recentOpen &&
                      recentProjects.slice(0, 6).map((p) => (
                        <div
                          key={p.id}
                          className={`sidebar-item ${
                            activeProject?.id === p.id ? "active" : ""
                          }`}
                          onClick={() => void openWorkspacePath(p.root_path)}
                          title={p.root_path}
                        >
                          <Folder size={13} color="var(--text-muted)" />
                          <span className="sidebar-item-label">{p.name}</span>
                        </div>
                      ))}
                  </div>
                )}
              </div>
            </>
          ) : (
            <>
              <div className="ag-sidebar-header">
                <span>Agent Tasks</span>
                <button
                  className="btn btn-primary btn-sm"
                  style={{ padding: "2px 7px", fontSize: 11 }}
                  onClick={() => void createNewConversation()}
                >
                  <Plus size={12} /> New
                </button>
              </div>

              <div className="sidebar-scroll">
                {conversations.length === 0 ? (
                  <div style={{ padding: 8, color: "var(--text-muted)", fontSize: 12 }}>
                    No conversations yet.
                  </div>
                ) : (
                  conversations.map((c) => (
                    <div
                      key={c.id}
                      className={`sidebar-item ${
                        activeConversation?.id === c.id ? "active" : ""
                      }`}
                      onClick={() => {
                        setActivePage("chat");
                        void selectConversation(c.id);
                      }}
                    >
                      <MessageSquare size={12} color="var(--text-muted)" />
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div className="sidebar-item-label">{c.title}</div>
                        <div style={{ fontSize: 10, color: "var(--text-muted)" }}>
                          {c.mode.toUpperCase()} · {c.model || "auto"}
                        </div>
                      </div>
                      <button
                        className="btn-icon"
                        title="Delete conversation"
                        onClick={(e) => {
                          e.stopPropagation();
                          void deleteConversation(c.id);
                        }}
                      >
                        <Trash2 size={11} />
                      </button>
                    </div>
                  ))
                )}
              </div>
            </>
          )}
        </aside>
      )}
    </>
  );
}
