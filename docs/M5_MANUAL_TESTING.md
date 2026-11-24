# M5 Manual On-Device Verification Guide: Mode B Background Tasks

**Target Branch:** `m5-wip`  
**Standard:** Every item in this checklist must be physically exercised on a real Windows workstation. Until physically observed on real hardware, all automated tests are classified as `mock-level`, `unit-test`, or `UNVERIFIED-ON-DEVICE`.

---

## Prerequisites
1. Windows 11 workstation running Ruby Agent from branch `m5-wip`.
2. Developer console open (`cargo run -p ruby-desktop` or dev build).
3. Configured Telegram bot paired with the desktop agent (for remote notifications and command tests).

---

## Test Checklist

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|---|---|---|---|---|
| **M5-01** | **Console Mode Switcher** | Open the Console UI. Click between **Live Operator (Mode A)** and **Background Tasks (Mode B)** tabs. | UI transitions smoothly; the active mode is highlighted; the appropriate view controls (Orb/Agent stream for Mode A, Task Queue/Supervisor for Mode B) are rendered without flickering or layout shift. | `UNVERIFIED-ON-DEVICE` |
| **M5-02** | **Submit Background Task via UI** | In Mode B, enter a task goal (e.g. `Run cargo check on ruby-core and report errors`) and click **Queue Task**. | Task is assigned a UUID; appears in the active task list with status `Queued` or `Running`; does NOT seize mouse cursor or keyboard focus. | `UNVERIFIED-ON-DEVICE` |
| **M5-03** | **Single Environment Concurrency (Limit 1)** | Submit Task 1 (long running script or build). Immediately submit Task 2. | Task 1 enters `Running`. Task 2 enters `Queued`. Task 2 does NOT start until Task 1 reaches `Completed`, `Failed`, or `Cancelled`. | `UNVERIFIED-ON-DEVICE` |
| **M5-04** | **Action Hierarchy: GUI Task Rejection** | Submit a goal requiring GUI input (e.g. `Click the start button and type notepad`). | Task is classified as `ActionTier::GuiComputerUse`. The supervisor rejects it with error code `GUI_ISOLATION_REQUIRED`. Cursor remains completely motionless. | `UNVERIFIED-ON-DEVICE` |
| **M5-05** | **Action Hierarchy: Tier 1 Process Execution** | Submit a Tier 1 shell task (e.g. `git status`). | Task is classified as `ActionTier::OsFileProcess`. Executes via allowlisted child process; output is captured and validated against expected exit codes. | `UNVERIFIED-ON-DEVICE` |
| **M5-06** | **Independent Verification Step** | Submit a file creation task (e.g. `echo 'done' > D:\projects\test.txt`). Inspect task state transitions. | Task transitions from `Running` -> `Verifying` -> `Completed`. The supervisor executes an independent verification check before marking the job done. | `UNVERIFIED-ON-DEVICE` |
| **M5-07** | **Process Tree Termination on Cancel** | Submit a long background task spawning child processes (`ping -t 127.0.0.1`). Click **Cancel** in Console UI or issue `/cancel <id>` in Telegram. | Windows Job Object terminates the entire process tree immediately. No orphan `ping.exe` or `cmd.exe` processes remain in Task Manager. | `UNVERIFIED-ON-DEVICE` |
| **M5-08** | **Process Tree Termination on Timeout** | Submit a task configured with a 5-second timeout that attempts to sleep for 30 seconds. | Supervisor triggers timeout watchdog after 5s. Job Object is terminated. Task transitions to `Timeout` status. | `UNVERIFIED-ON-DEVICE` |
| **M5-09** | **Remote Notification on Task Completion** | Submit a valid background task from paired Telegram phone via `/jobs run <goal>`. Wait for execution to finish. | Desktop executes task without stealing focus. Upon completion, a Telegram message is delivered with summary status and duration. | `UNVERIFIED-ON-DEVICE` |
| **M5-10** | **Console Non-Intrusive Banner Notification** | In Console UI, be on a different tab or Mode A when a Mode B background task finishes. | A non-intrusive notification capsule/banner appears confirming `Task <id> completed: <summary>`, with no modal dialog or focus grab. | `UNVERIFIED-ON-DEVICE` |
| **M5-11** | **Denylist & Non-Elevated Boundary** | Attempt to execute a task invoking `powershell -ExecutionPolicy Bypass` or modifying `HKLM:\Software`. | Task is blocked by policy engine. Cannot escalate privileges or bypass execution restrictions. | `UNVERIFIED-ON-DEVICE` |
| **M5-12** | **Durable Queue Recovery After Restart** | Queue two long-running tasks. Kill the desktop process while Task 1 is running. Restart the app. | Durable queue database recovers state. Stale `Running` job is marked `Failed` (interrupted); pending `Queued` task remains queued or is safely reconciled. | `UNVERIFIED-ON-DEVICE` |
