import { useEffect } from "react";
import { Titlebar } from "./components/Titlebar";
import { Sidebar } from "./components/Sidebar";
import { CenterWorkbench } from "./components/CenterWorkbench";
import { ChatWorkspace } from "./components/ChatWorkspace";
import { DiffApprovalModal } from "./components/DiffApprovalModal";
import { CommandPaletteModal } from "./components/CommandPaletteModal";
import { ModelManagerPage } from "./pages/ModelManagerPage";
import { PluginsPage } from "./pages/PluginsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { subscribeEvents } from "./services/api";
import { useAppStore } from "./stores/useAppStore";

export default function App() {
  const activePage = useAppStore((s) => s.activePage);
  const layoutMode = useAppStore((s) => s.layoutMode);
  const agentPaneOpen = useAppStore((s) => s.agentPaneOpen);
  const smoothAnimations = useAppStore(
    (s) => s.globalSettings?.smooth_animations ?? true
  );
  const themeMode = useAppStore(
    (s) => s.globalSettings?.theme_mode ?? "dark"
  );

  useEffect(() => {
    document.documentElement.dataset.animations = smoothAnimations
      ? "on"
      : "off";
  }, [smoothAnimations]);

  useEffect(() => {
    const apply = (mode: string) => {
      if (mode === "system") {
        const prefersDark = window.matchMedia(
          "(prefers-color-scheme: dark)"
        ).matches;
        document.documentElement.dataset.theme = prefersDark ? "dark" : "light";
      } else {
        document.documentElement.dataset.theme =
          mode === "light" ? "light" : "dark";
      }
    };
    apply(themeMode);
    if (themeMode !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const listener = () => apply("system");
    mq.addEventListener("change", listener);
    return () => mq.removeEventListener("change", listener);
  }, [themeMode]);

  useEffect(() => {
    const store = useAppStore.getState();
    void store.refreshSettingsAndProfiles().then(() => {
      void store.refreshConnectionAndModels();
      void store.loadConversations();
    });

    const timer = setInterval(() => {
      const current = useAppStore.getState();
      if (!current.connection?.connected) {
        void current.refreshConnectionAndModels();
      }
    }, 12000);

    let disposed = false;
    let unlisteners: (() => void)[] = [];
    void subscribeEvents({
      onStreamToken: (ev) => useAppStore.getState().handleStreamToken(ev),
      onAgentStatus: (ev) => useAppStore.getState().handleAgentStatus(ev),
      onToolExecution: (ev) => useAppStore.getState().handleToolExecution(ev),
      onApprovalRequest: (ev) =>
        useAppStore.getState().handleApprovalRequest(ev),
      onAgentFinished: (ev) => useAppStore.getState().handleAgentFinished(ev),
      onModeResolved: (ev) => useAppStore.getState().handleModeResolved(ev),
      onTaskPlanUpdated: (plan) =>
        useAppStore.getState().handleTaskPlanUpdated(plan),
      onPullProgress: (ev) => useAppStore.getState().handlePullProgress(ev),
      onWorkspaceChanged: () => {
        void useAppStore.getState().refreshWorkspaceState();
      },
      onSwarmUpdated: (payload) =>
        useAppStore.getState().handleSwarmUpdated(payload),
    }).then((fns) => {
      if (disposed) {
        fns.forEach((fn) => fn());
      } else {
        unlisteners = fns;
      }
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "`") {
        e.preventDefault();
        const st = useAppStore.getState();
        st.setActivePage("chat");
        st.setLayoutMode("ide");
        if (st.bottomPanelOpen && st.bottomPanelTab === "terminal") {
          st.setBottomPanelOpen(false);
        } else {
          st.setBottomPanelTab("terminal");
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      disposed = true;
      clearInterval(timer);
      window.removeEventListener("keydown", onKeyDown);
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  return (
    <div className="ag-root">
      <Titlebar />

      <div className="ag-workspace-shell">
        <Sidebar />

        {activePage === "chat" && (
          <>
            {layoutMode === "ide" && <CenterWorkbench />}
            {(layoutMode === "manager" || agentPaneOpen) && <ChatWorkspace />}
          </>
        )}
        {activePage === "models" && <ModelManagerPage />}
        {activePage === "plugins" && <PluginsPage />}
        {activePage === "settings" && <SettingsPage />}
      </div>

      <DiffApprovalModal />
      <CommandPaletteModal />
    </div>
  );
}
