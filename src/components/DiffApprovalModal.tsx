import { ShieldAlert, Check, X } from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import { DiffViewer } from "./MarkdownRenderer";

export function DiffApprovalModal() {
  const pending = useAppStore((s) => s.pendingApproval);
  const respondApproval = useAppStore((s) => s.respondApproval);

  if (!pending) return null;

  return (
    <div className="modal-backdrop">
      <div className="modal-card">
        <div
          style={{
            padding: "14px 18px",
            borderBottom: "1px solid var(--border-subtle)",
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            gap: 10,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <ShieldAlert
              size={18}
              color={
                pending.risk_level === "high"
                  ? "var(--danger)"
                  : "var(--warning)"
              }
            />
            <span style={{ fontWeight: 600, fontSize: 14 }}>
              Approval Required: <code>{pending.tool_name}</code>
            </span>
          </div>
          <span
            className={`badge ${
              pending.risk_level === "high" ? "badge-danger" : "badge-warning"
            }`}
          >
            {pending.risk_level.toUpperCase()} RISK
          </span>
        </div>

        <div
          style={{
            padding: "14px 18px",
            overflowY: "auto",
            display: "flex",
            flexDirection: "column",
            gap: 12,
          }}
        >
          <div style={{ color: "var(--text-primary)", fontSize: 13 }}>
            {pending.reason}
          </div>

          <div>
            <div
              style={{
                fontSize: 11,
                textTransform: "uppercase",
                color: "var(--text-muted)",
                marginBottom: 4,
              }}
            >
              Arguments
            </div>
            <pre
              style={{
                margin: 0,
                padding: 10,
                borderRadius: 6,
                background: "var(--bg-root)",
                border: "1px solid var(--border-subtle)",
                fontFamily: "var(--font-mono)",
                fontSize: 11.5,
                overflowX: "auto",
                maxHeight: 160,
              }}
            >
              {JSON.stringify(pending.arguments, null, 2)}
            </pre>
          </div>

          {pending.diff_preview && (
            <div>
              <div
                style={{
                  fontSize: 11,
                  textTransform: "uppercase",
                  color: "var(--text-muted)",
                  marginBottom: 4,
                }}
              >
                Diff Preview
              </div>
              <DiffViewer diff={pending.diff_preview} />
            </div>
          )}
        </div>

        <div
          style={{
            padding: "12px 18px",
            borderTop: "1px solid var(--border-subtle)",
            display: "flex",
            justifyContent: "flex-end",
            gap: 8,
            background: "var(--bg-elevated)",
          }}
        >
          <button
            className="btn btn-danger"
            onClick={() => void respondApproval(false)}
          >
            <X size={14} /> Deny
          </button>
          <button
            className="btn btn-primary"
            onClick={() => void respondApproval(true)}
          >
            <Check size={14} /> Approve Action
          </button>
        </div>
      </div>
    </div>
  );
}
