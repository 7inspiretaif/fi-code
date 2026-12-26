import { useState } from "react";
import { SlidersHorizontal, AlertTriangle, Check } from "lucide-react";
import { useAppStore } from "../stores/useAppStore";
import { api } from "../services/api";
import { EMPTY_GEN_PARAMS, EMPTY_RES_PARAMS } from "../types";

export function QuickSettingsPopover() {
  const [open, setOpen] = useState(false);
  const selectedModel = useAppStore((s) => s.selectedModel);
  const activeConversation = useAppStore((s) => s.activeConversation);
  const profiles = useAppStore((s) => s.profiles);
  const effective = useAppStore((s) => s.effectiveConfig);
  const refreshEffective = useAppStore((s) => s.refreshEffectiveConfig);
  const setActivePage = useAppStore((s) => s.setActivePage);

  const [saving, setSaving] = useState(false);

  const updateConvOverride = async (patch: {
    profile_id?: string | null;
    temperature?: number | null;
    top_p?: number | null;
    num_ctx?: number | null;
    num_predict?: number | null;
  }) => {
    if (!activeConversation) return;
    setSaving(true);
    try {
      const prev = activeConversation.config_overrides;
      const next = {
        profile_id:
          patch.profile_id !== undefined ? patch.profile_id : prev.profile_id,
        custom_system_prompt: prev.custom_system_prompt,
        generation_params: {
          ...EMPTY_GEN_PARAMS,
          ...prev.generation_params,
          ...(patch.temperature !== undefined
            ? { temperature: patch.temperature }
            : {}),
          ...(patch.top_p !== undefined ? { top_p: patch.top_p } : {}),
          ...(patch.num_predict !== undefined
            ? { num_predict: patch.num_predict }
            : {}),
        },
        resource_params: {
          ...EMPTY_RES_PARAMS,
          ...prev.resource_params,
          ...(patch.num_ctx !== undefined ? { num_ctx: patch.num_ctx } : {}),
        },
      };
      const updated = await api.updateConversationSettings({
        id: activeConversation.id,
        config_overrides: next,
      });
      useAppStore.setState({ activeConversation: updated });
      await refreshEffective();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div style={{ position: "relative" }}>
      <button
        type="button"
        className="ag-pill-select"
        onClick={() => setOpen((o) => !o)}
        title="Quick Model & Parameter Settings"
        style={{ display: "inline-flex", alignItems: "center", gap: 4 }}
      >
        <SlidersHorizontal size={11} />
        {effective && (
          <span style={{ color: "var(--text-muted)", fontSize: 10.5 }}>
            {effective.generation.temperature ?? "-"}·{Math.round((effective.resources.num_ctx ?? 16384) / 1024)}k
          </span>
        )}
      </button>

      {open && (
        <div className="popover-card">
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              marginBottom: 10,
            }}
          >
            <strong style={{ fontSize: 13 }}>Quick Inference Settings</strong>
            <button
              className="btn btn-ghost btn-sm"
              onClick={() => {
                setOpen(false);
                setActivePage("settings");
              }}
            >
              All Settings
            </button>
          </div>

          {!selectedModel ? (
            <div style={{ color: "var(--text-muted)", fontSize: 12 }}>
              Select a model to inspect effective parameters.
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="field-row">
                <div className="field-label">
                  <span>Conversation Profile Override</span>
                  <span style={{ color: "var(--text-muted)", fontSize: 11 }}>
                    Active: {effective?.active_profile_name || "Default"}
                  </span>
                </div>
                <select
                  className="select"
                  disabled={!activeConversation || saving}
                  value={activeConversation?.config_overrides.profile_id ?? ""}
                  onChange={(e) =>
                    void updateConvOverride({
                      profile_id: e.target.value || null,
                    })
                  }
                >
                  <option value="">Inherit (Model / Project / Global)</option>
                  {profiles.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className="grid-2">
                <div className="field-row">
                  <div className="field-label">
                    <span>Temperature</span>
                    <span>{effective?.generation.temperature ?? "-"}</span>
                  </div>
                  <input
                    type="range"
                    min={0}
                    max={1.5}
                    step={0.05}
                    disabled={!activeConversation}
                    value={effective?.generation.temperature ?? 0.2}
                    onChange={(e) =>
                      void updateConvOverride({
                        temperature: parseFloat(e.target.value),
                      })
                    }
                  />
                </div>

                <div className="field-row">
                  <div className="field-label">
                    <span>Top P</span>
                    <span>{effective?.generation.top_p ?? "-"}</span>
                  </div>
                  <input
                    type="range"
                    min={0.05}
                    max={1}
                    step={0.05}
                    disabled={!activeConversation}
                    value={effective?.generation.top_p ?? 0.9}
                    onChange={(e) =>
                      void updateConvOverride({
                        top_p: parseFloat(e.target.value),
                      })
                    }
                  />
                </div>
              </div>

              <div className="grid-2">
                <div className="field-row">
                  <div className="field-label">
                    <span>Context (num_ctx)</span>
                  </div>
                  <input
                    type="number"
                    className="input"
                    min={512}
                    step={1024}
                    disabled={!activeConversation}
                    value={effective?.resources.num_ctx ?? 16384}
                    onChange={(e) =>
                      void updateConvOverride({
                        num_ctx: parseInt(e.target.value || "8192", 10),
                      })
                    }
                  />
                </div>

                <div className="field-row">
                  <div className="field-label">
                    <span>Max Tokens</span>
                  </div>
                  <input
                    type="number"
                    className="input"
                    min={128}
                    step={512}
                    disabled={!activeConversation}
                    value={effective?.generation.num_predict ?? 4096}
                    onChange={(e) =>
                      void updateConvOverride({
                        num_predict: parseInt(e.target.value || "4096", 10),
                      })
                    }
                  />
                </div>
              </div>

              {effective && effective.validation_errors.length > 0 && (
                <div
                  style={{
                    padding: 8,
                    borderRadius: 6,
                    background: "var(--danger-muted)",
                    color: "#fca5a5",
                    fontSize: 11.5,
                    display: "flex",
                    gap: 6,
                  }}
                >
                  <AlertTriangle size={14} style={{ flexShrink: 0 }} />
                  <span>{effective.validation_errors.join("; ")}</span>
                </div>
              )}

              {effective && effective.validation_errors.length === 0 && (
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 6,
                    fontSize: 11.5,
                    color: "var(--text-secondary)",
                  }}
                >
                  <Check size={13} color="var(--success)" />
                  <span>
                    Effective config valid ({effective.model_name})
                  </span>
                </div>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
