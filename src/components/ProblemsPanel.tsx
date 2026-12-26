import {
  AlertCircle,
  AlertTriangle,
  Info,
  RefreshCw,
  Sparkles,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";

export function ProblemsPanel() {
  const activeProject = useAppStore((s) => s.activeProject);
  const diagnostics = useAppStore((s) => s.diagnostics);
  const diagnosticsRunning = useAppStore((s) => s.diagnosticsRunning);
  const refreshDiagnostics = useAppStore((s) => s.refreshDiagnostics);
  const openFileAtLine = useAppStore((s) => s.openFileAtLine);
  const setDraftPrompt = useAppStore((s) => s.setDraftPrompt);
  const setAgentPaneOpen = useAppStore((s) => s.setAgentPaneOpen);

  if (!activeProject) {
    return (
      <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
        Open a workspace folder to run live compiler & linter diagnostics.
      </div>
    );
  }

  const items = diagnostics?.items ?? [];

  const sendFixPrompt = (summary: string) => {
    setDraftPrompt(summary);
    setAgentPaneOpen(true);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: 8,
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12 }}>
          <span className="badge badge-danger">
            {diagnostics?.error_count ?? 0} errors
          </span>
          <span className="badge">
            {diagnostics?.warning_count ?? 0} warnings
          </span>
          {diagnostics && (
            <span style={{ color: "var(--text-muted)", fontSize: 11 }}>
              {diagnostics.project_type} · <code>{diagnostics.command}</code>
            </span>
          )}
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          {items.length > 0 && (
            <button
              className="btn btn-sm"
              onClick={() => {
                const top = items
                  .slice(0, 12)
                  .map(
                    (d) =>
                      `- ${d.file}:${d.line}:${d.column} [${d.severity}${d.code ? ` ${d.code}` : ""}] ${d.message}`
                  )
                  .join("\n");
                sendFixPrompt(
                  `Fix these compiler/linter diagnostics in the workspace:\n${top}`
                );
              }}
            >
              <Sparkles size={12} /> Fix All with Agent
            </button>
          )}
          <button
            className="btn btn-primary btn-sm"
            disabled={diagnosticsRunning}
            onClick={() => void refreshDiagnostics()}
          >
            <RefreshCw
              size={12}
              className={diagnosticsRunning ? "spin" : undefined}
            />
            {diagnosticsRunning ? "Checking..." : "Run Diagnostics"}
          </button>
        </div>
      </div>

      {!diagnostics && !diagnosticsRunning && (
        <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
          Click <strong>Run Diagnostics</strong> to check TypeScript, Rust, or Go errors and map them directly into CodeMirror.
        </div>
      )}

      {diagnostics && items.length === 0 && (
        <div style={{ color: "var(--success)", fontSize: 12 }}>
          No errors or warnings detected.
        </div>
      )}

      {items.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {items.map((d, idx) => (
            <div
              key={`${d.file}:${d.line}:${d.column}:${idx}`}
              className="sidebar-item"
              style={{
                background: "var(--bg-card)",
                cursor: "pointer",
                alignItems: "center",
                gap: 8,
              }}
              onClick={() => void openFileAtLine(d.file, d.line)}
            >
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 8,
                  minWidth: 0,
                  flex: 1,
                }}
              >
                {d.severity === "error" ? (
                  <AlertCircle size={13} color="var(--danger)" />
                ) : d.severity === "warning" ? (
                  <AlertTriangle size={13} color="var(--warning)" />
                ) : (
                  <Info size={13} color="var(--accent)" />
                )}
                <code style={{ fontSize: 11.5, color: "var(--accent)", whiteSpace: "nowrap" }}>
                  {d.file}:{d.line}:{d.column}
                </code>
                <span
                  style={{
                    fontSize: 12,
                    color: "var(--text-primary)",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  {d.code ? `[${d.code}] ` : ""}
                  {d.message}
                </span>
              </div>
              <button
                className="btn btn-sm"
                style={{ padding: "2px 7px", fontSize: 10.5 }}
                onClick={(e) => {
                  e.stopPropagation();
                  sendFixPrompt(
                    `Fix this ${d.severity} at ${d.file}:${d.line}:${d.column}${d.code ? ` (${d.code})` : ""}:\n${d.message}`
                  );
                }}
              >
                Fix
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
