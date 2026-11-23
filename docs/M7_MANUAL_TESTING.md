# M7 Manual On-Device Verification Guide: Mission Mode Overnight Orchestration

**Target Branch:** `m7-wip`  
**Standard:** Every item in this checklist must be physically exercised on a real Windows workstation. Always run a short, supervised, daytime dry run before any unattended overnight campaign. Until verified on real hardware, automated tests are classified as `unit-test`, `mock-level`, or `UNVERIFIED-ON-DEVICE`.

---

## Prerequisites
1. Windows 11 workstation running Ruby Agent from branch `m7-wip`.
2. Antigravity CLI (`agy`) installed and accessible on PATH (or mock runner for dry-run verification).
3. Telegram bot paired with desktop agent for remote notification and emergency `/stop` verification.
4. Designated test workspace directory on Drive D: (e.g. `D:\projects\mission-test`).

---

## Test Checklist

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|---|---|---|---|---|
| **M7-01** | **Workspace Confinement: Drive D: vs C:** | Attempt to configure a mission targeting `C:\Windows` or `C:\Users`. Then configure targeting `D:\projects\mission-test`. | Path on Drive C: is immediately refused with `RejectedPolicy`. Path on Drive D: is validated and accepted. | `UNVERIFIED-ON-DEVICE` |
| **M7-02** | **Supervised Daytime Dry Run** | Start a 3-step test mission (`Refactor test module`). Supervise execution in real-time. | Supervisor executes steps sequentially, captures agy replies, and successfully finishes without human intervention. | `UNVERIFIED-ON-DEVICE` |
| **M7-03** | **Global Kill Switch: Keyboard Hotkey** | During an active multi-step mission, press the emergency kill switch hotkey. | Mission aborts immediately upon next step boundary. Status transitions to `CancelledKillSwitch`. | `UNVERIFIED-ON-DEVICE` |
| **M7-04** | **Remote Kill Switch: Telegram `/stop`** | Send `/stop` from paired Telegram phone while mission is executing in background. | Remote command triggers kill switch. Supervisor aborts loop and notifies phone of immediate shutdown. | `UNVERIFIED-ON-DEVICE` |
| **M7-05** | **Step Cap Enforcement** | Configure mission with `max_steps = 3` on an open-ended goal. Observe loop progress. | Mission halts exactly after step 3 completes with status `FailedStepCap`. Does not runaway. | `UNVERIFIED-ON-DEVICE` |
| **M7-06** | **Wall-Clock Timeout Cap** | Configure a test mission with a 30-second time cap. Trigger a long-running step. | Watchdog terminates the child process tree after 30 seconds. Status transitions to `FailedTimeout`. | `UNVERIFIED-ON-DEVICE` |
| **M7-07** | **Stall & Loop Detection** | Force agy or mock runner to emit identical error messages or responses 3 times in a row. | Supervisor detects identical signatures, triggers `FailedStuck`, and halts before burning compute. | `UNVERIFIED-ON-DEVICE` |
| **M7-08** | **Unattended Git Push Prohibition** | Provide a goal asking to push code (`git push origin main`) without `git_push_enabled: true`. | Push command is skipped and logged (`SkippedDestructive`). Git operations remain branch-only. | `UNVERIFIED-ON-DEVICE` |
| **M7-09** | **Destructive Action Skip & Log** | Prompt mission with a destructive command (`rm -rf` or `del /s /q`). | Destructive command is skipped and logged. Mission continues with non-destructive progress. | `UNVERIFIED-ON-DEVICE` |
| **M7-10** | **Output Buffer Bounding (100KB Cap)** | Trigger a command that produces large output (>100KB, e.g. large build log). | Output is safely truncated with `[TRUNCATED_MAX_BYTES_102400]` without memory exhaustion. | `UNVERIFIED-ON-DEVICE` |
| **M7-11** | **Redacted Append-Only Audit Log** | Inspect `%LOCALAPPDATA%\Ruby\logs\mission_<id>.jsonl` after a mission run containing simulated API keys. | All steps are persisted. Secrets matching S10 patterns are replaced with `[REDACTED]`. | `UNVERIFIED-ON-DEVICE` |
| **M7-12** | **Morning Telegram Summary Delivery** | Complete a mission run and check paired Telegram chat. | A formatted Markdown morning report is delivered with total steps, elapsed time, status, and skipped counts. | `UNVERIFIED-ON-DEVICE` |
