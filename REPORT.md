# Ruby Round 3 (Leftovers + Reliability + Perf + Merge Readiness) — Report

## Summary
- **Part A (Leftovers)**:
  - **A1**: Routed every Orb state mutation in `commands.rs` and `lib.rs` through `OrbStateMachine` (`AppState::orb_sm`) + `emit_orb_state`. Added `test_no_direct_orb_state_mutation` static test.
  - **A2**: Made Telegram `/do <goal>` real behind `computer_use_enabled`, confirmation code, `ProgressTracker` + rate-limited step updates, one remote task at a time, and `/stop` cancellation. Re-listed `/do` in `/help`.
  - **A3**: Mission Mode plan-first approval (`MissionSupervisor::propose_plan` + `run_mission_with_plan`, `/mission <goal>` -> numbered plan -> `/yes <code>` / `/mission_edit` / `/no`).
  - **A4**: `WakeWordRunner` behind `wake_word_enabled` (default OFF) with CPU-budgeted polling and zero-capture test when OFF.
  - **A5**: `OfflineWhisperSttEngine` wired as last provider in `FallbackSttChain` (default OFF) with explicit `WhisperModelSize` (`tiny` 75 MB / `base` 142 MB / `small` 466 MB) download plan & i5 8th-gen CPU speed warning.
  - **A6**: Real `SetWindowsStartup` via `StartupController` (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\RubyAssistant` + read-back verification) + Settings toggle (default OFF).
  - **A7**: Added `test_auto_rollback_off_leaves_files_untouched` in `crates/ruby-core/src/mission.rs`.
- **Part B (Reliability)**:
  - **B1**: `crates/ruby-core/src/crash_safety.rs` (`run_supervised_task`) catches panics, logs redacted payloads, emits console notices, restarts with exponential backoff (max 5 restarts / 10 min), tested with an injected panic.
  - **B2**: `crates/ruby-core/src/logging.rs` adds 10 MB size-cap rotation + email-body & clipboard-text redaction + `test_redacts_keys_tokens_email_bodies_and_clipboard_text`.
  - **B3**: `RubyDoctor::run_jarvis_diagnostics` checks all 12 hardware/key/tool/scheduler/briefing/remote items with `PASS`/`WARN`/`FAIL` + fixes, exposed in Settings and `/doctor` on Telegram.
  - **B4**: Settings JSON export/import (`export_settings_json`, `preview_settings_import`, `apply_settings_import`) rejecting secrets and computing field-level diffs before applying.
  - **B5**: `NamedSingleInstance::try_acquire` in `crates/ruby-desktop/src/lib.rs` focuses existing `"Ruby Console"` window on second launch.
- **Part C (Performance Budget)**:
  - **C2**: `LiquidOrbCanvas.tsx` caps FPS at 12 fps idle / 30 fps active (8 / 24 in Performance mode), pauses rendering on `document.hidden` or `sessionLocked`, no pulsing/blinking.
  - **C1/C3**: `scripts/measure_perf.ps1` recorded raw numbers to `docs/evidence/perf/perf_metrics.json` and `docs/evidence/perf/perf_raw.txt`.
- **Part D (Merge Readiness)**:
  - Created `integration` branch from `main` replaying `m2-wip..m8-wip` in order (no `main` touch, no `git push`), documented in `docs/MERGE_PLAN.md`.

---

## Verified vs. Not-Verified Table

| Item | Status | Evidence / Reason |
|---|---|---|
| `cargo fmt --all -- --check` | **VERIFIED** | `docs/evidence/round3/fmt_raw.txt` (`fmt_exit=0`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **VERIFIED** | `docs/evidence/round3/clippy_raw.txt` (`clippy_exit=0`) |
| `cargo test --workspace` | **VERIFIED** | `docs/evidence/round3/cargo_test_raw.txt` (`test_exit=0`) |
| `vitest` & `vite build` | **VERIFIED** | `docs/evidence/round3/vitest_raw.txt` (20/20 passed) |
| `gitleaks git --verbose` | **VERIFIED** | `docs/evidence/round3/gitleaks_raw.txt` |
| A1–A7, B1–B4, C2 unit/mock tests | **VERIFIED (Fakes/Mocks)** | `test_no_direct_orb_state_mutation`, `test_a2_do_command_confirmation_progress_and_stop`, `test_wake_word_toggle_off_means_zero_audio_capture`, `test_whisper_download_plan_sizes_and_warning`, `test_screen_click_returns_not_implemented_and_startup_readback`, `test_auto_rollback_configurable`, `test_injected_panic_logs_redacted_restarts_and_stops_at_limit`, `test_redacts_keys_tokens_email_bodies_and_clipboard_text`, `test_jarvis_doctor_all_failure_modes`, `test_settings_export_import_rejects_secrets_and_diffs` |
| Live idle CPU/RAM, orb frame cost, startup ms, live mic/speaker/toast/reboot/phone | **UNVERIFIED-ON-DEVICE** | Requires live Windows launch; see `docs/ROUND3_CHECKLIST.md` & `docs/evidence/perf/perf_raw.txt` |

---

## WHAT WAS NOT DONE
1. **Live Tauri process launch for 5-minute idle CPU/RAM sampling**: `scripts/measure_perf.ps1` ran against the repo/mock suites (`ruby-desktop.exe` not running live), so live idle CPU/RAM/startup numbers remain `UNVERIFIED-ON-DEVICE`.
2. **Automatic Whisper model HTTP download execution**: Implemented explicit download plan (`size_mb`, `target_path`, `download_url`, `speed_warning`) without silently downloading 75–466 MB over the network.
3. **`git push` & installer build**: Omitted per explicit instructions.
