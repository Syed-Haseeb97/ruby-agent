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
      className="fixed inset-0 z-45 bg-black/55 backdrop-blur-sm flex items-center justify-center p-4 font-sans text-fg"
    >
      <div className="bg-elevated border border-line-strong rounded-2xl float-shadow w-[58rem] max-w-[96vw] max-h-[90vh] flex flex-col overflow-hidden">
        {/* Header & Stats */}
        <div className="px-5 py-4 bg-panel border-b border-line flex justify-between items-center">
          <div>
            <h2 className="font-sans text-xl font-semibold m-0 text-fg">
              Memory
            </h2>
            <div className="font-mono text-[11px] text-muted mt-1">
              Total: {stats.active} active ({stats.total} total) · Pinned: {stats.pinned} · Pending proposals: {stats.pending_proposals} · Embedded: {stats.with_embedding}/{stats.active}
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="border border-line bg-elevated text-fg rounded-lg px-3.5 py-1.5 font-mono text-[11px] cursor-pointer hover:border-line-strong transition-colors"
          >
            Close
          </button>
        </div>

        {/* Body */}
        <div className="p-5 overflow-y-auto flex flex-col gap-3 bg-bg">
          {notice && <div className="px-3 py-1.5 rounded-lg border border-add/40 bg-add/15 text-add text-[11px] font-mono">{notice}</div>}
          {error && <div className="px-3 py-1.5 rounded-lg border border-del/40 bg-del/15 text-del text-[11px] font-mono">{error}</div>}

          {/* Search & Filters */}
          <div className="flex flex-wrap gap-1.5 items-center">
            <input
              aria-label="Search memories"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && handleSearch()}
              placeholder="Search memories..."
              className="flex-1 min-w-[14rem] bg-surface border border-line rounded-lg px-3 py-1.5 text-xs text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
            />
            <select
              aria-label="Search mode"
              value={searchMode}
              onChange={(e) => setSearchMode(e.target.value as "keyword" | "meaning")}
              className="bg-surface border border-line rounded-lg px-2.5 py-1.5 text-[11px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
            >
              <option value="keyword">Keyword (FTS5)</option>
              <option value="meaning">Meaning (Hybrid)</option>
            </select>
            <button type="button" onClick={handleSearch} className="bg-accent text-bg rounded-lg px-3.5 py-1.5 text-[11px] font-mono font-medium">
              Search
            </button>
            <select aria-label="Filter by kind" value={kindFilter} onChange={(e) => setKindFilter(e.target.value)} className="bg-surface border border-line rounded-lg px-2.5 py-1.5 text-[11px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55">
              <option value="">All kinds</option>
              <option value="preference">Preference</option>
              <option value="fact">Fact</option>
              <option value="person">Person</option>
              <option value="project">Project</option>
              <option value="routine">Routine</option>
              <option value="other">Other</option>
            </select>
            <select aria-label="Filter by source" value={sourceFilter} onChange={(e) => setSourceFilter(e.target.value)} className="bg-surface border border-line rounded-lg px-2.5 py-1.5 text-[11px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55">
              <option value="">All sources</option>
              <option value="user_said">user_said</option>
              <option value="proposed_accepted">proposed_accepted</option>
              <option value="chat_summary">chat_summary</option>
              <option value="dictation">dictation</option>
              <option value="imported">imported</option>
            </select>
            <label className="flex items-center gap-1 text-[11px] font-mono text-fg-soft cursor-pointer">
              <input type="checkbox" checked={pinnedOnly} onChange={(e) => setPinnedOnly(e.target.checked)} className="accent-accent" />
              Pinned
            </label>
          </div>

          {/* Add memory manually */}
          <div className="flex gap-1.5 items-center">
            <input
              aria-label="Add memory text"
              value={newText}
              onChange={(e) => setNewText(e.target.value)}
              placeholder="Add memory manually..."
              className="flex-1 bg-surface border border-line rounded-lg px-2.5 py-1.5 text-xs text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
            />
            <select value={newKind} onChange={(e) => setNewKind(e.target.value)} className="bg-surface border border-line rounded-lg px-2 py-1.5 text-[11px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55">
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
              className="border border-line bg-elevated text-fg rounded-lg px-3.5 py-1.5 text-[11px] font-mono hover:border-line-strong"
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
                className="border border-del/40 text-del bg-elevated rounded-lg px-3.5 py-1.5 text-[11px] font-mono"
              >
                Delete Selected ({selectedIds.length})
              </button>
            )}
          </div>

          {/* Delete confirmation box */}
          {deleteCodePrompt && (
            <div className="p-2.5 rounded-lg border border-del/40 bg-del/15 flex gap-2 items-center text-xs text-fg">
              <span>Confirm deleting {deleteCodePrompt.ids.length} memory item(s). Enter code <strong>{deleteCodePrompt.code}</strong>:</span>
              <input
                aria-label="Delete confirmation code"
                value={deleteCodeInput}
                onChange={(e) => setDeleteCodeInput(e.target.value)}
                className="bg-surface border border-line rounded-lg px-2 py-1 font-mono text-fg w-24 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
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
                className="bg-del text-bg rounded-lg px-3 py-1 text-[11px] font-medium"
              >
                Confirm Delete
              </button>
              <button type="button" onClick={() => setDeleteCodePrompt(null)} className="border border-line bg-elevated text-fg rounded-lg px-2.5 py-1 text-[11px]">Cancel</button>
            </div>
          )}

          {/* Memory List */}
          <div className="flex flex-col gap-1.5">
            {memories.length === 0 ? (
              <div className="text-xs text-muted p-4 text-center">No memories match.</div>
            ) : (
              memories.map((m) => (
                <div key={m.id} className="bg-surface border border-line rounded-xl px-3.5 py-2.5 flex justify-between items-start gap-2">
                  <div className="flex gap-2 items-start flex-1">
                    <input
                      type="checkbox"
                      checked={selectedIds.includes(m.id)}
                      onChange={(e) =>
                        setSelectedIds((prev) =>
                          e.target.checked ? [...prev, m.id] : prev.filter((x) => x !== m.id)
                        )
                      }
                      className="accent-accent mt-0.5"
                    />
                    <div className="flex-1">
                      {editingId === m.id ? (
                        <div className="flex gap-1.5">
                          <input
                            aria-label="Edit memory text"
                            value={editingText}
                            onChange={(e) => setEditingText(e.target.value)}
                            className="flex-1 bg-surface border border-line rounded-lg px-2 py-1 text-xs text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
                          />
                          <button
                            type="button"
                            onClick={async () => {
                              await invoke("update_memory_cmd", { id: m.id, text: editingText });
                              setEditingId(null);
                              refresh();
                            }}
                            className="bg-accent text-bg rounded-lg px-2.5 py-1 text-[11px] font-medium"
                          >
                            Save
                          </button>
                          <button type="button" onClick={() => setEditingId(null)} className="border border-line bg-elevated text-fg rounded-lg px-2.5 py-1 text-[11px]">Cancel</button>
                        </div>
                      ) : (
                        <div className="text-[13px] text-fg">{m.text}</div>
                      )}
                      <div className="font-mono text-[10px] text-muted mt-1">
                        {m.kind || m.category} · {m.source || "user_said"} · {m.created_at.slice(0, 10)}
                      </div>
                    </div>
                  </div>
                  <div className="flex gap-1.5">
                    <button
                      type="button"
                      title="Pin/Unpin"
                      onClick={async () => {
                        await invoke("pin_memory_cmd", { id: m.id, pinned: !m.pinned });
                        refresh();
                      }}
                      className={`border rounded-lg px-2 py-0.5 text-[11px] ${m.pinned ? "border-add/40 bg-add/15 text-add" : "border-line bg-elevated text-fg"}`}
                    >
                      {m.pinned ? "★" : "☆"}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setEditingId(m.id);
                        setEditingText(m.text);
                      }}
                      className="border border-line bg-elevated text-fg rounded-lg px-2 py-0.5 text-[10px]"
                    >
                      Edit
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        const h = await invoke<MemoryEntryItem[]>("get_memory_history_cmd", { id: m.id });
                        setHistoryRows(h);
                      }}
                      className="border border-line bg-elevated text-fg rounded-lg px-2 py-0.5 text-[10px]"
                    >
                      History
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        const res = await invoke<{ code: string }>("bulk_delete_memories_cmd", { ids: [m.id] });
                        setDeleteCodePrompt({ code: res.code, ids: [m.id] });
                      }}
                      className="border border-del/40 text-del bg-elevated rounded-lg px-2 py-0.5 text-[10px]"
                    >
                      Delete
                    </button>
                  </div>
                </div>
              ))
            )}
          </div>

          {historyRows && (
            <div className="p-2.5 border border-line rounded-lg bg-surface text-[11px] text-fg">
              <div className="flex justify-between">
                <strong>Superseded History</strong>
                <button type="button" onClick={() => setHistoryRows(null)} className="border border-line bg-elevated text-fg rounded-lg px-2 py-0.5 text-[10px]">Close</button>
              </div>
              {historyRows.map((h) => (
                <div key={h.id} className="mt-1 font-mono text-fg-soft">
                  #{h.id} ({h.created_at.slice(0, 10)}): {h.text} {h.superseded_by ? `[superseded by #${h.superseded_by}]` : "[active]"}
                </div>
              ))}
            </div>
          )}

          {/* Export / Import */}
          <div className="border-t border-line pt-3 flex flex-col gap-1.5">
            <div className="flex gap-1.5">
              <button
                type="button"
                onClick={async () => {
                  const j = await invoke<string>("export_memories_json_cmd");
                  setExportJson(j);
                }}
                className="border border-line bg-elevated text-fg rounded-lg px-3 py-1 text-[11px] font-mono"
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
                className="border border-line bg-elevated text-fg rounded-lg px-3 py-1 text-[11px] font-mono"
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
                  className="bg-accent text-bg rounded-lg px-3 py-1 text-[11px] font-mono font-medium"
                >
                  Apply Import ({importPreview.to_import})
                </button>
              )}
            </div>
            {exportJson && <textarea readOnly value={exportJson} rows={2} className="text-[10px] font-mono bg-surface border border-line rounded-lg p-1.5 text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55" />}
            <textarea
              aria-label="Import memories JSON"
              value={importJson}
              onChange={(e) => setImportJson(e.target.value)}
              placeholder="Paste exported memory JSON to preview & import..."
              rows={2}
              className="text-[10px] font-mono bg-surface border border-line rounded-lg p-1.5 text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
            />
            {importPreview && (
              <div className="text-[11px] font-mono text-add">
                Ready to import: {importPreview.to_import} · Skipped duplicates: {importPreview.skipped_duplicates} · Skipped secrets: {importPreview.skipped_refused}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
