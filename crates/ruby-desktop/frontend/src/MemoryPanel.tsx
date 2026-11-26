import React, { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";

export interface MemoryEntryItem {
  id: number;
  category: string;
  text: string;
  created_at: string;
  kind?: string;
  source?: string;
  pinned?: boolean;
  updated_at?: string;
  use_count?: number;
  superseded_by?: number | null;
}

export interface MemoryStatsPayload {
  total: number;
  active: number;
  pinned: number;
  pending_proposals: number;
  with_embedding: number;
}

interface MemoryPanelProps {
  isOpen: boolean;
  onClose: () => void;
}

export const MemoryPanel: React.FC<MemoryPanelProps> = ({ isOpen, onClose }) => {
  const [memories, setMemories] = useState<MemoryEntryItem[]>([]);
  const [stats, setStats] = useState<MemoryStatsPayload>({
    total: 0,
    active: 0,
    pinned: 0,
    pending_proposals: 0,
    with_embedding: 0,
  });
  const [searchQuery, setSearchQuery] = useState("");
  const [searchMode, setSearchMode] = useState<"keyword" | "meaning">("keyword");
  const [kindFilter, setKindFilter] = useState<string>("");
  const [sourceFilter, setSourceFilter] = useState<string>("");
  const [pinnedOnly, setPinnedOnly] = useState(false);

  const [newText, setNewText] = useState("");
  const [newKind, setNewKind] = useState("fact");
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editingText, setEditingText] = useState("");
  const [selectedIds, setSelectedIds] = useState<number[]>([]);

  const [deleteCodePrompt, setDeleteCodePrompt] = useState<{ code: string; ids: number[] } | null>(null);
  const [deleteCodeInput, setDeleteCodeInput] = useState("");
  const [historyRows, setHistoryRows] = useState<MemoryEntryItem[] | null>(null);

  const [exportJson, setExportJson] = useState("");
  const [importJson, setImportJson] = useState("");
  const [importPreview, setImportPreview] = useState<{
    to_import: number;
    skipped_duplicates: number;
    skipped_refused: number;
    preview: string[];
  } | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [list, st] = await Promise.all([
        invoke<MemoryEntryItem[]>("list_memories_cmd", {
          kind: kindFilter || null,
          source: sourceFilter || null,
          pinnedOnly,
          includeSuperseded: false,
          limit: 200,
        }),
        invoke<MemoryStatsPayload>("get_memory_stats_cmd"),
      ]);
      if (Array.isArray(list)) setMemories(list);
      if (st) setStats(st);
    } catch (e) {
      setError(String(e));
    }
  }, [kindFilter, sourceFilter, pinnedOnly]);

  useEffect(() => {
    if (isOpen) {
      refresh();
    }
  }, [isOpen, refresh]);

  if (!isOpen) return null;

  const handleSearch = async () => {
    if (!searchQuery.trim()) {
      refresh();
      return;
    }
    try {
      const hits =
        searchMode === "meaning"
          ? await invoke<MemoryEntryItem[]>("search_memories_meaning_cmd", { query: searchQuery })
          : await invoke<MemoryEntryItem[]>("search_memories", { query: searchQuery, limit: 50 });
      if (Array.isArray(hits)) setMemories(hits);
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div
      role="dialog"
      aria-label="Ruby Memory"
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 45,
        backgroundColor: "var(--overlay-backdrop)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        padding: "1rem",
      }}
    >
      <div
        style={{
          backgroundColor: "var(--bg-canvas)",
          border: "1px solid var(--border-hairline)",
          borderRadius: "1rem",
          width: "58rem",
          maxWidth: "96vw",
          maxHeight: "90vh",
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
        }}
      >
        {/* Header & Stats */}
        <div style={{ padding: "1rem 1.25rem", backgroundColor: "var(--bg-surface)", borderBottom: "1px solid var(--border-hairline)", display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <div>
            <h2 style={{ fontFamily: "var(--font-display)", fontSize: "1.4rem", margin: 0, color: "var(--text-primary)" }}>
              Memory
            </h2>
            <div style={{ fontFamily: "var(--font-mono)", fontSize: "11px", color: "var(--text-muted)", marginTop: "0.2rem" }}>
              Total: {stats.active} active ({stats.total} total) · Pinned: {stats.pinned} · Pending proposals: {stats.pending_proposals} · Embedded: {stats.with_embedding}/{stats.active}
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.25rem 0.85rem", fontFamily: "var(--font-mono)", fontSize: "11px", cursor: "pointer" }}
          >
            Close
          </button>
        </div>

        {/* Body */}
        <div style={{ padding: "1rem 1.25rem", overflowY: "auto", display: "flex", flexDirection: "column", gap: "0.75rem" }}>
          {notice && <div style={{ padding: "0.4rem 0.7rem", borderRadius: "0.5rem", backgroundColor: "var(--accent-safe-bg)", color: "var(--accent-safe)", fontSize: "11px", fontFamily: "var(--font-mono)" }}>{notice}</div>}
          {error && <div style={{ padding: "0.4rem 0.7rem", borderRadius: "0.5rem", backgroundColor: "var(--accent-risk-bg)", color: "var(--accent-risk)", fontSize: "11px", fontFamily: "var(--font-mono)" }}>{error}</div>}

          {/* Search & Filters */}
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.4rem", alignItems: "center" }}>
            <input
              aria-label="Search memories"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && handleSearch()}
              placeholder="Search memories..."
              style={{ flex: "1 1 14rem", border: "1px solid var(--border-hairline)", borderRadius: "9999px", padding: "0.35rem 0.8rem", fontSize: "12px", backgroundColor: "var(--bg-surface)" }}
            />
            <select
              aria-label="Search mode"
              value={searchMode}
              onChange={(e) => setSearchMode(e.target.value as "keyword" | "meaning")}
              style={{ border: "1px solid var(--border-hairline)", borderRadius: "9999px", padding: "0.3rem 0.6rem", fontSize: "11px", backgroundColor: "var(--bg-surface)" }}
            >
              <option value="keyword">Keyword (FTS5)</option>
              <option value="meaning">Meaning (Hybrid)</option>
            </select>
            <button type="button" onClick={handleSearch} style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", padding: "0.3rem 0.8rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}>
              Search
            </button>
            <select aria-label="Filter by kind" value={kindFilter} onChange={(e) => setKindFilter(e.target.value)} style={{ border: "1px solid var(--border-hairline)", borderRadius: "9999px", padding: "0.3rem 0.6rem", fontSize: "11px", backgroundColor: "var(--bg-surface)" }}>
              <option value="">All kinds</option>
              <option value="preference">Preference</option>
              <option value="fact">Fact</option>
              <option value="person">Person</option>
              <option value="project">Project</option>
              <option value="routine">Routine</option>
              <option value="other">Other</option>
            </select>
            <select aria-label="Filter by source" value={sourceFilter} onChange={(e) => setSourceFilter(e.target.value)} style={{ border: "1px solid var(--border-hairline)", borderRadius: "9999px", padding: "0.3rem 0.6rem", fontSize: "11px", backgroundColor: "var(--bg-surface)" }}>
              <option value="">All sources</option>
              <option value="user_said">user_said</option>
              <option value="proposed_accepted">proposed_accepted</option>
              <option value="chat_summary">chat_summary</option>
              <option value="dictation">dictation</option>
              <option value="imported">imported</option>
            </select>
            <label style={{ display: "flex", alignItems: "center", gap: "0.25rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}>
              <input type="checkbox" checked={pinnedOnly} onChange={(e) => setPinnedOnly(e.target.checked)} />
              Pinned
            </label>
          </div>

          {/* Add memory manually */}
          <div style={{ display: "flex", gap: "0.4rem", alignItems: "center" }}>
            <input
              aria-label="Add memory text"
              value={newText}
              onChange={(e) => setNewText(e.target.value)}
              placeholder="Add memory manually..."
              style={{ flex: 1, border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.35rem 0.6rem", fontSize: "12px", backgroundColor: "var(--bg-surface)" }}
            />
            <select value={newKind} onChange={(e) => setNewKind(e.target.value)} style={{ border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.35rem", fontSize: "11px", backgroundColor: "var(--bg-surface)" }}>
              <option value="fact">fact</option>
              <option value="preference">preference</option>
              <option value="person">person</option>
              <option value="project">project</option>
              <option value="routine">routine</option>
              <option value="other">other</option>
            </select>
            <button
              type="button"
              onClick={async () => {
                if (!newText.trim()) return;
                try {
                  await invoke("add_memory_full_cmd", { text: newText, kind: newKind, pinned: false });
                  setNewText("");
                  setNotice("Memory saved.");
                  refresh();
                } catch (e) {
                  setError(String(e));
                }
              }}
              style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.3rem 0.8rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}
            >
              Add
            </button>
            {selectedIds.length > 0 && (
              <button
                type="button"
                onClick={async () => {
                  const res = await invoke<{ code: string }>("bulk_delete_memories_cmd", { ids: selectedIds });
                  setDeleteCodePrompt({ code: res.code, ids: selectedIds });
                }}
                style={{ borderRadius: "9999px", border: "1px solid var(--accent-risk)", color: "var(--accent-risk)", backgroundColor: "var(--bg-surface)", padding: "0.3rem 0.8rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}
              >
                Delete Selected ({selectedIds.length})
              </button>
            )}
          </div>

          {/* Delete confirmation box */}
          {deleteCodePrompt && (
            <div style={{ padding: "0.6rem", borderRadius: "0.5rem", border: "1px solid var(--accent-risk)", backgroundColor: "var(--accent-risk-bg)", display: "flex", gap: "0.5rem", alignItems: "center", fontSize: "12px" }}>
              <span>Confirm deleting {deleteCodePrompt.ids.length} memory item(s). Enter code <strong>{deleteCodePrompt.code}</strong>:</span>
              <input
                aria-label="Delete confirmation code"
                value={deleteCodeInput}
                onChange={(e) => setDeleteCodeInput(e.target.value)}
                style={{ border: "1px solid var(--border-hairline)", borderRadius: "0.4rem", padding: "0.2rem 0.4rem", fontFamily: "var(--font-mono)", width: "6rem" }}
              />
              <button
                type="button"
                onClick={async () => {
                  try {
                    await invoke("bulk_delete_memories_cmd", {
                      ids: deleteCodePrompt.ids,
                      confirmationCode: deleteCodeInput.trim(),
                    });
                    setDeleteCodePrompt(null);
                    setDeleteCodeInput("");
                    setSelectedIds([]);
                    setNotice("Deleted.");
                    refresh();
                  } catch (e) {
                    setError(String(e));
                  }
                }}
                style={{ borderRadius: "9999px", backgroundColor: "var(--accent-risk)", color: "var(--text-on-accent)", padding: "0.25rem 0.7rem", fontSize: "11px" }}
              >
                Confirm Delete
              </button>
              <button type="button" onClick={() => setDeleteCodePrompt(null)}>Cancel</button>
            </div>
          )}

          {/* Memory List */}
          <div style={{ display: "flex", flexDirection: "column", gap: "0.4rem" }}>
            {memories.length === 0 ? (
              <div style={{ fontSize: "12px", color: "var(--text-muted)", padding: "1rem", textAlign: "center" }}>No memories match.</div>
            ) : (
              memories.map((m) => (
                <div key={m.id} style={{ backgroundColor: "var(--bg-surface)", border: "1px solid var(--border-hairline)", borderRadius: "0.75rem", padding: "0.6rem 0.8rem", display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: "0.5rem" }}>
                  <div style={{ display: "flex", gap: "0.5rem", alignItems: "flex-start", flex: 1 }}>
                    <input
                      type="checkbox"
                      checked={selectedIds.includes(m.id)}
                      onChange={(e) =>
                        setSelectedIds((prev) =>
                          e.target.checked ? [...prev, m.id] : prev.filter((x) => x !== m.id)
                        )
                      }
                    />
                    <div style={{ flex: 1 }}>
                      {editingId === m.id ? (
                        <div style={{ display: "flex", gap: "0.4rem" }}>
                          <input
                            aria-label="Edit memory text"
                            value={editingText}
                            onChange={(e) => setEditingText(e.target.value)}
                            style={{ flex: 1, border: "1px solid var(--border-hairline)", borderRadius: "0.4rem", padding: "0.2rem 0.4rem", fontSize: "12px" }}
                          />
                          <button
                            type="button"
                            onClick={async () => {
                              await invoke("update_memory_cmd", { id: m.id, text: editingText });
                              setEditingId(null);
                              refresh();
                            }}
                            style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", padding: "0.15rem 0.6rem", fontSize: "11px" }}
                          >
                            Save
                          </button>
                          <button type="button" onClick={() => setEditingId(null)} style={{ fontSize: "11px" }}>Cancel</button>
                        </div>
                      ) : (
                        <div style={{ fontSize: "13px", color: "var(--text-primary)" }}>{m.text}</div>
                      )}
                      <div style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--text-muted)", marginTop: "0.2rem" }}>
                        {m.kind || m.category} · {m.source || "user_said"} · {m.created_at.slice(0, 10)}
                      </div>
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: "0.3rem" }}>
                    <button
                      type="button"
                      title="Pin/Unpin"
                      onClick={async () => {
                        await invoke("pin_memory_cmd", { id: m.id, pinned: !m.pinned });
                        refresh();
                      }}
                      style={{ border: "1px solid var(--border-hairline)", borderRadius: "9999px", padding: "0.1rem 0.45rem", fontSize: "11px", backgroundColor: m.pinned ? "var(--accent-safe-bg)" : "var(--bg-surface)" }}
                    >
                      {m.pinned ? "★" : "☆"}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setEditingId(m.id);
                        setEditingText(m.text);
                      }}
                      style={{ border: "1px solid var(--border-hairline)", borderRadius: "9999px", padding: "0.1rem 0.5rem", fontSize: "10px", backgroundColor: "var(--bg-surface)" }}
                    >
                      Edit
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        const h = await invoke<MemoryEntryItem[]>("get_memory_history_cmd", { id: m.id });
                        setHistoryRows(h);
                      }}
                      style={{ border: "1px solid var(--border-hairline)", borderRadius: "9999px", padding: "0.1rem 0.5rem", fontSize: "10px", backgroundColor: "var(--bg-surface)" }}
                    >
                      History
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        const res = await invoke<{ code: string }>("bulk_delete_memories_cmd", { ids: [m.id] });
                        setDeleteCodePrompt({ code: res.code, ids: [m.id] });
                      }}
                      style={{ border: "1px solid var(--accent-risk)", color: "var(--accent-risk)", borderRadius: "9999px", padding: "0.1rem 0.5rem", fontSize: "10px", backgroundColor: "var(--bg-surface)" }}
                    >
                      Delete
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>

          {historyRows && (
            <div style={{ padding: "0.6rem", border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", backgroundColor: "var(--bg-surface)", fontSize: "11px" }}>
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <strong>Superseded History</strong>
                <button type="button" onClick={() => setHistoryRows(null)}>Close</button>
              </div>
              {historyRows.map((h) => (
                <div key={h.id} style={{ marginTop: "0.25rem", fontFamily: "var(--font-mono)" }}>
                  #{h.id} ({h.created_at.slice(0, 10)}): {h.text} {h.superseded_by ? `[superseded by #${h.superseded_by}]` : "[active]"}
                </div>
              ))}
            </div>
          )}

          {/* Export / Import */}
          <div style={{ borderTop: "1px solid var(--border-hairline)", paddingTop: "0.75rem", display: "flex", flexDirection: "column", gap: "0.4rem" }}>
            <div style={{ display: "flex", gap: "0.4rem" }}>
              <button
                type="button"
                onClick={async () => {
                  const j = await invoke<string>("export_memories_json_cmd");
                  setExportJson(j);
                }}
                style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.25rem 0.7rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}
              >
                Export JSON
              </button>
              <button
                type="button"
                onClick={async () => {
                  try {
                    const prev = await invoke<typeof importPreview>("preview_memories_import_cmd", { rawJson: importJson });
                    setImportPreview(prev);
                    setError(null);
                  } catch (e) {
                    setError(String(e));
                  }
                }}
                style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.25rem 0.7rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}
              >
                Preview Import
              </button>
              {importPreview && importPreview.to_import > 0 && (
                <button
                  type="button"
                  onClick={async () => {
                    const count = await invoke<number>("apply_memories_import_cmd", { rawJson: importJson });
                    setImportPreview(null);
                    setNotice(`Imported ${count} memories.`);
                    refresh();
                  }}
                  style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", padding: "0.25rem 0.7rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}
                >
                  Apply Import ({importPreview.to_import})
                </button>
              )}
            </div>
            {exportJson && <textarea readOnly value={exportJson} rows={2} style={{ fontSize: "10px", fontFamily: "var(--font-mono)", border: "1px solid var(--border-hairline)", borderRadius: "0.4rem", padding: "0.3rem" }} />}
            <textarea
              aria-label="Import memories JSON"
              value={importJson}
              onChange={(e) => setImportJson(e.target.value)}
              placeholder="Paste exported memory JSON to preview & import..."
              rows={2}
              style={{ fontSize: "10px", fontFamily: "var(--font-mono)", border: "1px solid var(--border-hairline)", borderRadius: "0.4rem", padding: "0.3rem", backgroundColor: "var(--bg-surface)" }}
            />
            {importPreview && (
              <div style={{ fontSize: "11px", fontFamily: "var(--font-mono)", color: "var(--accent-safe)" }}>
                Ready to import: {importPreview.to_import} · Skipped duplicates: {importPreview.skipped_duplicates} · Skipped secrets: {importPreview.skipped_refused}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
