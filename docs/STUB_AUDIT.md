# Ruby Stub Audit (Part 0)

Audited at baseline `HEAD c0a5579f0bd962309220b643abb77e7fefb7b0f0` across `ruby-actions`, `ruby-platform`, `ruby-core`, `ruby-remote`, `ruby-desktop`, `ruby-voice`, and `ruby-gemini`.

**Core Rule Enforced**: An action must **never** report success unless the underlying OS or network effect call returned success. Stubs that cannot be made real in this round return a clear `"not implemented"` error and are hidden from the model's tool list and `/help`.

---

## 1. `crates/ruby-actions/src/lib.rs` (`LocalAction` / `AllowlistedActionExecutor`)

| Action / Command | Location | Baseline Status | What Was Missing | Resolution This Round |
|---|---|---|---|---|
| `LocalAction::OpenFile` | `crates/ruby-actions/src/lib.rs:218` | **PARTIAL** | Used `open::that` in `#[cfg(not(test))]` and skipped effect in `#[cfg(test)]`. | Routed through `OsTraits::process` (`ProcessLauncher::open_path`) with recording fake in tests. |
| `LocalAction::OpenSystemSettings` | `crates/ruby-actions/src/lib.rs:243` | **PARTIAL** | Used `open::that` in `#[cfg(not(test))]` and skipped effect in `#[cfg(test)]`. | Routed through `OsTraits::process` (`ProcessLauncher::open_uri`) with recording fake in tests. |
| `LocalAction::LaunchApp` | `crates/ruby-actions/src/lib.rs:259` | **STUB** | Only checked `ALLOWED_APPS` and returned `"Launch approved: {cleaned}"` without spawning any process. | Wired to `ProcessController::launch_app` (real `Command::spawn` on Windows, recording fake in tests), returning PID. |
| `LocalAction::CloseApp` | `crates/ruby-actions/src/lib.rs:269` | **STUB** | Only checked `allowed_close` and returned `"Close requested: {cleaned}"` without closing any process/window. | Wired to `WindowController::close_app` (WM_CLOSE / `taskkill` on Windows, recording fake in tests); system control asks about unsaved work first. |
| `LocalAction::ScreenClick` | `crates/ruby-actions/src/lib.rs:280` | **STUB** | Returned `"Click simulated at ({x}, {y})"` without performing any OS click. | Changed to return `ActionError::Failed("not implemented: ScreenClick is disabled; use Computer Use executor".into())`. Hidden from model tools & `/help`. |
| `LocalAction::SetReminder` | `crates/ruby-actions/src/lib.rs:289` | **REAL** | Previously stubbed; wired in Alarms & Briefing round to `REMINDER_SCHEDULER_HOOK` -> SQLite + `SharedScheduler`. | Kept real; returns error if scheduler hook not initialized. |
| `LocalAction::SetWindowsStartup` | `crates/ruby-actions/src/lib.rs:310` | **STUB** | Returned `"Windows startup set to: {enable}"` without modifying Windows Registry / `AutostartManager`. | Changed to return `ActionError::Failed("not implemented: SetWindowsStartup is not wired to AutostartManager yet".into())`. Hidden from model tools & `/help`. |
| `LocalAction::ListFolder` | `crates/ruby-actions/src/lib.rs:314` | **REAL** | Real `std::fs::read_dir`. | Unchanged. |
| `LocalAction::ReadFileHead` | `crates/ruby-actions/src/lib.rs:344` | **REAL** | Real `std::fs::File::open` + binary guard. | Unchanged. |
| `LocalAction::FileInfo` | `crates/ruby-actions/src/lib.rs:374` | **REAL** | Real `std::fs::metadata`. | Unchanged. |
| `LocalAction::SendFile` | `crates/ruby-actions/src/lib.rs:403` | **REAL** | Real sensitive-file check + path validation. | Unchanged. |
| `LocalAction::GitStatus` / `GitLog` / `GitDiffStat` | `crates/ruby-actions/src/lib.rs:435-480` | **REAL** | Real `git` CLI subprocesses inside `JobObjectProcessTree`. | Unchanged. |
| `LocalAction::GhPrList` / `GhIssueList` | `crates/ruby-actions/src/lib.rs:481-497` | **REAL** | Real `gh` CLI subprocesses inside `JobObjectProcessTree`. | Unchanged. |
| `LocalAction::MediaControl` | `crates/ruby-actions/src/lib.rs:498` | **STUB** | Only validated command string and returned `"Media control executed: {cleaned}"` without sending any media/volume key. | Wired to `MediaKeyController` / `VolumeController` traits using real Win32 `SendInput` (`VK_MEDIA_*`) / Core Audio APIs, with recording fakes in tests. |

---

## 2. `crates/ruby-platform/src/lib.rs` (`WindowsDesktopController`)

| Method | Location | Baseline Status | What Was Missing | Resolution This Round |
|---|---|---|---|---|
| `WindowsDesktopController::capture_primary_screen` | `crates/ruby-platform/src/lib.rs:90` | **STUB** | Returned hardcoded `[0xFF, 0xD8, 0xFF, 0xE0]` placeholder JPEG header. | Changed to return `Err(PlatformError::CaptureFailed("not implemented on WindowsDesktopController; use WindowsComputerUseExecutor".into()))`. |
| `WindowsDesktopController::click` | `crates/ruby-platform/src/lib.rs:95` | **STUB** | No-op `Ok(())`. | Changed to return `Err(PlatformError::SecurityCheckFailed("not implemented on WindowsDesktopController; use WindowsComputerUseExecutor".into()))`. |
| `WindowsDesktopController::double_click` | `crates/ruby-platform/src/lib.rs:99` | **STUB** | No-op `Ok(())`. | Changed to return `Err(PlatformError::SecurityCheckFailed("not implemented on WindowsDesktopController; use WindowsComputerUseExecutor".into()))`. |
| `WindowsDesktopController::type_text` / `paste_text_with_restore` | `crates/ruby-platform/src/lib.rs:103-128` | **REAL** | Real password/elevation guardrails + Win32 `SendInput` / clipboard paste+restore. | Unchanged. |

---

## 3. Other Crates & Commands

| Component | Location | Baseline Status | Notes |
|---|---|---|---|
| `WindowsComputerUseExecutor` | `crates/ruby-actions/src/computer_use/executor.rs:59` | **REAL** | Real Win32 GDI `BitBlt` screen capture and `SendInput` mouse/keyboard dispatch. |
| `OutlookProviderStub` | `crates/ruby-core/src/briefing/providers.rs:117` | **STUB (Explicit Error)** | Already returns `Err("Outlook / Microsoft Graph provider is stubbed and not implemented yet.")`. Never reports success. |
| `DisabledWakeWordDetector` | `crates/ruby-voice/src/wake_word.rs:1` | **STUB (Disabled)** | Always returns `false`; clearly marked disabled / `UNVERIFIED-ON-DEVICE`. |
| `LiveSession::connect_stub` | `crates/ruby-gemini/src/live_session.rs:357` | **STUB (Feature-gated)** | Only used when `live-api` feature is disabled. |
| Telegram `/do` | `crates/ruby-remote/src/telegram/mod.rs` | **REMOVED / REFUSED** | Removed from `/help`; returns `"not available remotely yet"`. |
| Telegram `/help`, `/screen`, `/mission`, `/jobs`, `/status`, `/progress`, `/alarms`, `/cancel_alarm`, `/stop`, `/yes`, `/no` | `crates/ruby-remote/src/telegram/mod.rs` | **REAL** | All execute real backend operations or return real errors. |
| Tauri commands (`commands.rs`) | `crates/ruby-desktop/src/commands.rs` | **REAL** | All wired commands call real backend services and propagate errors. |

---

## 4. Stubs Returning Explicit `"not implemented"` Error (Hidden from Model Tools & `/help`)
1. `LocalAction::ScreenClick` -> `"not implemented: ScreenClick is disabled; use Computer Use executor"`
2. `LocalAction::SetWindowsStartup` -> `"not implemented: SetWindowsStartup is not wired to AutostartManager yet"`
3. `WindowsDesktopController::capture_primary_screen` -> `Err(PlatformError::CaptureFailed("not implemented..."))`
4. `WindowsDesktopController::click` / `double_click` -> `Err(PlatformError::SecurityCheckFailed("not implemented..."))`
5. `OutlookProviderStub` -> `Err("Outlook / Microsoft Graph provider is stubbed and not implemented yet.")`
