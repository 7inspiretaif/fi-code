import { useEffect, useRef, useState } from "react";
import { ChevronDown, Cpu, Search, Wrench, Eye, Brain } from "lucide-react";
import { useAppStore } from "../stores/useAppStore";

function formatBytes(bytes: number): string {
  if (!bytes) return "";
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) return `${gb.toFixed(1)} GB`;
  return `${(bytes / (1024 * 1024)).toFixed(0)} MB`;
}

export function ModelSelector() {
  const models = useAppStore((s) => s.installedModels);
  const selectedModel = useAppStore((s) => s.selectedModel);
  const setSelectedModel = useAppStore((s) => s.setSelectedModel);
  const setActivePage = useAppStore((s) => s.setActivePage);

  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, []);

  const filtered = models.filter((m) =>
    m.name.toLowerCase().includes(search.trim().toLowerCase())
  );
  const current = models.find((m) => m.name === selectedModel);

  return (
    <div ref={ref} style={{ position: "relative" }}>
      <button
        type="button"
        className="ag-pill-select"
        onClick={() => setOpen((o) => !o)}
        title="Select Ollama model"
        style={{
          maxWidth: 185,
          display: "inline-flex",
          alignItems: "center",
          gap: 5,
        }}
      >
        <Cpu size={11} color="var(--accent)" style={{ flexShrink: 0 }} />
        <span
          style={{
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          {selectedModel || "Select Model"}
        </span>
        {current && (
          <span
            style={{
              width: 6,
              height: 6,
              borderRadius: "50%",
              background: current.capabilities.native_tools
                ? "var(--success)"
                : "var(--warning)",
              flexShrink: 0,
            }}
            title={
              current.capabilities.native_tools
                ? "Native tools supported"
                : "Structured fallback tool engine"
            }
          />
        )}
        <ChevronDown size={11} style={{ flexShrink: 0 }} />
      </button>

      {open && (
        <div className="dropdown-panel">
          <div
            style={{
              padding: 8,
              borderBottom: "1px solid var(--border-subtle)",
              display: "flex",
              alignItems: "center",
              gap: 6,
            }}
          >
            <Search size={13} color="var(--text-muted)" />
            <input
              autoFocus
              className="input"
              style={{ border: "none", padding: "3px 4px", flex: 1 }}
              placeholder="Filter installed models..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>

          <div style={{ overflowY: "auto", padding: 6, flex: 1 }}>
            {filtered.length === 0 ? (
              <div
                style={{
                  padding: 12,
                  color: "var(--text-muted)",
                  textAlign: "center",
                  fontSize: 12,
                }}
              >
                {models.length === 0
                  ? "No local Ollama models found."
                  : "No matching models."}
              </div>
            ) : (
              filtered.map((m) => (
                <div
                  key={m.name}
                  className={`sidebar-item ${
                    m.name === selectedModel ? "active" : ""
                  }`}
                  onClick={() => {
                    void setSelectedModel(m.name);
                    setOpen(false);
                  }}
                  style={{ flexDirection: "column", alignItems: "stretch", gap: 3 }}
                >
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: 6,
                    }}
                  >
                    <span
                      style={{
                        fontWeight: 500,
                        color: "var(--text-primary)",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                      }}
                    >
                      {m.name}
                    </span>
                    <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                      {m.details.parameter_size || formatBytes(m.size)}
                    </span>
                  </div>
                  <div style={{ display: "flex", gap: 4, flexWrap: "wrap" }}>
                    {m.is_loaded && (
                      <span className="badge badge-success">Loaded</span>
                    )}
                    {m.capabilities.native_tools ? (
                      <span className="badge badge-accent">
                        <Wrench size={10} /> Native Tools
                      </span>
                    ) : (
                      <span className="badge badge-warning">Fallback</span>
                    )}
                    {m.capabilities.thinking && (
                      <span className="badge">
                        <Brain size={10} /> Thinking
                      </span>
                    )}
                    {m.capabilities.vision && (
                      <span className="badge">
                        <Eye size={10} /> Vision
                      </span>
                    )}
                  </div>
                </div>
              ))
            )}
          </div>

          <div
            style={{
              padding: "6px 8px",
              borderTop: "1px solid var(--border-subtle)",
              display: "flex",
              justifyContent: "space-between",
            }}
          >
            <button
              className="btn btn-ghost btn-sm"
              onClick={() => {
                setOpen(false);
                setActivePage("models");
              }}
            >
              Open Model Manager
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
