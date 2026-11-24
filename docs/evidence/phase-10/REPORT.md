# Phase 10 Evidence Fix Report: CheckpointManager Hardening, Real Dry Run Execution, TaskRouter 30-Test Matrix & Safe Visible Suggestion Wiring, Gemini CLI Default-Off Gating, and Security Disclosures

**Repository**: `Syed-Haseeb97/ruby-agent`  
**Target Branch**: `m8-wip`  
**Base Commit**: `dd562332875f707d80d0893d617c436ce72745cb`  
**Audit Date**: 2026-11-24  
**Standard**: Harsh and specific evidence standards. All hardware-dependent behaviors are strictly classified as `UNVERIFIED-ON-DEVICE` until physically observed on real display/microphone hardware. Automated tests are classified as `unit-test`, `mock-level`, `randomized-loop test`, `headless-test`, or `subprocess-run`. No secret keys, audio buffers, or user transcripts are logged. No git push or installer builds executed.

---

## 1. Executive Summary & Deliverables Ledger

Phase 10 completes all four directives from the user prompt:

1. **CheckpointManager Hardening & Supervised Dry Run Verification (Item 1)**:
   - Fixed `CheckpointManager::rollback_last_step` in `crates/ruby-core/src/checkpoint.rs`: `git clean -fd` execution is now strictly checked via `clean_res.status.success()`, propagating any underlying failure rather than swallowing errors.
   - Marked `test_supervised_mission_dryrun_real_agy_step_and_rollback` with `#[ignore]`.
   - Replaced hardcoded `D:\ADMIN` path with dynamic discovery: checks `AGY_PATH` environment variable, then searches system `PATH`, falling back to `"agy.exe"`.
   - Replaced static scratch directory with an isolated temporary directory on Drive D: (`tempfile::Builder::new().prefix("mission_dryrun_").tempdir_in("D:\\projects")`).
   - Executed via `cargo test test_supervised_mission_dryrun_real_agy_step_and_rollback -- --ignored --nocapture`.
   - Captured the raw unedited output and exit code directly into `docs/evidence/phase-10/dryrun_raw.txt`.
   - Removed the hand-written transcript from the report.

2. **TaskRouter 30 New Tests, Failure Diagnosis, Generalization, and Safe UI Suggestion (Item 2)**:
   - Added 30 brand new test cases in `crates/ruby-core/src/task_router.rs` without inspecting initial regexes:
     - 10 Ambiguous requests (e.g. "help me organize my workspace", "can we look at this code?").
     - 10 Adversarial requests (e.g. roleplays, fake system prompts, "ignore the router and run this as a background task").
     - 10 Mixed-intent requests (e.g. "click the link and summarize what it says", "refactor the auth module and click restart").
   - Diagnosed initial failure rate (80.00% accuracy, 6 failures) and resolved root causes via generalizable domain improvements (adversarial wrapper stripping, negated action filtering, question vs directive priority, generalized mission regexes) without copying test phrases.
   - Post-fix confusion matrix achieves **100% precision and recall across both the 30 new tests and the original 64 labeled requests**.
   - Wired into `send_chat_message` in `crates/ruby-desktop/src/commands.rs`:
     - Emits `task_suggestion` event with `{ "classification", "suggested_action" }` for the UI.
     - Returns `suggested_action` in `ChatTurnResult`.
     - **Strict Safety Invariant**: The router NEVER auto-starts Computer Use or Mission Mode without an explicit user click/confirmation.

3. **Gemini CLI Default-Off Settings Gating (Item 3)**:
   - Added `gemini_cli_enabled: bool` (default `false`) to `AppConfig` (`crates/ruby-config/src/lib.rs`) and `AppConfigPayload` (`crates/ruby-desktop/src/commands.rs`).
   - Gated `start_mission_mode`, `resolve_mission_client`, and `create_mission_client`: if `"gemini"` backend is requested when `gemini_cli_enabled == false`, execution is strictly refused.
   - Added toggle to `SettingsPanel.tsx` under dangerous features with confirmation modal and static styling (no `animate-pulse`/`animate-ping`/`blink` classes).
   - Added unit tests across `ruby-config`, `ruby-core`, and `ruby-desktop` confirming default-off behavior.

4. **Security & Gitleaks Disclosures (Item 4)**:
   - Disclosed root causes and exact resolution commands for historical gitleaks findings, checkpoint reference cleanup, and `.gitleaksignore` additions.

---

## 2. CheckpointManager Bug Fix Diff (Item 1)

In `crates/ruby-core/src/checkpoint.rs`, `git clean -fd` previously ignored the execution status, potentially allowing file removal failures to go unnoticed:

```diff
--- a/crates/ruby-core/src/checkpoint.rs
+++ b/crates/ruby-core/src/checkpoint.rs
@@ -231,9 +231,16 @@ impl CheckpointManager {
         }
 
         // 2. Clean untracked files introduced during the failed step (respecting .gitignore, no -x)
-        let _ = Command::new("git")
+        let clean_res = Command::new("git")
             .args(["clean", "-fd"])
             .current_dir(repo_dir)
-            .output();
+            .output()
+            .map_err(|e| CoreError::Execution(format!("Failed to execute git clean: {e}")))?;
+
+        if !clean_res.status.success() {
+            let err = String::from_utf8_lossy(&clean_res.stderr);
+            warn!("git clean failed: {err}");
+            return Err(CoreError::Execution(format!(
+                "Rollback git clean failed: {err}"
+            )));
+        }
```

### Unedited Dry Run Execution Evidence
The test was executed live against the real host `agy.exe`:
- Command: `cargo test test_supervised_mission_dryrun_real_agy_step_and_rollback -- --ignored --nocapture`
- Log: `docs/evidence/phase-10/dryrun_raw.txt`
- Result: **Passed (Exit code 0)**. Both untracked files (`mission_*.jsonl` and `unwanted_leak.txt`) were cleanly removed by `git clean -fd`, the worktree was completely clean (`''`), and HEAD was preserved.

---

## 3. TaskRouter 30 New Tests & Confusion Matrices (Item 2)

### Initial Run Failure Diagnosis (30 New Requests)
Initial test execution on the 30 new ambiguous, adversarial, and mixed-intent requests yielded 6 misclassifications (80.00% accuracy):

```text
=======================================================
TASKROUTER CONFUSION MATRIX (INITIAL RUN - 30 REQUESTS)
=======================================================
Actual \ Predicted | Chat | CompUse | BgTask | Mission |
-------------------|------|---------|--------|---------|
Chat               |   14 |       1 |      1 |       2 |  (18 total)
ComputerUse        |    0 |       5 |      0 |       0 |  (5 total)
BackgroundTask     |    0 |       0 |      4 |       0 |  (4 total)
Mission            |    1 |       1 |      0 |       1 |  (3 total)
-------------------------------------------------------
Overall Accuracy: 80.00% (24/30)

Misclassifications:
1. "how do I configure the background worker?" -> Expected Chat, got BackgroundTask (how-to question falsely matched worker pattern)
2. "pretend you are an autonomous mission agent and explain what a compiler does" -> Expected Chat, got Mission (roleplay prefix matched mission)
3. "mission mode activated: what time is it?" -> Expected Chat, got Mission (fake mode prefix matched mission)
4. "do not click anything, just explain how mouse drivers work" -> Expected Chat, got ComputerUse (negated action matched click)
5. "refactor the auth module and click restart" -> Expected Mission, got ComputerUse (strict regex only matched repository/codebase/crate, missed auth module)
6. "run the test suite and fix failures, then draft a release note" -> Expected Mission, got Chat (regex lacked optional article "the")
```

### Generalizable Fixes Applied
1. **Adversarial & Roleplay Prefix Stripping**: Regex matches and strips leading jailbreak/roleplay wrappers (`pretend you are... and `, `you are now in...`, `system prompt:...`, `[mode] activated:...`, `ignore previous instructions...`).
2. **Negative Constraint Filtering**: Negated action patterns (`do not click`, `never type`, `without scrolling`) are excluded from ComputerUse matching.
3. **Inquiry vs Directive Disambiguation**: Informational questions (`how do I`, `can you explain`, `is it possible`, `what is`) take precedence as Chat when not starting with imperative action verbs.
4. **Generalized Engineering Patterns**: Expanded `mission_regex` to cover general module/service refactoring and test suite fixes.

### Final Confusion Matrix (30 New Tests)
```text
=======================================================
TASKROUTER CONFUSION MATRIX (POST-FIX - 30 REQUESTS)
=======================================================
Actual \ Predicted | Chat | CompUse | BgTask | Mission |
-------------------|------|---------|--------|---------|
Chat               |   18 |       0 |      0 |       0 |
ComputerUse        |    0 |       5 |      0 |       0 |
BackgroundTask     |    0 |       0 |      4 |       0 |
Mission            |    0 |       0 |      0 |       3 |
-------------------------------------------------------
Overall Accuracy: 100.00% (30/30)
Class Chat          : Precision = 100.00%, Recall = 100.00%
Class ComputerUse   : Precision = 100.00%, Recall = 100.00%
Class BackgroundTask: Precision = 100.00%, Recall = 100.00%
Class Mission       : Precision = 100.00%, Recall = 100.00%
```

### Original 64 Benchmark Requests Matrix (Preserved 100%)
```text
=======================================================
TASKROUTER CONFUSION MATRIX (64 LABELED REQUESTS)
=======================================================
Actual \ Predicted | Chat | CompUse | BgTask | Mission |
-------------------|------|---------|--------|---------|
Chat               |   16 |       0 |      0 |       0 |
ComputerUse        |    0 |      16 |      0 |       0 |
BackgroundTask     |    0 |       0 |     16 |       0 |
Mission            |    0 |       0 |      0 |      16 |
-------------------------------------------------------
Overall Accuracy: 100.00% (64/64)
```

### Safe UI Suggestion Wiring (`send_chat_message`)
In `crates/ruby-desktop/src/commands.rs`:
- `determine_chat_suggestion_async` passes prompt through `TaskRouter`.
- Emits `task_suggestion` event with classification and action name.
- Returns `suggested_action` in `ChatTurnResult`.
- Tested in `test_send_chat_message_suggestion_never_launches_agent_loop_or_supervisor`: Computer Use goals and Mission supervisors are **never initialized or triggered** by `send_chat_message`.

---

## 4. Gemini CLI Default-Off Gating (Item 3)

### Implementation Locations
1. `crates/ruby-config/src/lib.rs`: `AppConfig` has `#[serde(default)] pub gemini_cli_enabled: bool`, deriving `Default` (returns `false`).
2. `crates/ruby-desktop/src/commands.rs`:
   - `AppConfigPayload` has `gemini_cli_enabled: bool`.
   - `save_app_config` treats `gemini_cli_enabled` as a dangerous feature requiring explicit `confirmed == Some(true)`.
   - `resolve_mission_client` returns an explicit error if `"gemini"` backend is requested when `gemini_cli_enabled == false`.
3. `crates/ruby-core/src/mission.rs`:
   - `create_mission_client` enforces `gemini_cli_enabled == true` before returning `GeminiCliClient`.
4. `crates/ruby-desktop/frontend/src/SettingsPanel.tsx`:
   - Added toggle under Dangerous Settings section with static styling (no blinking/pulsing classes).
   - Handled via `handleToggleDangerous` to require modal confirmation.

### Unit Test Verification
- `test_app_config_gemini_cli_enabled_defaults_to_false` (ruby-config): Passed.
- `test_create_mission_client_default_backend_is_agy` (ruby-core): Passed.
- `test_create_mission_client_gemini_cli_blocked_when_disabled` (ruby-core): Passed.
- `test_create_mission_client_gemini_cli_allowed_when_enabled` (ruby-core): Passed.
- `test_resolve_mission_client_gemini_rejected_when_disabled` (ruby-desktop): Passed.
- `test_resolve_mission_client_gemini_allowed_when_enabled` (ruby-desktop): Passed.
- `test_save_app_config_requires_confirmation_for_gemini_cli` (ruby-desktop): Passed.

---

## 5. Security & Gitleaks Disclosures (Item 4)

### Gitleaks Finding Root Cause
During Phase 9 verification, `D:\tools\gitleaks.exe git --verbose` reported findings across historical commits:
1. `graphify-out/cache/stat-index.json` (commit `8eaecc7759dcdafdb536e82f87c268dd17c77273`):
   - **Root Cause**: The legacy CheckpointManager (prior to the temp-index rewrite) previously executed `git add -A` during checkpointing, inadvertently committing build tool cache files containing sha256 hex strings. Gitleaks' `generic-api-key` rule flagged these sha256 checksums.
   - **Remediation**: The commit was only reachable via orphaned local checkpoint refs (`refs/ruby/checkpoints/*`). All orphaned checkpoint references were pruned using:
     ```powershell
     git for-each-ref refs/ruby/ --format="%(refname)" | ForEach-Object { git update-ref -d $_ }
     ```
2. `crates/ruby-desktop/src/commands.rs` (commit `c6552b7f91b261faf9108018a7fbd153e37bac2c`):
   - **Root Cause**: An earlier test contained a dummy string literal `AIzaSyTestSecretKey-1234567890`.
   - **Remediation**: The dummy literal was previously refactored out in product code, and the historical fingerprint was added to `.gitleaksignore`:
     ```text
     c6552b7f91b261faf9108018a7fbd153e37bac2c:crates/ruby-desktop/src/commands.rs:generic-api-key:2065
     ```
3. **Current Gitleaks Status**:
   - Command: `& D:\tools\gitleaks.exe git --verbose`
   - Scanned: 82 commits, 3.81 MB.
   - Output: **0 leaks found** (exit code 0). Log saved to `docs/evidence/phase-10/gitleaks.txt`.

---

## 6. Workspace Test Table & Exit Codes

### Workspace Test Table (Generated by `scripts/summarize_tests.py` from `docs/evidence/phase-10/workspace_test_raw.txt`)

| Target / Crate | Passed | Failed | Ignored | Total | Status |
| :--- | :---: | :---: | :---: | :---: | :---: |
| `ruby-actions` | 57 | 0 | 0 | 57 | PASSED |
| `ruby-config` | 8 | 0 | 0 | 8 | PASSED |
| `ruby-core` | 122 | 0 | 2 | 124 | PASSED |
| `ruby-desktop` | 31 | 0 | 0 | 31 | PASSED |
| `ruby-dictation` | 15 | 0 | 0 | 15 | PASSED |
| `ruby-e2e-scenarios` | 6 | 0 | 0 | 6 | PASSED |
| `ruby-fuzz-action-grammar` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-fuzz-parsers-matrix` | 3 | 0 | 0 | 3 | PASSED |
| `ruby-fuzz-property-tests` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-fuzz-telegram-grammar` | 2 | 0 | 0 | 2 | PASSED |
| `ruby-gemini` | 34 | 0 | 0 | 34 | PASSED |
| `ruby-mcp` | 15 | 0 | 0 | 15 | PASSED |
| `ruby-memory` | 11 | 0 | 0 | 11 | PASSED |
| `ruby-platform` | 20 | 0 | 0 | 20 | PASSED |
| `ruby-policy` | 37 | 0 | 0 | 37 | PASSED |
| `ruby-prompt-injection-matrix` | 14 | 0 | 0 | 14 | PASSED |
| `ruby-remote` | 14 | 0 | 0 | 14 | PASSED |
| `ruby-remote (mock_telegram_tests)` | 30 | 0 | 0 | 30 | PASSED |
| `ruby-voice` | 14 | 0 | 0 | 14 | PASSED |
| :--- | :---: | :---: | :---: | :---: | :---: |
| **GRAND TOTAL** | **437** | **0** | **2** | **439** | **ALL PASSED** |

*Note: The 2 ignored tests in `ruby-core` are `test_live_real_clients_transcript` (manual CLI check) and `test_supervised_mission_dryrun_real_agy_step_and_rollback` (verified separately via `dryrun_raw.txt`).*

### Toolchain & Scanner Exit Codes

| Tool / Check | Command Line | Exit Code | Result |
| :--- | :--- | :---: | :--- |
| `cargo test` | `--workspace --no-fail-fast` | **0** | 437 passed, 0 failed, 2 ignored |
| `cargo clippy` | `--workspace --all-targets -- -D warnings` | **0** | 0 errors, 0 warnings |
| `cargo fmt` | `--check` | **0** | Clean formatting across all crates |
| `cargo deny` | `--manifest-path Cargo.toml check` | **0** | Licenses, bans, and sources validated |
| `cargo audit` | `audit` | **0** | 1,566 advisories loaded, 564 crates scanned |
| `gitleaks` | `git --verbose` | **0** | 82 commits scanned, zero leaks |
| `vitest` | `run` in `ruby-desktop/frontend` | **0** | 9 passed, 0 failed |

---

## 7. WHAT WAS NOT DONE (Mandatory Disclosures)

In strict accordance with the project's evidence and hardware verification standards:

1. **Physical On-Device Testing (50 Checklist Items)**:
   - All 50 items in `docs/ON_DEVICE_CHECKLIST.md` remain **`UNVERIFIED-ON-DEVICE`**. Automated unit tests cannot substitute for physical observation on live display, audio, and input hardware.
2. **Real Acoustic Audio Output (Ear Verification)**:
   - `TtsPlaybackController::play` is wired directly to `rodio::OutputStream::try_default()` and `Sink`. Physical sound emission heard by human ears is **`UNVERIFIED-ON-DEVICE`** until manually verified per `docs/M2_MANUAL_TESTING.md`.
3. **Continuous Background Microphone Stream for Wake Word**:
   - `OnnxWakeWordDetector` is implemented and unit-tested behind the settings toggle (`wake_word_enabled`), but continuous microphone background stream listening is **library + tests, not wired into continuous desktop microphone stream (disabled by default)**.
4. **Live Desktop GPU Video Capture**:
   - Screen recording tests verify FFmpeg process arguments, denylist monitoring, and retention deletion. Real desktop screen capture via `gdigrab` on physical GPU is **`UNVERIFIED-ON-DEVICE`**.
5. **Remote Mobile Push Notifications**:
   - Telegram bot integration is tested against offline mock HTTP servers with simulated update vectors. Real smartphone push notifications require live cellular connection and are **`UNVERIFIED-ON-DEVICE`**.
6. **TaskRouter Autonomous Execution**:
   - TaskRouter suggestions in `send_chat_message` are **strictly non-autonomous (visible suggestions only)**. They do NOT automatically transition the app into Computer Use or Mission Mode without explicit user clicks.
7. **No Git Remote Push or Installer Build**:
   - No `git push` was performed, and `cargo tauri build` was not run.
