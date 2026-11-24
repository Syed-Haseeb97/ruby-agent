# Phase 5 (M5) Verification Report: Mode B Background Tasks

**Target Branch:** `m5-wip`  
**Base Commit:** `79d315aace6a6c5820ed292b4fccb183f4f85857` (from `m4-wip`)  
**Standard:** Local-only verification. All claims strictly distinguished between `unit-test`, `mock-level`, `property-test`, `headless-test`, `static-check`, `doc-only`, and `UNVERIFIED-ON-DEVICE`. No simulated hardware claims.

---

## 1. Architectural Summary & Delivered Features

### A. Action Hierarchy & GUI Rejection in Mode B
- Implemented `ActionTier` hierarchy in `crates/ruby-core/src/action_hierarchy.rs`:
  - **Tier 1 (`OsFileProcess`)**: Shell commands, git, build tools, filesystem operations.
  - **Tier 2 (`AppApi`)**: REST APIs, SQLite databases, cloud services.
  - **Tier 3 (`BrowserAutomation`)**: Headless browser actions, page scraping, DOM queries.
  - **Tier 4 (`GuiComputerUse`)**: Mouse cursor manipulation, clicks, keystrokes, UIA tree navigation.
- Mode B supervisor strictly validates all task goals before execution. Any task requiring Tier 4 GUI interaction is refused with `CoreError::GuiIsolationRequired` (`GUI_ISOLATION_REQUIRED`), preventing background tasks from hijacking the user's cursor or active window.

### B. Execution Backends & Isolation Boundaries
- Extended `ExecutionBackend` trait with `execute_browser_action` and `backend_name`:
  - `LocalToolBackend`: Executes local allowlisted tools, validated shell commands with Job Object process-tree isolation, and headless browser scraping.
  - `WindowsSandboxBackend`: Containerized Windows Sandbox execution stubbed behind `ExecutionBackend` trait, returning structured error marked `UNVERIFIED-ON-DEVICE`.
  - `VMBackend`: Hyper-V / MicroVM execution stubbed behind `ExecutionBackend` trait, returning structured error marked `UNVERIFIED-ON-DEVICE`.

### C. Concurrency Limit & Queue Serialization
- Configured `BackgroundTaskSupervisor` with default `max_concurrent_jobs: 1` per desktop environment.
- Ensures multiple background tasks queue cleanly without competing for process handles, CPU, or filesystem locks.

### D. Independent Task Verification Step
- Implemented `verify_step_execution` in `ActionHierarchyResolver`:
  - File writes are re-read and payload-validated before a step is marked successful.
  - Browser actions verify non-null and non-empty responses.
  - Shell commands check exit codes and execution output before completion.
- Task lifecycle emits `TaskStatus::Verifying` prior to `TaskStatus::Completed`.

### E. Frontend Mode Switcher & Non-Intrusive Notifications
- Updated `crates/ruby-desktop/frontend/src/ConsoleView.tsx`:
  - Clean segmented control: `[ Live Operator (Mode A) | Background Tasks (Mode B) ]`.
  - Added real-time listener for Tauri `background_task_event` emitting non-intrusive status pills.
  - Strict compliance with Warm Archival Paper & Hairline Aesthetics (`#F5F3EE` background, `#C8C2B5` 1px borders, `#16181D` text).
  - Strict prohibition on blinking/pulsing animations (all capsules, indicators, and pills are completely static).

---

## 2. Test Execution Summary

### Workspace Rust Tests
- Command: `cargo test --workspace --no-fail-fast`
- Raw log: `docs/evidence/phase-5/workspace_test_raw.txt`
- Process Exit Code: `0`
- Results: **355 passed; 0 failed; 0 ignored; 0 measured**

| Package / Suite | Tests Passed | Status | Evidence Level |
|---|:---:|:---:|:---:|
| `ruby-actions` | 50 | PASSED | `unit-test` / `mock-level` |
| `ruby-config` | 3 | PASSED | `unit-test` |
| `ruby-core` | 86 | PASSED | `unit-test` / `mock-level` |
| `ruby-desktop` | 17 | PASSED | `unit-test` / `mock-level` |
| `ruby-dictation` | 11 | PASSED | `unit-test` / `mock-level` |
| `ruby-e2e-scenarios` | 6 | PASSED | `mock-level` |
| `ruby-fuzz-action-grammar` | 2 | PASSED | `property-test` (proptest) |
| `ruby-fuzz-parsers-matrix` | 3 | PASSED | `property-test` (proptest) |
| `ruby-fuzz-property-tests` | 2 | PASSED | `property-test` (proptest) |
| `ruby-fuzz-telegram-grammar` | 2 | PASSED | `property-test` (proptest) |
| `ruby-gemini` | 34 | PASSED | `unit-test` / `mock-level` |
| `ruby-mcp` | 13 | PASSED | `unit-test` / `mock-level` |
| `ruby-memory` | 11 | PASSED | `unit-test` |
| `ruby-platform` | 18 | PASSED | `unit-test` / `mock-level` |
| `ruby-policy` | 27 | PASSED | `unit-test` |
| `ruby-prompt-injection-matrix` | 14 | PASSED | `mock-level` |
| `ruby-remote` | 14 | PASSED | `unit-test` |
| `ruby-remote (mock_telegram_tests)` | 30 | PASSED | `mock-level` |
| `ruby-voice` | 12 | PASSED | `unit-test` / `mock-level` |
| **Total** | **355** | **PASSED** | |

### Frontend Suite
- Command: `npm test` (vitest) in `crates/ruby-desktop/frontend`
- Result: **8 passed, 0 failed** (681ms)

### Code Quality & Static Analysis
- `cargo fmt --check`: Clean (Exit Code 0).
- `cargo clippy --workspace --all-targets -- -D warnings`: Clean (Exit Code 0, 0 warnings).

### Security Audits & Secret Scans
- `cargo-deny check`: Clean (advisories ok, bans ok, licenses ok, sources ok).
- `cargo-audit` (against offline `D:\advisory-db` with 1561 advisories): 0 vulnerabilities across 566 crates (Exit Code 0).
- `acceptance/secret_scan.py --all`: 0 secrets detected across 225 files (Exit Code 0).
- `gitleaks git --verbose`: 73 commits scanned, 0 leaks found (Exit Code 0).

---

## 3. Manual On-Device Verification Protocol
See `docs/M5_MANUAL_TESTING.md` for the 12-item physical on-device test procedure covering:
- Mode Switcher responsiveness in Console.
- Task queueing and single-environment concurrency semaphore.
- GUI Computer Use rejection (`GUI_ISOLATION_REQUIRED`).
- Job Object process tree termination on timeout and cancel.
- Non-intrusive UI event notifications.
- Crash recovery for durable SQLite task queue.
