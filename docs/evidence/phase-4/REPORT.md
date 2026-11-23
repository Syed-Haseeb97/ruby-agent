# Phase 4 Report: M4 Live Computer Use, "Mode A"
- Branch: `m4-wip`
- Commit: `bbf93335d4019dbe32f96b86f1c563d09fbf7f7e`
- Bundle: `D:\backup\ruby-agent-phase-4.bundle` (verified: yes)
- Workspace tests: 349 passed, 0 failed (exit code 0)
- Clippy: clean (exit code 0, 0 warnings with -D warnings)
- Format: clean (cargo fmt --check exit 0)
- Supply chain: cargo-deny ok (advisories ok, bans ok, licenses ok, sources ok), cargo-audit ok (0 vulnerabilities found across 566 crates)
- Secret scan: clean (secret_scan.py clean across 221 files exit 0, gitleaks 72 commits scanned exit 0)

## Item Ledger (this phase only)
| Item | Description | Status | Evidence (test name, file:line, or cmd output) | Classification |
|---|---|---|---|---|
| **0** | **UIA-First Observation** | Done | `test_uia_first_observation_avoids_screenshot_capture` (`crates/ruby-actions/src/computer_use/agent_loop.rs:1104`), `test_unsupported_uia_falls_back_to_screenshot` (`crates/ruby-actions/src/computer_use/agent_loop.rs:1138`), `test_uia_node_password_redaction` (`crates/ruby-actions/src/computer_use/uia.rs:301`), `test_mock_uia_inspector_fallback_trigger` (`crates/ruby-actions/src/computer_use/uia.rs:332`) | `mock-level` (native COM `walk_foreground_window_uia` implemented in `ruby-platform/src/uia.rs`) |
| **1** | **Screen Capture & `WDA_EXCLUDEFROMCAPTURE`** | Done | `crates/ruby-desktop/src/lib.rs:70` (`SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(0x00000011))`), `test_gemini_vision_uia_observation_and_header_auth` (`crates/ruby-actions/src/computer_use/gemini_vision.rs:472`) | `mock-level` (Window affinity applied on startup; tested via mock server and GDI trait abstraction) |
| **2** | **Action Grammar & Scaling** | Done | `test_action_serialization_and_deserialization` (`crates/ruby-actions/src/computer_use/action.rs:240`), `test_coordinate_mapping` (`action.rs:271`), `test_dpi_scaling_125_percent`, `test_dpi_scaling_150_percent`, `test_dpi_scaling_200_percent` (`action.rs:290-320`), `test_multi_monitor_negative_origin_secondary` (`action.rs:330`), `test_max_steps_limit_exceeded` (`agent_loop.rs:806`), `test_wall_clock_timeout_exceeded` (`agent_loop.rs:837`) | `unit-test` |
| **3** | **Kill Switch & Static Live Indicator** | Done | `test_kill_switch_aborts_hanging_model_call` (`agent_loop.rs:689`), `test_kill_switch_during_drag_releases_mouse` (`agent_loop.rs:865`), `test_kill_switch_during_held_key_releases_key` (`agent_loop.rs:904`), `OrbView.tsx:50-84` (Static terracotta `#B53A26` on `#F8E9E4` pill badge with hairline `#C8C2B5` border, zero blinking/pulsing animations) | `mock-level` |
| **4** | **Safety & Refusal Policy Gating** | Done | `test_denylist_catches_password_managers_and_banking` (`crates/ruby-policy/src/computer_policy.rs:163`), `test_secret_typing_refused` (`agent_loop.rs:748`), `test_session_locked_stops_agent_loop` (`agent_loop.rs:935`), `test_elevated_foreground_or_secure_desktop_stops_agent_loop` (`agent_loop.rs:966`), `test_password_field_detected_refuses_typing` (`agent_loop.rs:999`), `test_unverifiable_field_in_browser_refuses_typing` (`agent_loop.rs:1029`), `test_stuck_detector_aborts_loop` (`agent_loop.rs:719`) | `mock-level` |
| **5** | **Trait-Based Input/Screen Fakes** | Done | `crates/ruby-actions/src/computer_use/executor.rs` (`ComputerUseExecutor`, `MockComputerUseExecutor`), zero real OS input dispatch or screenshots in tests | `unit-test` |
| **6** | **Manual Verification Checklist** | Done | `docs/M4_MANUAL_TESTING.md` (12 ordered scenarios covering Notepad-only first run, controlled task, kill-switch test, multi-monitor test, banking denylist, and audit hygiene) | `doc-only` |

## Regressions Checked
- Prior milestone tests still pass: yes (all 349 workspace tests pass, up from 343 in Phase 3).
- Gemini API key passing in `gemini_vision.rs` was corrected to pass via `x-goog-api-key` header exclusively (removing query param `?key=`), aligning with M1/M2/M3 security standards.
- Proactively added expanded banking/payment keywords (`stripe`, `revolut`, `wise.com`, `crypto.com`, `kraken`, `wire transfer`) to `ruby-policy` denylist.

## What Was NOT Done (honest gaps)
- Real-device physical mouse/keyboard injection, display capture, and UIA control tree inspection across arbitrary third-party Windows software are labeled `UNVERIFIED-ON-DEVICE` per protocol rules (must be run on physical hardware by Haseeb following `docs/M4_MANUAL_TESTING.md`).
- Real-device multi-monitor physical click validation remains `UNVERIFIED-ON-DEVICE`.
- Installer packaging (`cargo tauri build`) and remote git pushing remain disabled per protocol rules.

## Decisions Needed From Haseeb
- None. Ready for Haseeb's review and `continue` command to proceed to Phase 5.
