import { useState } from "react";
import {
  Check,
  GitMerge,
  Pause,
  Play,
  Plus,
  Send,
  Square,
  Trash2,
  Users,
  X,
} from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import { DiffViewer } from "./MarkdownRenderer";
import type { SwarmWorkerSpec } from "../types";

export function SwarmPanel() {
  const installedModels = useAppStore((s) => s.installedModels);
  const selectedModel = useAppStore((s) => s.selectedModel);
  const globalSettings = useAppStore((s) => s.globalSettings);
  const swarmSessions = useAppStore((s) => s.swarmSessions);
  const activeSwarm = useAppStore((s) => s.activeSwarm);
  const selectSwarmSession = useAppStore((s) => s.selectSwarmSession);
  const startSwarm = useAppStore((s) => s.startSwarm);
  const pauseSwarm = useAppStore((s) => s.pauseSwarm);
  const cancelSwarm = useAppStore((s) => s.cancelSwarm);
  const cancelSwarmWorker = useAppStore((s) => s.cancelSwarmWorker);
  const postSwarmMessage = useAppStore((s) => s.postSwarmMessage);
  const mergeSwarmWorker = useAppStore((s) => s.mergeSwarmWorker);
  const discardSwarmWorker = useAppStore((s) => s.discardSwarmWorker);

  const [goal, setGoal] = useState("");
  const [coordModel, setCoordModel] = useState(selectedModel);
  const [customWorkers, setCustomWorkers] = useState<SwarmWorkerSpec[]>([]);
  const [showCustomForm, setShowCustomForm] = useState(false);
  const [boardMsg, setBoardMsg] = useState("");
  const [expandedDiffId, setExpandedDiffId] = useState<string | null>(null);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);
  const [launching, setLaunching] = useState(false);

  const effectiveCoordModel = coordModel || selectedModel || installedModels[0]?.name || "";

  const addWorkerPreset = (role: SwarmWorkerSpec["role"]) => {
    const count = customWorkers.filter((w) => w.role === role).length + 1;
    setCustomWorkers((list) => [
      ...list,
      {
        name: `${role}-${count}`,
        role,
        model: effectiveCoordModel,
        task_prompt: "",
      },
    ]);
    setShowCustomForm(true);
  };

  const launch = async () => {
    if (!goal.trim() || !effectiveCoordModel || launching) return;
    setLaunching(true);
    setStatusNotice(null);
    try {
      const validCustom = customWorkers.filter((w) => w.task_prompt.trim());
      await startSwarm({
        goal: goal.trim(),
        coordinatorModel: effectiveCoordModel,
        workers: validCustom.length > 0 ? validCustom : null,
        maxConcurrency: globalSettings?.max_swarm_concurrency ?? 2,
      });
      setGoal("");
      setCustomWorkers([]);
      setShowCustomForm(false);
    } catch (e) {
      setStatusNotice(String(e));
    } finally {
      setLaunching(false);
    }
  };

  const session = activeSwarm?.session;
  const workers = activeSwarm?.workers ?? [];
  const messages = activeSwarm?.messages ?? [];

  const isRunning =
    session?.status === "running" ||
    session?.status === "planning" ||
    session?.status === "paused";

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      {/* Launcher Card */}
      <div className="card" style={{ padding: 11, display: "flex", flexDirection: "column", gap: 8 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontSize: 11, fontWeight: 600, color: "var(--text-muted)" }}>
            LAUNCH AGENT SWARM
          </span>
          <span className="badge" title="Max concurrent workers (Settings -> Agent Behavior)">
            Max {globalSettings?.max_swarm_concurrency ?? 2} parallel
          </span>
        </div>

        <textarea
          className="textarea"
          rows={2}
          placeholder="Describe a multi-step engineering goal (Coordinator will plan & spawn Researcher / Coder / Reviewer workers)..."
          value={goal}
          onChange={(e) => setGoal(e.target.value)}
        />

        <div style={{ display: "flex", gap: 6, alignItems: "center", flexWrap: "wrap" }}>
          <select
            className="select"
            style={{ flex: 1, fontSize: 11.5, padding: "4px 6px" }}
            value={effectiveCoordModel}
            onChange={(e) => setCoordModel(e.target.value)}
            title="Coordinator Ollama Model"
          >
            {installedModels.map((m) => (
              <option key={m.name} value={m.name}>
                Coord: {m.name}
              </option>
            ))}
          </select>
          <button
            className="btn btn-sm"
            onClick={() => setShowCustomForm((v) => !v)}
            title="Customize worker roles & per-role models"
          >
            <Plus size={11} /> Roles ({customWorkers.length})
          </button>
          <button
            className="btn btn-primary btn-sm"
            disabled={!goal.trim() || !effectiveCoordModel || launching}
            onClick={() => void launch()}
          >
            <Users size={12} /> Start
          </button>
        </div>

        {showCustomForm && (
          <div
            style={{
              padding: 8,
              borderRadius: 6,
              background: "var(--bg-root)",
              border: "1px solid var(--border-subtle)",
              display: "flex",
              flexDirection: "column",
              gap: 7,
            }}
          >
            <div style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
              <button className="btn btn-sm" onClick={() => addWorkerPreset("researcher")}>
                + Researcher
              </button>
              <button className="btn btn-sm" onClick={() => addWorkerPreset("coder")}>
                + Coder (Isolated)
              </button>
              <button className="btn btn-sm" onClick={() => addWorkerPreset("reviewer")}>
                + Reviewer
              </button>
            </div>
            {customWorkers.map((w, idx) => (
              <div
                key={idx}
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: 4,
                  padding: 6,
                  borderRadius: 6,
                  border: "1px solid var(--border-subtle)",
                }}
              >
                <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                  <input
                    className="input"
                    style={{ width: 90, padding: "3px 6px", fontSize: 11.5 }}
                    value={w.name}
                    onChange={(e) =>
                      setCustomWorkers((arr) =>
                        arr.map((x, i) => (i === idx ? { ...x, name: e.target.value } : x))
                      )
                    }
                  />
                  <select
                    className="select"
                    style={{ padding: "3px 5px", fontSize: 11.5 }}
                    value={w.role}
                    onChange={(e) =>
                      setCustomWorkers((arr) =>
                        arr.map((x, i) =>
                          i === idx
                            ? { ...x, role: e.target.value as SwarmWorkerSpec["role"] }
                            : x
                        )
                      )
                    }
                  >
                    <option value="researcher">researcher</option>
                    <option value="coder">coder</option>
                    <option value="reviewer">reviewer</option>
                    <option value="custom">custom</option>
                  </select>
                  <select
                    className="select"
                    style={{ flex: 1, padding: "3px 5px", fontSize: 11.5 }}
                    value={w.model || effectiveCoordModel}
                    onChange={(e) =>
                      setCustomWorkers((arr) =>
                        arr.map((x, i) => (i === idx ? { ...x, model: e.target.value } : x))
                      )
                    }
                  >
                    {installedModels.map((m) => (
                      <option key={m.name} value={m.name}>
                        {m.name}
                      </option>
                    ))}
                  </select>
                  <button
                    className="btn-icon"
                    onClick={() =>
                      setCustomWorkers((arr) => arr.filter((_, i) => i !== idx))
                    }
                  >
                    <X size={12} />
                  </button>
                </div>
                <input
                  className="input"
                  style={{ padding: "4px 6px", fontSize: 11.5 }}
                  placeholder="Worker sub-task prompt..."
                  value={w.task_prompt}
                  onChange={(e) =>
                    setCustomWorkers((arr) =>
                      arr.map((x, i) =>
                        i === idx ? { ...x, task_prompt: e.target.value } : x
                      )
                    )
                  }
                />
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Session Selector */}
      {swarmSessions.length > 0 && (
        <select
          className="select"
          style={{ fontSize: 12 }}
          value={session?.id ?? ""}
          onChange={(e) => {
            if (e.target.value) void selectSwarmSession(e.target.value);
          }}
        >
          {swarmSessions.map((s) => (
            <option key={s.id} value={s.id}>
              [{s.status.toUpperCase()}] {s.goal.slice(0, 48)}
            </option>
          ))}
        </select>
      )}

      {statusNotice && (
        <div className="badge badge-accent" style={{ borderRadius: 6, padding: "6px 8px" }}>
          {statusNotice}
        </div>
      )}

      {/* Active Swarm Details */}
      {session && (
        <>
          <div className="card" style={{ padding: 11, display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
              <span
                className={`badge ${
                  session.status === "completed"
                    ? "badge-success"
                    : session.status === "failed" || session.status === "cancelled"
                    ? "badge-danger"
                    : session.status === "paused"
                    ? "badge-warning"
                    : "badge-purple"
                }`}
              >
                {session.status.toUpperCase()}
              </span>
              {isRunning && (
                <div style={{ display: "flex", gap: 5 }}>
                  <button
                    className="btn btn-sm"
                    onClick={() =>
                      void pauseSwarm(session.id, session.status !== "paused")
                    }
                  >
                    {session.status === "paused" ? (
                      <>
                        <Play size={11} /> Resume
                      </>
                    ) : (
                      <>
                        <Pause size={11} /> Pause
                      </>
                    )}
                  </button>
                  <button
                    className="btn btn-danger btn-sm"
                    onClick={() => void cancelSwarm(session.id)}
                  >
                    <Square size={11} /> Cancel
                  </button>
                </div>
              )}
            </div>
            <div style={{ fontSize: 12, fontWeight: 500 }}>{session.goal}</div>
          </div>

          {/* Workers List */}
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-muted)" }}>
              WORKERS ({workers.length})
            </div>
            {workers.map((w) => {
              const showDiff = expandedDiffId === w.id;
              return (
                <div key={w.id} className="card" style={{ padding: 10, display: "flex", flexDirection: "column", gap: 6 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 6 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0 }}>
                      <strong style={{ fontSize: 12.5 }}>{w.name}</strong>
                      <span className="badge">{w.role}</span>
                    </div>
                    <span
                      className={`badge ${
                        w.status === "completed" || w.status === "merged"
                          ? "badge-success"
                          : w.status === "failed" || w.status === "cancelled" || w.status === "discarded"
                          ? "badge-danger"
                          : w.status === "paused"
                          ? "badge-warning"
                          : "badge-accent"
                      }`}
                    >
                      {w.status}
                    </span>
                  </div>

                  <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
                    Model: <code>{w.model}</code> · {w.workspace_mode}
                  </div>

                  {w.result_summary && (
                    <div
                      style={{
                        fontSize: 11.5,
                        color: "var(--text-secondary)",
                        background: "var(--bg-root)",
                        padding: 7,
                        borderRadius: 6,
                        maxHeight: 110,
                        overflowY: "auto",
                        whiteSpace: "pre-wrap",
                      }}
                    >
                      {w.result_summary}
                    </div>
                  )}

                  {w.error && (
                    <div style={{ fontSize: 11.5, color: "#fca5a5" }}>{w.error}</div>
                  )}

                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                    {(w.status === "running" || w.status === "queued" || w.status === "paused") && (
                      <button
                        className="btn btn-danger btn-sm"
                        onClick={() => void cancelSwarmWorker(session.id, w.id)}
                      >
                        <Square size={10} /> Cancel
                      </button>
                    )}

                    {w.diff_preview && (
                      <button
                        className="btn btn-sm"
                        onClick={() => setExpandedDiffId(showDiff ? null : w.id)}
                      >
                        {showDiff ? "Hide Diff" : "View Diff"}
                      </button>
                    )}

                    {w.workspace_mode !== "shared_readonly" &&
                      w.status === "completed" &&
                      !w.merged && (
                        <>
                          <button
                            className="btn btn-primary btn-sm"
                            onClick={() =>
                              void mergeSwarmWorker(w.id)
                                .then((files) =>
                                  setStatusNotice(
                                    `Merged ${files.length} file(s) from ${w.name}.`
                                  )
                                )
                                .catch((e) => setStatusNotice(String(e)))
                            }
                          >
                            <GitMerge size={11} /> Merge
                          </button>
                          <button
                            className="btn btn-danger btn-sm"
                            onClick={() => void discardSwarmWorker(w.id)}
                          >
                            <Trash2 size={11} /> Discard
                          </button>
                        </>
                      )}

                    {w.merged && (
                      <span className="badge badge-success">
                        <Check size={10} /> Merged
                      </span>
                    )}
                  </div>

                  {showDiff && w.diff_preview && <DiffViewer diff={w.diff_preview} />}
                </div>
              );
            })}
          </div>

          {/* Shared Message Board */}
          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            <div style={{ fontSize: 11, fontWeight: 600, color: "var(--text-muted)" }}>
              SHARED MESSAGE BOARD ({messages.length})
            </div>
            <div
              style={{
                maxHeight: 200,
                overflowY: "auto",
                display: "flex",
                flexDirection: "column",
                gap: 6,
                padding: 8,
                borderRadius: 8,
                background: "var(--bg-root)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              {messages.map((m) => (
                <div key={m.id} style={{ fontSize: 11.5 }}>
                  <span style={{ fontWeight: 600, color: "var(--accent)" }}>
                    {m.sender}
                  </span>
                  {m.recipient && (
                    <span style={{ color: "var(--text-muted)" }}> → {m.recipient}</span>
                  )}
                  <span style={{ color: "var(--text-muted)", marginLeft: 6, fontSize: 10 }}>
                    [{m.kind}]
                  </span>
                  <div style={{ color: "var(--text-secondary)", whiteSpace: "pre-wrap", marginTop: 2 }}>
                    {m.content}
                  </div>
                </div>
              ))}
            </div>

            <div style={{ display: "flex", gap: 6 }}>
              <input
                className="input"
                style={{ flex: 1, fontSize: 12 }}
                placeholder="Post instruction to swarm board..."
                value={boardMsg}
                onChange={(e) => setBoardMsg(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && boardMsg.trim()) {
                    void postSwarmMessage(session.id, boardMsg.trim());
                    setBoardMsg("");
                  }
                }}
              />
              <button
                className="btn btn-sm"
                disabled={!boardMsg.trim()}
                onClick={() => {
                  void postSwarmMessage(session.id, boardMsg.trim());
                  setBoardMsg("");
                }}
              >
                <Send size={12} />
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
