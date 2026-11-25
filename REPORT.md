# Ruby "Jarvis" Capabilities (Audit + Build) — Report

## Summary
- **Audit & Design Docs**:
  - `docs/STUB_AUDIT.md` — Audited all `LocalAction`, `WindowsDesktopController`, `ruby-remote`, `ruby-desktop`, `ruby-voice`, `ruby-gemini` commands/actions.
  - `docs/JARVIS_CAPABILITY_MATRIX.md` — Status of all 24 Jarvis capabilities in Ruby and scope of this round.
  - `docs/SKILLS_DESIGN.md` — Declarative `SKILL.md` format, threat model, and SHA-256 pinning recommendation (design only, not built).
  - `docs/JARVIS_CHECKLIST.md` — 15-minute on-device PASS/FAIL checklist.
- **Part 0 OS Traits & Stub Fixes**:
  - `crates/ruby-platform/src/os_traits.rs` — `OsClock`, `OsNotifier`, `VolumeController`, `BrightnessController`, `PowerController`, `MediaKeyController`, `ClipboardController`, `WindowController`, `ProcessController`, plus `RecordingOs` fakes and `WindowsOsController` native implementations.
  - `crates/ruby-actions/src/lib.rs` — Wired `OpenFile`, `OpenSystemSettings`, `LaunchApp`, `CloseApp`, `MediaControl` through `OsActionHandles`; changed `ScreenClick` and `SetWindowsStartup` to explicit `"not implemented"` errors.
  - `crates/ruby-platform/src/lib.rs` — Changed `WindowsDesktopController::{capture_primary_screen, click, double_click}` stubs to explicit `"not implemented"` errors.
- **Part 2 Built Capabilities**:
  - `crates/ruby-core/src/watchers.rs` — Proactive watchers (Battery default ON; Internet, Disk, Tasks, Health default OFF), quiet hours (`23:00–07:00`), cooldown deduplication, static console notice + Windows toast + optional Telegram push.
  - `crates/ruby-core/src/routines.rs` & `crates/ruby-memory/src/lib.rs` — Built-in (`good morning`, `good night`, `focus mode`, `I'm leaving`) and custom SQLite-persisted routines with per-step policy validation, step preview, and `required` failure handling.
  - `crates/ruby-core/src/selected_text.rs` & `crates/ruby-platform/src/text_injection.rs` — Safe clipboard backup/restore selection capture (`>=250ms`), denylist check, passive-DATA prompt framing, sanity cap, Replace-on-click popup.
  - `crates/ruby-core/src/screen_awareness.rs` — On-request UIA -> Windows OCR -> Vision in-memory fallback, static `Awareness ON/OFF` toggle, instant Blind toggle (`Ctrl+Alt+B`), denylist check.
  - `crates/ruby-core/src/system_control.rs` — Volume, brightness, lock screen, battery status, media keys, open/focus/close app (with unsaved-work check), top 5 CPU/RAM processes, confirmation codes for shutdown/restart/sleep/kill.
  - `crates/ruby-core/src/persona.rs` & `crates/ruby-desktop/src/commands.rs` — Neutral / Butler persona, English / Hinglish / Tamil-English reply language, sentence-by-sentence streaming TTS with instant cancel on Esc or new request.
  - `crates/ruby-desktop/frontend/src/{ConsoleView.tsx,SettingsPanel.tsx,console.test.tsx}` — Static Awareness pill, Selected-Text popup, Settings sections for Proactive Watchers, Routines, and Persona & Streaming Speech.

---

## Verified vs. Not-Verified Table

| Item | Status | Evidence / Reason |
|---|---|---|
| `cargo fmt --all -- --check` | **VERIFIED** | `docs/evidence/jarvis/fmt_raw.txt` (`fmt_exit=0`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **VERIFIED** | `docs/evidence/jarvis/clippy_raw.txt` (`clippy_exit=0`, 0 warnings) |
| `cargo test --workspace` | **VERIFIED** | `docs/evidence/jarvis/cargo_test_raw.txt` (`test_exit=0`; `ruby-core`: 162 passed, 0 failed; `ruby-actions`: 58 + 2 passed; `ruby-platform`: 20 passed; `ruby-remote`: 37 passed) |
| `vitest` & `vite build` | **VERIFIED** | `docs/evidence/jarvis/vitest_raw.txt` (2 test files, 19/19 passed; `vite build` succeeded) |
| Part 0 OS effect tests (`RecordingOs`) | **VERIFIED (Fake)** | `ruby_actions::tests::test_os_effect_recording_fakes`, `ruby_core::system_control::tests::test_system_control_effect_tests_with_recording_fake` |
| Watchers (change detection, cooldown, quiet hours, mocked clock) | **VERIFIED (Mocked)** | `ruby_core::watchers::tests::*` |
| Routines (ordering, failure handling, policy enforcement) | **VERIFIED (Fake)** | `ruby_core::routines::tests::*` |
| Selected-text (denylist, injection-as-data, 250ms restore delay, sanity limit) | **VERIFIED (Fake)** | `ruby_core::selected_text::tests::*` |
| Screen awareness (Blind ON blocks all paths, denylist, UIA->OCR->Vision order) | **VERIFIED (Mocked)** | `ruby_core::screen_awareness::tests::*` |
| Streaming TTS sentence splitting & mid-stream cancel | **VERIFIED (Fake)** | `ruby_core::persona::tests::*` |
| Real battery/Wi-Fi/disk/toast/speaker/mic/keyboard/mouse/screen/hotkeys | **UNVERIFIED-ON-DEVICE** | Requires live Windows session & hardware; see `docs/JARVIS_CHECKLIST.md` |

---

## WHAT WAS NOT DONE
1. **Declarative Skills Loader (`2.7`)**: Documented in `docs/SKILLS_DESIGN.md` only, per spec ("Design only (do NOT build)").
2. **Later-milestone capabilities**: Home automation, camera/face/gesture, multi-agent delegation, and long-term goals/accountability marked `"later"` in `docs/JARVIS_CAPABILITY_MATRIX.md`.
3. **Global OS hotkey hook registration for `Ctrl+Alt+R` and `Ctrl+Alt+B`**: Hotkey configuration fields and Tauri commands (`toggle_blind_mode_cmd`, `capture_selected_text_cmd`) are wired and accessible in Console UI, while low-level global keyboard chord interception for those two new chords remains `UNVERIFIED-ON-DEVICE` (Console button & command work directly).
4. **Installer build & `git push`**: Skipped per explicit instructions.
