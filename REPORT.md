# Ruby Memory System Upgrade — Report

## Summary
- **Part A (Schema & Validation)**:
  - `crates/ruby-memory/src/lib.rs`: Added versioned `schema_migrations` (v1 -> v2) preserving existing rows, `MemoryKind`, `MemorySource`, `pinned`, `updated_at`, `last_used_at`, `use_count`, `superseded_by`, `embedding` (`BLOB`), `embedding_model`, `memory_proposals`, `memory_suppressions`, and `embedding_cache` tables. Extended `validate_memory_text` for payment cards (Luhn), OTPs, Aadhaar-like 12-digit IDs, and PAN-like IDs.
- **Part B (Proposed Memories & Explicit Commands)**:
  - `crates/ruby-core/src/memory_manager.rs`: Background extraction from USER messages only (JSON schema validated, max 2 candidates, 24h expiry, suppression rules, contradiction/supersede proposals, daily cap), plus explicit commands (`remember that ...`, `forget that`, `forget everything about X`, `what do you remember about X`).
- **Part C (Recall by Meaning & Embeddings)**:
  - `crates/ruby-core/src/memory_manager.rs`: `EmbeddingProvider` trait, `GeminiEmbeddingProvider` with SHA-256 SQLite cache & batching, low-priority resumable `backfill_embeddings_batch`, hybrid FTS5 + cosine + pin + recency recall (max 5 items, hard 400-token budget, passive-data warning, keyword fallback on embedding failure).
  - 10,000-row FTS5 keyword retrieval benchmark (`test_huge_store_10k_rows_keyword_under_50ms`) verified `< 50 ms`.
- **Part D (Conversation Summaries & Private Chat)**:
  - `generate_and_store_session_summary` (`kind=other, source=chat_summary`), blocked when `private_chat` or `touched_denylist`, 90-day retention with monthly digest rollup (`rollup_old_summaries`), and `recall_summaries_by_query`.
- **Part E (Editorial Console Memory Screen)**:
  - `crates/ruby-desktop/frontend/src/MemoryPanel.tsx`, `ConsoleView.tsx`, `SettingsPanel.tsx`: Full Memory screen (keyword/meaning search, kind/source/pinned filters, pin star, inline edit, confirmation-gated delete, superseded history, manual add, bulk delete, Export/Import JSON with preview diff), static Proposal card (`Save / Edit / No / Never ask about this`), static `Private chat` toggle, collapsed `"Memories used (n)"` disclosure, and Settings controls + DB path/size + `"Open folder"`.
- **Part F (Safety & Privacy)**:
  - `WriteOrigin` enforcement (`ExplicitUserCommand | AcceptedProposal | ChatSummary` only), Telegram `/wipe` refused as desktop-only, and `log_memory_event` logs IDs/counts/timings only (never memory text).

---

## Verified vs. Not-Verified Table

| Item | Status | Evidence / Reason |
|---|---|---|
| `cargo fmt --all -- --check` | **VERIFIED** | `docs/evidence/memory/fmt_raw.txt` (`fmt_exit=0`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **VERIFIED** | `docs/evidence/memory/clippy_raw.txt` (`clippy_exit=0`) |
| `cargo test --workspace` | **VERIFIED** | `docs/evidence/memory/cargo_test_raw.txt` (`test_exit=0`) |
| `vitest` & `vite build` | **VERIFIED** | `docs/evidence/memory/vitest_raw.txt` (22/22 passed; `vite build` succeeded) |
| Schema migration v1->v2, 10k-row <50ms, proposals, hybrid recall, private chat, privacy log | **VERIFIED (Fakes/Mocks)** | `ruby_memory::tests::*`, `ruby_core::memory_manager::tests::*` |
| Live Gemini embeddings, live proposal extraction, Console UI click-through, Telegram phone | **UNVERIFIED-ON-DEVICE** | Requires live keys & Windows session; see `docs/MEMORY_CHECKLIST.md` |

---

## WHAT WAS NOT DONE
1. **30-minute idle timer auto-trigger**: `summarize_session_now_cmd` and `generate_and_store_session_summary` are wired and tested, while a live 30-minute wall-clock idle daemon timer was not exercised on-device.
2. **Telegram inline proposal push**: Telegram `/wipe` refusal and confirmation rules are wired; pushing desktop-extracted proposals to Telegram as interactive inline messages awaits live bot testing.
3. **`git push` & installer build**: Omitted per explicit instructions.
