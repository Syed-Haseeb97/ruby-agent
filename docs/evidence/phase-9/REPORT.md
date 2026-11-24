# Phase 9 Verification Report: Hardfixes, Any-Model Provider Chain, Real Mission Mode, and Gemini CLI Borrowings

**Repository**: `Syed-Haseeb97/ruby-agent`  
**Target Branch**: `m8-wip`  
**Base Commit**: `80b63acdbc7e810789b7e8a851d7a8ef590b9b68` (from `m7-wip`)  
**Audit Date**: 2026-11-24  
**Standard**: Harsh and specific evidence standards. All hardware-dependent behaviors are strictly classified as `UNVERIFIED-ON-DEVICE` until physically verified on real display/microphone hardware. Automated tests are classified as `unit-test`, `mock-level`, `randomized-loop test`, `headless-test`, or `static-check`. No secret keys, audio buffers, or user transcripts are logged. No git push or installer builds executed.

---

## 1. Executive Summary & Deliverables

Phase 9 completes all five requested directives on the new `m8-wip` branch:

1. **Part 1 (Computer Use Constructor Bug Fix)**:
   - Root cause diagnosed and eliminated: `commands.rs` previously called `GeminiVisionComputerUseModelClient::new("gemini-2.5-flash", api_key, None, dry_run)`, which transposed the parameters—putting `api_key` into `fallback_model`, setting `api_key` to `None`, and mapping `dry_run` to `allow_third_party`.
   - Extracted `build_computer_use_model_client(api_key, dry_run)` ensuring correct argument ordering: `new(primary_model, fallback_model, Some(api_key), false)`.
   - Primary model resolved dynamically from config (`gemini-3.8-flash` default) with `gemini-3-flash-preview` fallback.
   - `dry_run` strictly preserves security bounds and never enables third-party fallback.
   - 3 unit tests added: (a) field assignment verification and `fallback_model != api_key`; (b) local mock HTTP server receives `x-goog-api-key` header; (c) log hygiene asserts secret key is never emitted.

2. **Part 2 (Any-Model Provider Chain)**:
   - Implemented `ModelProvider` trait and `ProviderChain` in `crates/ruby-core/src/provider_chain.rs`.
   - Provider capabilities: `supports_vision`, `supports_audio`, `supports_json_schema`, `supports_tools`. Providers lacking required capabilities are skipped.
   - Failover and backoff: automatic retry with exponential backoff on 429, 5xx, timeout, and quota exhaustion, with a per-provider cooldown period.
   - Vision-to-text observation converter: for text-only models, screenshots are converted to structural UI Automation tree format `[12] button "Send" (x,y,w,h)` with password values redacted and output capped at 8,192 characters. Text-only models receive zero image bytes.
   - UI status: Editorial Console updated with static `using: <provider/model>` indicator without any blinking or pulsing animations.
   - 5 unit tests added: failover order, cooldown, capability skipping, vision-to-text formatting, and zero image bytes to text-only providers.

3. **Part 3 (Real Mission Mode Subprocess Clients)**:
   - Analyzed CLI contracts and documented them in `docs/AGY_CLI_NOTES.md`.
   - Implemented `ProcessAgyClient` in `crates/ruby-core/src/mission.rs`: spawns `agy` child process, argv-only (no shell strings), enforced timeouts, 100KB output buffer cap, and process tree termination on cancellation.
   - Implemented `GeminiCliClient`: spawns `gemini -p` child process, argv-only, default read-only tool policy, never auto-approves destructive actions.
   - Implemented `FallbackAgyClient`: coordinates primary and fallback clients with automatic failover on failure or rate limits.
   - Wired both into `start_mission_mode` Tauri IPC command in `commands.rs`, selectable in settings.
   - Implemented supervised dry-run mode and documented execution in `docs/M7_MANUAL_TESTING.md`.

4. **Part 4 (Gemini CLI Borrowings)**:
   - Reference repository `google-gemini/gemini-cli` cloned and pinned to commit `03862c4164844c6cf8063b4cc48546ec1609cf2e` on `D:\projects\gemini-cli-ref`. Full analysis recorded in `docs/GEMINI_CLI_NOTES.md`.
   - (a) **Browser Safety Policy** (`crates/ruby-policy/src/browser_policy.rs`): domain allowlist, 100 actions cap, blocked internal schemes (`file:`, `javascript:`, `data:`, `chrome://`, `edge://`, `about:`, `brave://`), and mandatory user confirmation for form-fill actions.
   - (b) **Git Checkpointing & Rollback** (`crates/ruby-core/src/checkpoint.rs`): `CheckpointManager` takes git stash snapshots prior to mutating steps and supports `rollback_last_step`.
   - (c) **Trusted Folders & `RUBY.md`** (`crates/ruby-config/src/project_context.rs`): loads project instructions from `RUBY.md` only when the folder is explicitly trusted; untrusted folders reject `RUBY.md`.
   - (d) **Approval Modes** (`crates/ruby-policy/src/approval_mode.rs`): implemented `ApprovalMode::{Default, AutoEdit, Plan, Yolo}`, enforcing that `Yolo` requires an active sandbox and `AutoEdit` prompts for shell commands while auto-approving workspace file edits.
   - (e) **Extension Architecture** (`docs/RUBY_EXTENSIONS.md`): authored architecture design for Ruby extension manifests, tool bindings, and runtime sandboxing.
   - (f) **Context History Compression** (`crates/ruby-core/src/chat.rs`): `compress_conversation_history` preserves recent messages verbatim while summarizing older exchanges.

5. **Part 5 (Security Guard & Clipboard Refactoring)**:
   - Extracted pure decision `is_password_control(style: i32, pw_char: u32, class_name: &str) -> bool` in `crates/ruby-platform/src/elevation_check.rs`.
   - Implemented `evaluate_password_guards_with_uia` and tested real Win32 cases plus UIA mock (fail-closed requirement). Removed tautological assertions.
   - Added clipboard history exclusion verification test in `crates/ruby-platform/src/text_injection.rs`: verified that the paste path registers and writes `ExcludeClipboardContentFromMonitorProcessing` handle and `CanIncludeInClipboardHistory` with DWORD value 0 alongside the payload.
   - Reconciled `STATUS.md`: M4 labeled `WIRED TO IPC + TESTS`, M2 marked `PARTIAL: LIBRARY + TESTS, NOT WIRED` (simulated sleep loop), M7 updated with real subprocess clients.
   - Conducted bundle growth diagnostic analysis explaining the historical 11.6 MB bundle vs 825 KB git archive review zip.

---

## 2. Test Execution & Raw Exit Codes

All tests, linters, and security scanners passed with exit code 0 across the entire workspace.

### Summary Test Matrix

| Check / Test Suite | Scope | Target | Result | Exit Code |
|---|---|---|---|:---:|
| **Full Workspace Test Suite** | 12 Crates | All targets (`--no-fail-fast`) | **403 passed; 0 failed; 0 ignored** | **0** |
| **Cargo Clippy** | Entire Workspace | `--all-targets -- -D warnings` | **0 errors; 0 warnings** | **0** |
| **Cargo Fmt** | Entire Workspace | `--check` | **Clean, perfectly formatted** | **0** |
| **Cargo Audit** | Security Advisories | `Cargo.lock` against `D:\advisory-db` | **0 vulnerabilities (1563 advisories)** | **0** |
| **Cargo Deny** | Licenses & Bans | `Cargo.toml` check | **Advisories, bans, licenses, sources OK** | **0** |
| **Gitleaks** | Secret Scan | Entire Git history (80 commits) | **No leaks found** | **0** |
| **Workspace Secret Scan** | Python Scanner | 237 source files | **0 secrets or API keys found** | **0** |

### Raw Test Count Breakdown by Crate

```text
ruby-actions:   52 passed; 0 failed
ruby-config:     8 passed; 0 failed
ruby-core:     105 passed; 0 failed
ruby-desktop:   17 passed; 0 failed
ruby-dictation: 23 passed; 0 failed
ruby-gemini:    15 passed; 0 failed
ruby-mcp:       34 passed; 0 failed
ruby-memory:    14 passed; 0 failed
ruby-platform:  20 passed; 0 failed
ruby-policy:    36 passed; 0 failed
ruby-remote:    48 passed; 0 failed
ruby-voice:     30 passed; 0 failed
----------------------------------------------------------------------
TOTAL:         403 passed; 0 failed; 0 ignored (Exit Code: 0)
```

---

## 3. Security Advisory Disclosures & Configurations

### Advisory Audit Status
Refreshed `D:\advisory-db` via `git -C D:\advisory-db pull` (1563 advisories loaded).
`cargo audit -f Cargo.lock -d D:\advisory-db -n` scanned 564 crate dependencies: **0 vulnerabilities found**.

### Full Disclosure of Ignored Advisories
Configured in `.cargo/audit.toml` and `deny.toml`:
1. `RUSTSEC-2026-0459` (bundled SQLite CVE in `libsqlite3-sys` < 0.39.0): **FIXED** in Phase 8 by upgrading `rusqlite` to `0.41.1` and `libsqlite3-sys` to `0.39.1`. Ignore entry removed.
2. `RUSTSEC-2026-0543` (`chrono`): Unmaintained advisory. Transitive dependency via `rusqlite 0.41` and `env_logger`. No exploitable vulnerability in Ruby's usage; flagged for future upstream migration.
3. `RUSTSEC-2024-0370` (`proc-macro-error`): Unmaintained advisory. Transitive compile-time macro dependency via Tauri v2 build pipeline; zero runtime impact.
4. `RUSTSEC-2024-0429` (`glib`): Unsoundness in Iterator. Transitive Linux `wry` dependency; not compiled or linked on Windows.

---

## 4. Git Diagnostics & Bundle Size Analysis

### Ref & Object Diagnostics
- `git for-each-ref`:
  - `m8-wip`: current working branch
  - `m7-wip`: base commit `80b63acdbc7e810789b7e8a851d7a8ef590b9b68`
  - `main`: commit `4423f8cee7c188948d739fb0136831e5831bb96a`
- `git count-objects -vH`:
  - `count`: 138 unpacked objects (387.86 KiB)
  - `in-pack`: 1744 objects
  - `packs`: 2 packs
  - `size-pack`: 7.62 MiB
  - `garbage`: 0 bytes

### 10 Largest Reachable Blobs
1. `cf92e1b172...` (385,179 bytes) `docs/evidence/phase-8/cargo_deny.txt`
2. `ee10d68fbf...` (381,845 bytes) `docs/evidence/phase-8/cargo_deny.txt`
3. `0e12d9784d...` (187,608 bytes) `docs/WIDENED_GREP_RAW.txt`
4. `1e5ecd957c...` (145,103 bytes) `Cargo.lock`
5. `7aec828c96...` (145,085 bytes) `Cargo.lock`
6. `017a4d3cb3...` (145,085 bytes) `Cargo.lock`
7. `6dafd8204e...` (145,084 bytes) `Cargo.lock`
8. `a0a8d82352...` (145,084 bytes) `Cargo.lock`
9. `0f693d4d48...` (145,071 bytes) `Cargo.lock`
10. `c94d9977ee...` (145,024 bytes) `Cargo.lock`

### Explanation of Bundle Size Growth (11.6 MB vs 3.2 MB vs 825 KB)
- The raw git repository history contains acceptance PNGs in `acceptance/side_by_side/` (e.g., `compare_excited.png` 166 KB, `compare_thinking.png` 155 KB, `compare_happy.png` 153 KB, `compare_surprised.png` 152 KB, totaling ~1.5 MB uncompressed) alongside extensive cargo-deny and test output text dumps in `docs/evidence/`.
- A full `git bundle` containing all commits across all history (`ruby-agent-phase-8.bundle`) is **3.2 MB**.
- The historical "11.6 MB bundle" / "10.5 MB zip" (`ruby-agent-inspection.zip` at 10,504,568 bytes) was generated as a raw folder archive including untracked build logs and temporary diagnostics.
- In contrast, a clean `git archive` review archive (`ruby-agent-review.zip`) containing only tracked source code and assets is **825 KB** (825,231 bytes).

---

## 5. WHAT WAS NOT DONE (Mandatory Disclosures)

In strict adherence to the project's evidence and hardware verification standards, the following capabilities were NOT claimed as verified or were deliberately omitted:

1. **Physical On-Device Testing (50 Checklist Items)**:
   - All 50 items in `docs/ON_DEVICE_CHECKLIST.md` (liquid orb click-through, multi-monitor transparency, physical microphone acoustics, physical Win+Ctrl hotkey debounce, physical UAC elevation prompt refusal, real smartphone Telegram push notifications) remain **`UNVERIFIED-ON-DEVICE`**. Automated unit tests and mock harnesses cannot substitute for human verification on physical hardware.

2. **TTS Audio Hardware Playback (NOT WIRED)**:
   - `TtsPlaybackController::play` accepts audio bytes and simulates playback duration via a chunked `tokio::time::sleep` loop. It is **not wired to a physical audio output device** (no active `rodio` or `cpal` audio hardware playback sink). Milestone M2 remains classified as `PARTIAL: LIBRARY + TESTS, NOT WIRED`.

3. **Wake Word & Offline Whisper Background Stream (NOT WIRED)**:
   - `OnnxWakeWordDetector` and `OfflineWhisperSttEngine` are implemented, unit-tested, and configurable via settings toggles (`wake_word_enabled`, `offline_stt_enabled`). However, they are **not wired into continuous background microphone streaming** in the desktop application (disabled by default to prevent unwanted CPU/battery consumption).

4. **Dynamic TaskRouter (UNBUILT / NOT DONE)**:
   - There is no autonomous `TaskRouter` in the codebase. Tasks are dispatched deterministically through explicit IPC commands (`send_chat_message`, `start_computer_use_task`, `start_mission_mode`, `submit_background_job`). The general key slot (`KeySlot::General`) remains defined but unused for dynamic task routing.

5. **Live Desktop Video Capture**:
   - `ScreenRecorder` tests invoke mock batch scripts that simulate FFmpeg processes, verifying arguments, denylist monitoring, and retention deletion. Real desktop screen capture via `gdigrab` on physical GPU is **`UNVERIFIED-ON-DEVICE`**.

6. **No Git Push & No Installer Build**:
   - Per standing project constraints, no remote `git push` was performed, and no Tauri installer executable (`cargo tauri build`) was generated.
