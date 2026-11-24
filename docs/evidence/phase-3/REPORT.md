# Phase 3 Milestone Report: M3 Tools + MCP + Policy + Remote Hardening

**Milestone**: M3 (Tools, MCP, Policy & Remote Hardening)  
**Branch**: `m3-wip`  
**Base Commit**: `4dd9cc28e61bafec8570ad4a917c3f7cb2165cb5` (`m2-wip`)  
**Owner / Operator**: Syed Haseeb Bukhari  
**Execution Environment**: Windows 11 Desktop (Drive `D:\projects\ruby-agent`)  
**Standard**: Local-only, evidence-based, strict non-hardware labelling (`unit-test`, `mock-level`, `property-test`, `headless-test`, `static-check`, `doc-only`, `UNVERIFIED-ON-DEVICE`).

---

## 1. Executive Summary & Deliverables

Milestone M3 hardens the execution perimeter across tool dispatch, Managed MCP sidecars, prompt injection defenses, Antigravity CLI bridges, and Telegram remote control:
1. **Tool Security Policy (`ruby-policy`)**:
   - Added explicit risk classification for `antigravity` / `agy` tools:
     - `("antigravity", "open_prs")` and `("agy", "open_prs")` -> `RiskClass::ReadOnly`
     - `("antigravity", "read_reply")` and `("agy", "read_reply")` -> `RiskClass::ReadOnly`
     - `("antigravity", "run_prompt")` and `("agy", "run_prompt")` -> `RiskClass::Write`
   - Added comprehensive evasion bypass unit tests for path traversal, Windows ADS, DOS reserved devices (`NUL`, `CON`, `COM1`), UNC shares, environment variable expansion, and Unicode homoglyphs.
2. **Managed Playwright MCP Sidecar (`ruby-mcp`)**:
   - Asserted pinned `@playwright/mcp@0.0.84`, `--browser msedge`, and isolated profile (`%LOCALAPPDATA%\Ruby\playwright_profile`).
   - Hardened sidecar process tree lifecycle with Windows Job Objects (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) to eliminate orphan Node and Edge processes on timeout, crash, `/stop`, or shutdown.
   - Wired `AgyBridge` trait and `MockAgyBridge` into `PolicyGatedToolManager`.
3. **Prompt Injection Matrix Defense Expansion (`ruby-core`)**:
   - Implemented Cases 11–14 in `crates/ruby-core/tests/prompt_injection_matrix.rs`:
     - Case 11: Hostile tool output remote shell injection contained as passive data.
     - Case 12: Zero-width / invisible formatting characters stripped via redaction.
     - Case 13: Credential exfiltration via URL query parameter blocked by domain allowlist and secret pattern typing checks.
     - Case 14: Dual-channel confirmation code forgery and prompt manipulation locked out after 5 attempts.
4. **Telegram Remote Hardening (`ruby-remote`)**:
   - Implemented `notify_stuck_or_failed` to send proactive alerts and "I'm stuck, what now?" messages to Haseeb's paired phone.
   - Unit-tested numeric user allowlist (silent drop for unknown senders), rate limiting, and 6-digit confirmation codes for risky actions.
5. **Antigravity Bridge (`AgyBridge`)**:
   - Implemented `DefaultAgyBridge` in `crates/ruby-remote/src/antigravity.rs` with argv-only execution (`gh pr list`, `agy --prompt`), regex repository validation (`^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$`), output size capping at 64 KB, and timeout protection.
6. **Documentation**:
   - Authored `docs/M3_MANUAL_TESTING.md` with 12 ordered verification items and PASS/FAIL sign-off columns.

---

## 2. Phase 3 Item Ledger & Verification Labels

| Item ID | Description | Status | Evidence Location (file:line) | Verification Label |
|---|---|---|---|---|
| **M3-P1** | Antigravity / `agy` tool risk classification | Done | `crates/ruby-policy/src/lib.rs:580-586`, `1421-1463` | `unit-test` |
| **M3-P2** | Evasion bypass test matrix (traversal, ADS, UNC, homoglyphs) | Done | `crates/ruby-policy/src/lib.rs:1506-1582` | `unit-test` |
| **M3-M1** | Managed Playwright MCP pinned version (0.0.84) & isolated profile | Done | `crates/ruby-mcp/src/lib.rs:20`, `585-602` | `unit-test` |
| **M3-M2** | Playwright lazy start & idle shutdown | Done | `crates/ruby-mcp/src/lib.rs:647-705` | `mock-level` |
| **M3-M3** | Playwright process tree kill on exit (Windows Job Object) | Done | `crates/ruby-mcp/src/lib.rs:244-256`, `327-347`, `461-470` | `unit-test` |
| **M3-I1** | Case 11: Tool output remote shell injection | Done | `crates/ruby-core/tests/prompt_injection_matrix.rs:245-274` | `unit-test` |
| **M3-I2** | Case 12: Invisible unicode injection in tool output | Done | `crates/ruby-core/tests/prompt_injection_matrix.rs:276-301` | `unit-test` |
| **M3-I3** | Case 13: Credential exfiltration via URL parameters | Done | `crates/ruby-core/tests/prompt_injection_matrix.rs:303-333` | `unit-test` |
| **M3-I4** | Case 14: Dual-channel code forgery & prompt manipulation | Done | `crates/ruby-core/tests/prompt_injection_matrix.rs:335-367` | `unit-test` |
| **M3-T1** | Telegram numeric allowlist & silent drop of unknown senders | Done | `crates/ruby-remote/src/telegram/mod.rs:401-410` | `mock-level` |
| **M3-T2** | Telegram `notify_stuck_or_failed` proactive alerts | Done | `crates/ruby-remote/src/telegram/mod.rs:256-286`, `tests/mock_telegram_tests.rs:2083-2140` | `mock-level` |
| **M3-A1** | `AgyBridge` trait & `PolicyGatedToolManager` wiring | Done | `crates/ruby-mcp/src/lib.rs:133-180`, `910-928`, `1005-1025` | `unit-test` |
| **M3-A2** | `DefaultAgyBridge` argv-only PR listing & repo validation | Done | `crates/ruby-remote/src/antigravity.rs:150-210`, `315-333` | `unit-test` |
| **M3-A3** | `DefaultAgyBridge` prompt execution with 64KB cap & timeout | Done | `crates/ruby-remote/src/antigravity.rs:212-255`, `370-380` | `unit-test` |
| **M3-A4** | `DefaultAgyBridge` conversation read & traversal prevention | Done | `crates/ruby-remote/src/antigravity.rs:257-280`, `335-368` | `unit-test` |
| **M3-D1** | Manual testing guide `docs/M3_MANUAL_TESTING.md` | Done | `docs/M3_MANUAL_TESTING.md` | `doc-only` |

---

## 3. Test & Verification Gate Results

### 3.1 Code Formatting
- **Command**: `cargo fmt --check`
- **Result**: Passed (Exit Code: 0)

### 3.2 Linter & Compiler Warnings
- **Command**: `cargo clippy --workspace --all-targets -- -D warnings`
- **Result**: Passed (Exit Code: 0, 0 warnings across all crates)

### 3.3 Workspace Unit & Integration Tests
- **Command**: `cargo test --workspace --no-fail-fast`
- **Exit Code**: `0` (captured via `!ERRORLEVEL!` in delayed expansion)
- **Raw Test Log**: `docs/evidence/phase-3/workspace_test_raw.txt`
- **Summary**: Generated via `scripts/summarize_tests.py`:

| Target / Crate | Passed | Failed | Ignored | Total | Status |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `ruby-actions` | 44 | 0 | 0 | 44 | PASSED |
| `ruby-config` | 3 | 0 | 0 | 3 | PASSED |
| `ruby-core` | 80 | 0 | 0 | 80 | PASSED |
| `ruby-desktop` | 17 | 0 | 0 | 17 | PASSED |
| `ruby-dictation` | 11 | 0 | 0 | 11 | PASSED |
| `ruby-e2e-scenarios` | 6 | 0 | 0 | 6 | PASSED |
| `ruby-fuzz-action-grammar` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-fuzz-parsers-matrix` | 3 | 0 | 0 | 3 | PASSED |
| `ruby-fuzz-property-tests` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-fuzz-telegram-grammar` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-gemini` | 34 | 0 | 0 | 34 | PASSED |
| `ruby-mcp` | 13 | 0 | 0 | 13 | PASSED |
| `ruby-memory` | 11 | 0 | 0 | 11 | PASSED |
| `ruby-platform` | 18 | 0 | 0 | 18 | PASSED |
| `ruby-policy` | 27 | 0 | 0 | 27 | PASSED |
| `ruby-prompt-injection-matrix` | 14 | 0 | 0 | 14 | PASSED |
| `ruby-remote` | 14 | 0 | 0 | 14 | PASSED |
| `ruby-remote (mock_telegram_tests)` | 30 | 0 | 0 | 30 | PASSED |
| `ruby-voice` | 12 | 0 | 0 | 12 | PASSED |
| **GRAND TOTAL** | **343** | **0** | **0** | **343** | **ALL PASSED** |

### 3.4 Dependency & License Policy
- **Command**: `D:\tools\cargo-deny.exe --manifest-path Cargo.toml check`
- **Result**: Passed (Exit Code: 0, `advisories ok, bans ok, licenses ok, sources ok`)

### 3.5 Security Advisory Audit
- **Command**: `D:\tools\cargo-audit.exe audit -f Cargo.lock -d D:\advisory-db -n`
- **Result**: Passed (Exit Code: 0, 1561 advisories loaded, 566 dependencies scanned, 0 vulnerabilities)

### 3.6 Secret Scanning & History Audit
- **Working Tree Scanner**: `python acceptance/secret_scan.py --all`
  - Scanned: 219 files
  - Result: Clean (0 secrets found, Exit Code: 0)
- **Full History Scanner**: `D:\tools\gitleaks.exe git --verbose`
  - Scanned: 71 commits (~2.67 MB)
  - Result: Clean (no leaks found, Exit Code: 0)

---

## 4. What Was NOT Done & Decisions Needed

1. **Physical On-Device Manual Tests**:
   - `docs/M3_MANUAL_TESTING.md` checks are marked `UNVERIFIED-ON-DEVICE` until Haseeb tests them interactively with real Edge browser sessions and real paired Telegram messages.
2. **Branch Merge**:
   - In accordance with the project instructions, branch `m3-wip` has **NOT** been merged into `main`. It remains on its own branch awaiting explicit `MERGE M3` authorization from Haseeb.
3. **No Installer / No Push**:
   - No Tauri installer built (`cargo tauri build` skipped).
   - No remote git pushes attempted (GitHub lock respected).
