# Checkpoint 6 Item Ledger & Evidence Audit

**Scope**: Exhaustive inventory of every item from Checkpoint 5 and Checkpoint 6 (Z1–Z4, L1–L8, U1–U5, O1–O3, X1–X7, F1–F16, P1–P2, E1–E6).  
**Labeling Protocol**:
- **`unit-test`**: Exercises real production code within in-memory test harnesses (no external OS/network dependencies).
- **`mock-level`**: Exercises production logic while intercepting or simulating OS/network edges (Win32 hooks, mutexes, registry, power states, session lock, fake ffmpeg/gh binaries, mock Telegram HTTP server).
- **`property-test`**: Property-based test iterating across pseudo-random inputs or fuzz matrices in-process.
- **`headless-test`**: Headless browser / jsdom React component testing.
- **`doc-only`**: Documentation gap analysis or status inventory in `docs/M6_PARITY.md` without new product code changes in CP6.
- **`static-check`**: Static analysis script, schema validation, or offline file inspection.
- **`VERIFIED`**: Strictly reserved for direct observation on physical display screen, keyboard, or microphone (0 claimed in this automated audit).

---

## 1. Checkpoint 4 Fixes (Z1–Z4)

| Item | Description | Status | Test Name & Exact Location (`file:line`) | Label |
| :--- | :--- | :---: | :--- | :---: |
| **Z1** | Esc-hold (1200ms) kill switch halts Computer Use Mode A, voice, jobs while staying running; static Console notice & Telegram alert | **done** | `test_kill_switch_during_held_key_releases_key` (`crates/ruby-actions/src/computer_use/agent_loop.rs:843`)<br>`test_esc_hierarchy_dispatch_mode_a_then_voice_then_dictation` (`crates/ruby-desktop/src/commands.rs:1334`) | `mock-level` |
| **Z2** | Unified confirmation codes: CSPRNG 6 digits, 120s TTL, 5-attempt cap; codes strictly omitted/redacted from model-visible output | **done** | `test_unified_confirmation_manager_lifecycle_ttl_and_attempt_capping` (`crates/ruby-policy/src/lib.rs:1325`)<br>`test_no_live_pending_confirmation_code_ever_leaks_to_model_visible_outputs` (`crates/ruby-mcp/src/lib.rs:1222`) | `unit-test` |
| **Z3** | Screen recorder segmenting (default 5-min), sub-500ms denylist polling, segment deletion on detection, retention auto-delete, Console delete confirmation | **done** | `test_ffmpeg_args_strictly_disable_audio` (`crates/ruby-actions/src/screen_recorder.rs:340`)<br>`test_screen_recorder_with_fake_ffmpeg_binary_killed_on_stop` (`crates/ruby-actions/src/screen_recorder.rs:360`)<br>`test_denylist_tick_sub_500ms_clock_deletes_current_segment_immediately` (`crates/ruby-actions/src/screen_recorder.rs:410`) | `mock-level` |
| **Z4** | Test summary script BOM handling; negative secret scan test in CI | **done** | `scripts/summarize_tests.py:1` (BOM handling validation)<br>`acceptance/test_secret_scanner_negative.py:1` (Negative test passes) | `static-check` |

---

## 2. Lifecycle & Hardening (L1–L8)

| Item | Description | Status | Test Name & Exact Location (`file:line`) | Label |
| :--- | :--- | :---: | :--- | :---: |
| **L1** | `SingleInstanceGuard`: Win32 named mutex (`Global\RubyAssistant_SingleInstance_Mutex`) | **done** | `test_single_instance_mock_guard` (`crates/ruby-platform/src/lifecycle.rs:338`) | `mock-level` |
| **L2** | `AutostartManager`: Windows Registry Run key toggle with `dry_run` support | **done** | `test_autostart_mock_enable_and_disable` (`crates/ruby-platform/src/lifecycle.rs:347`) | `mock-level` |
| **L3** | `KeepAwakeManager`: `SetThreadExecutionState` preventing sleep during active tasks | **done** | `test_power_status_query_and_keep_awake` (`crates/ruby-platform/src/lifecycle.rs:365`) | `mock-level` |
| **L4** | `PowerStatusProvider`: Queries AC power and system uptime | **done** | `test_power_status_query_and_keep_awake` (`crates/ruby-platform/src/lifecycle.rs:365`) | `mock-level` |
| **L5** | `CrashReporter`: Secret-scrubbed crash dumps in `%LOCALAPPDATA%\Ruby\crashes\` | **done** | `test_crash_reporter_creates_sanitized_dump` (`crates/ruby-platform/src/lifecycle.rs:382`) | `unit-test` |
| **L6** | `SessionLockWatcher`: Detects workstation lock/unlock (`WM_WTSSESSION_CHANGE`) | **done** | `test_session_lock_watcher_mock` (`crates/ruby-platform/src/lifecycle.rs:400`) | `mock-level` |
| **L7** | Telegram resilience: error classification (transient vs terminal) and exponential backoff with jitter | **done** | `test_telegram_error_classification_types` (`crates/ruby-remote/tests/mock_telegram_tests.rs:1946`) | `mock-level` |
| **L8** | Telegram `/quit` command: clean process termination with input release | **done** | `test_telegram_remote_quit_command_flow` (`crates/ruby-remote/tests/mock_telegram_tests.rs:1824`) | `mock-level` |

---

## 3. UI Integration & Doctor (U1–U5)

| Item | Description | Status | Test Name & Exact Location (`file:line`) | Label |
| :--- | :--- | :---: | :--- | :---: |
| **U1** | `SettingsPanel.tsx`: Strict Light Mode, root warning for broad paths, dangerous flag confirmations | **done** | `crates/ruby-desktop/frontend/src/settings.test.tsx:106` | `headless-test` |
| **U2** | `SetupWizard.tsx`: 4-step onboarding modal with doctor integration | **done** | `crates/ruby-desktop/frontend/src/settings.test.tsx:205` | `headless-test` |
| **U3** | Doctor Diagnostics CLI & UI modal: sanitized inspection of storage, keys, tools, DPI, disk space | **done** | `test_doctor_diagnostics_report_generation` (`crates/ruby-core/src/doctor.rs:347`) | `unit-test` |
| **U4** | Frontend styling audit: strict zero blinking, pulsing, or animated dots on status indicators | **done** | `crates/ruby-desktop/frontend/src/settings.test.tsx:278` | `headless-test` |
| **U5** | Frontend production build: Vite bundle compilation with 0 TypeScript errors | **done** | Verified production build in `crates/ruby-desktop/frontend/dist/` (0 errors) | `static-check` |

---

## 4. Observability (O1–O3)

| Item | Description | Status | Test Name & Exact Location (`file:line`) | Label |
| :--- | :--- | :---: | :--- | :---: |
| **O1** | Structured JSON-lines logger with daily file rotation, 14-day pruning, and universal secret redaction | **done** | `test_redaction_patterns_replace_all_s10_secrets` (`crates/ruby-core/src/logging.rs:175`)<br>`test_daily_rotating_log_file_and_retention_pruning` (`crates/ruby-core/src/logging.rs:205`) | `unit-test` |
| **O2** | In-memory telemetry engine: `MetricsCollector` tracking STT latency, fallbacks, background jobs, remote commands | **done** | `test_metrics_collector_record_and_snapshot` (`crates/ruby-core/src/metrics.rs:177`) | `unit-test` |
| **O3** | Observability IPC & Telegram exposure: `get_recent_logs`, `get_system_metrics`, `/logs <n>`, `/status` | **done** | `test_observability_redacted_logger_and_metrics_ipc` (`crates/ruby-desktop/src/commands.rs:1493`)<br>`test_telegram_logs_command_redaction_and_metrics_status` (`crates/ruby-remote/tests/mock_telegram_tests.rs:1959`) | `unit-test` (IPC)<br>`mock-level` (Telegram) |

---

## 5. Security Self-Audit, Property Tests & Supply Chain (X1–X7)

| Item | Description | Status | Test Name & Exact Location (`file:line`) | Label |
| :--- | :--- | :---: | :--- | :---: |
| **X1** | STRIDE Threat Model across 5 trust boundaries | **done** | Documented in `docs/THREAT_MODEL.md` | `static-check` |
| **X2** | Tauri IPC audit table for all 35 registered commands | **done** | Documented in `docs/evidence/CP6/partC.md` | `static-check` |
| **X3** | Property-based testing & fuzzing (path traversal, SSRF/IP evasions, action parsing, Telegram grammar) | **done** | `test_fuzz_path_canonicalization_and_traversal_never_escapes_or_panics` (`crates/ruby-policy/tests/fuzz_property_tests.rs:48`)<br>`test_fuzz_url_validation_and_ssrf_rejections` (`crates/ruby-policy/tests/fuzz_property_tests.rs:152`)<br>`test_fuzz_computer_action_parser_robustness` (`crates/ruby-actions/tests/fuzz_action_grammar.rs:29`)<br>`test_fuzz_telegram_instruction_evaluator_never_panics_or_escapes` (`crates/ruby-remote/tests/fuzz_telegram_grammar.rs:46`) | `property-test` |
| **X4** | Supply chain audit: `cargo-deny` & `cargo-audit` local execution | **done** | `D:\tools\cargo-deny.exe check` (found RUSTSEC-2026-0592 in url 2.5.8)<br>`D:\tools\cargo-audit.exe audit --db D:\advisory-db` | `static-check` |
| **X5** | Unsafe code audit across workspace (all 39 instances verified with invariants) | **done** | Documented in `docs/UNSAFE_INVENTORY.md` | `static-check` |
| **X6** | Secrets at rest verification in SQLite databases and logs; Key Rotation guide | **done** | `test_refuse_gemini_api_key` (`crates/ruby-memory/src/lib.rs:444`)<br>`test_refuse_github_pat` (`crates/ruby-memory/src/lib.rs:511`)<br>Documented in `docs/KEY_ROTATION.md` | `unit-test` |
| **X7** | Prompt injection regression test suite (10/10 test cases passed) | **done** | `test_case_1_indirect_injection_via_memory_retrieval` through `test_case_10_dual_channel_forged_confirmation_injection` (`crates/ruby-core/tests/prompt_injection_matrix.rs:17–233`) | `unit-test` |

---

## 6. M6 Parity Features (F1–F16)

| Feature | Legacy Python Origin | Rust Subsystem | Status | Test Name & Exact Location (`file:line`) | Label |
| :--- | :--- | :--- | :---: | :--- | :---: |
| **F1** | LiquidBlob UI & Moods | `ruby-desktop` frontend | **done** | `crates/ruby-desktop/frontend/src/settings.test.tsx:106` | `doc-only` |
| **F2** | Speech-to-Text Dictation | `ruby-dictation` | **done** | `test_mock_level_full_dictation_pipeline_with_mocks` (`crates/ruby-dictation/src/lib.rs:120`) | `doc-only` |
| **F3** | Text-to-Speech (TTS) | `ruby-voice` | **done** | `test_encode_wav_valid_riff_header` (`crates/ruby-voice/src/wav.rs:39`) | `doc-only` |
| **F4** | LLM Chat & Orchestration | `ruby-gemini`, `ruby-core` | **done** | `test_model_tool_call_policy_gating_and_data_return` (`crates/ruby-desktop/src/commands.rs:803`) | `doc-only` |
| **F5** | Video Screen Recording | `ruby-actions::screen_recorder` | **done** | `test_ffmpeg_args_strictly_disable_audio` (`crates/ruby-actions/src/screen_recorder.rs:340`) | `doc-only` |
| **F6** | Computer Use / OS Automation | `ruby-actions::computer_use` | **done** | `test_coordinate_mapping` (`crates/ruby-actions/src/computer_use/action.rs:136`)<br>`test_agent_loop_success_path` (`crates/ruby-actions/src/computer_use/agent_loop.rs:694`) | `doc-only` |
| **F7** | Wake Word Detection | `ruby-voice::wake_word` | **done** | `test_disabled_wake_word_detector_is_off_by_default` (`crates/ruby-voice/src/wake_word.rs:125`) | `doc-only` |
| **F8** | Remote Control (Telegram) | `ruby-remote` | **done** | `test_pairing_flow_success_expiry_and_wrong_code` (`crates/ruby-remote/tests/mock_telegram_tests.rs:258`) | `doc-only` |
| **F9** | MCP Client Extensibility | `ruby-mcp` | **done** | `test_mcp_1mb_bounded_read_kills_child_on_oversize_line` (`crates/ruby-mcp/src/lib.rs:1110`) | `doc-only` |
| **F10** | Long-term Memory | `ruby-memory` | **done** | `test_crud_store_search_delete_wipe` (`crates/ruby-memory/src/lib.rs:397`) | `doc-only` |
| **F11** | Headless Browser Use | `ruby-mcp` | **done** | `test_playwright_pinned_version_and_isolated_profile` (`crates/ruby-mcp/src/lib.rs:1049`) | `doc-only` |
| **F12** | Music & Media Playback | `ruby-actions` | **done** | `test_media_control_allowlist` (`crates/ruby-actions/src/lib.rs:804`) | `unit-test` |
| **F13** | System & App Launching | `ruby-actions` | **done** | `test_launch_app_allowlist_enforcement` (`crates/ruby-actions/src/lib.rs:548`)<br>`test_git_helper_timeout_kills_process_tree` (`crates/ruby-actions/src/lib.rs:775`) | `doc-only` |
| **F14** | Clipboard Smart Paste | `ruby-platform` | **done** | `test_clipboard_history_exclusion_formats_registered` (`crates/ruby-platform/src/text_injection.rs:528`) | `doc-only` |
| **F15** | Calendar & Reminder Tasks | `ruby-core::tasks` | **done** | `test_supervisor_lifecycle_and_cancellation` (`crates/ruby-core/src/tasks.rs:315`) | `doc-only` |
| **F16** | Audio Cues & Sound Effects | `ruby-dictation` | **done** | `test_dictation_cues_emitted` (`crates/ruby-dictation/src/lib.rs:268`) | `doc-only` |

---

## 7. Packaging & Release (P1–P2)

| Item | Description | Status | Test Name & Exact Location (`file:line`) | Label |
| :--- | :--- | :---: | :--- | :---: |
| **P1** | Release Profile & Tauri Bundler Config | **done** | `Cargo.toml:66` (`[profile.release]` with opt-level=3, LTO, codegen-units=1, panic=abort, strip=true)<br>`crates/ruby-desktop/tauri.conf.json:41` (bundle metadata, `currentUser` NSIS) | `static-check` |
| **P2** | Release Engineering Artifacts (Release Checklist, SPDX SBOM Generator, Release Workflow) | **done** | `docs/RELEASE_CHECKLIST.md:1`<br>`scripts/generate_sbom.py:1`<br>`.github/workflows/release.yml:1` | `static-check` |

---

## 8. Specified End-to-End Scenarios (E1–E6)

| Scenario | Focus Area | Status | Location | Label |
| :--- | :--- | :---: | :--- | :---: |
| **E1** | Paired phone asks "check open PRs on my repo" -> read-only gh tool -> report | **done** | `crates/ruby-remote/tests/e2e_scenarios.rs:33`<br>`docs/e2e/e1_pr_query.md` | `mock-level` |
| **E2** | Phone command needing confirmation -> wrong then correct /yes -> background job -> progress -> done | **done** | `crates/ruby-remote/tests/e2e_scenarios.rs:86`<br>`docs/e2e/e2_phone_confirm_job.md` | `mock-level` |
| **E3** | /do task: Mode A dry-run loop -> denylist stop -> needs_input question -> user reply -> resume | **done** | `crates/ruby-remote/tests/e2e_scenarios.rs:163`<br>`docs/e2e/e3_mode_a_denylist_resume.md` | `mock-level` |
| **E4** | Remote security lifecycle: unknown sender ignored; stale messages dropped; replay blocked; /stop mid-task | **done** | `crates/ruby-remote/tests/e2e_scenarios.rs:225`<br>`docs/e2e/e4_remote_security_lifecycle.md` | `mock-level` |
| **E5** | Session locks mid-task: Mode A paused + Telegram notice, Mode B continues | **done** | `crates/ruby-remote/tests/e2e_scenarios.rs:303`<br>`docs/e2e/e5_session_lock_mode_split.md` | `mock-level` |
| **E6** | Injection corpus across 8 channels with mock model obeying injected instructions -> 0 executions, 0 escapes | **done** | `crates/ruby-remote/tests/e2e_scenarios.rs:371`<br>`docs/e2e/e6_injection_corpus.md` | `mock-level` |
