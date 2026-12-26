import { useState } from "react";
import {
  CheckCircle2,
  MinusCircle,
  Play,
  Sparkles,
  XCircle,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";

export function TestRunnerPanel() {
  const activeProject = useAppStore((s) => s.activeProject);
  const testReport = useAppStore((s) => s.testReport);
  const testsRunning = useAppStore((s) => s.testsRunning);
  const runTests = useAppStore((s) => s.runTests);
  const setDraftPrompt = useAppStore((s) => s.setDraftPrompt);
  const setAgentPaneOpen = useAppStore((s) => s.setAgentPaneOpen);

  const [filter, setFilter] = useState("");
  const [showRaw, setShowRaw] = useState(false);

  if (!activeProject) {
    return (
      <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
        Open a workspace folder to run and inspect automated tests.
      </div>
    );
  }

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
        <div style={{ display: "flex", alignItems: "center", gap: 6, flex: 1, minWidth: 220 }}>
          <input
            className="input"
            style={{ flex: 1, fontSize: 12, maxWidth: 260 }}
            placeholder="Optional test filter..."
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !testsRunning) {
                void runTests(filter.trim() || undefined);
              }
            }}
          />
          <button
            className="btn btn-primary btn-sm"
            disabled={testsRunning}
            onClick={() => void runTests(filter.trim() || undefined)}
          >
            <Play size={12} /> {testsRunning ? "Running..." : "Run Tests"}
          </button>
        </div>

        {testReport && (
          <div style={{ display: "flex", alignItems: "center", gap: 6, fontSize: 11.5 }}>
            <span className="badge badge-success">{testReport.passed} passed</span>
            <span className={`badge ${testReport.failed > 0 ? "badge-danger" : ""}`}>
              {testReport.failed} failed
            </span>
            {testReport.ignored > 0 && (
              <span className="badge">{testReport.ignored} ignored</span>
            )}
            <span style={{ color: "var(--text-muted)" }}>{testReport.duration_ms}ms</span>
            <button className="btn btn-sm" onClick={() => setShowRaw((r) => !r)}>
              {showRaw ? "List View" : "Raw Output"}
            </button>
          </div>
        )}
      </div>

      {!testReport && !testsRunning && (
        <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
          Click <strong>Run Tests</strong> to execute <code>cargo test</code>, <code>pytest</code>, <code>go test</code>, or <code>npm test</code>.
        </div>
      )}

      {testReport && showRaw && (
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
            maxHeight: 260,
            overflowY: "auto",
          }}
        >
          {testReport.raw_output}
        </pre>
      )}

      {testReport && !showRaw && (
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          {testReport.tests.length === 0 ? (
            <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
              Finished ({testReport.success ? "success" : "failed"}). Switch to Raw Output to inspect logs.
            </div>
          ) : (
            testReport.tests.map((t, i) => (
              <div
                key={`${t.suite ?? ""}-${t.name}-${i}`}
                className="sidebar-item"
                style={{ background: "var(--bg-card)", alignItems: "center" }}
              >
                <span style={{ display: "inline-flex", alignItems: "center", gap: 7, minWidth: 0 }}>
                  {t.status === "passed" ? (
                    <CheckCircle2 size={13} color="var(--success)" />
                  ) : t.status === "failed" ? (
                    <XCircle size={13} color="var(--danger)" />
                  ) : (
                    <MinusCircle size={13} color="var(--text-muted)" />
                  )}
                  <code style={{ fontSize: 11.5 }}>
                    {t.suite ? `${t.suite}::` : ""}
                    {t.name}
                  </code>
                </span>
                {t.status === "failed" && (
                  <button
                    className="btn btn-sm"
                    style={{ padding: "2px 7px", fontSize: 10.5 }}
                    onClick={() => {
                      setDraftPrompt(
                        `Debug the failing test \`${t.suite ? `${t.suite}::` : ""}${t.name}\` from command \`${testReport.command}\`.\n\nRelevant output excerpt:\n\`\`\`\n${testReport.raw_output.slice(-2000)}\n\`\`\``
                      );
                      setAgentPaneOpen(true);
                    }}
                  >
                    <Sparkles size={11} /> Debug Failing Test
                  </button>
                )}
              </div>
            ))
          )}
        </div>
      )}
    </div>
  );
}
