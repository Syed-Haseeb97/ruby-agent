# Ruby Assistant: Full-System Verification Status

**Repository**: `Syed-Haseeb97/ruby-agent`  
**Current Branch**: `m8-wip`  
**Owner / Reviewer**: Syed Haseeb  
**Audit Date**: 2026-11-24 (Phase 9 Hardening & Feature Wire Pass)  
**Standard**: Harsh and specific evidence standards. Real hardware behaviors are classified as `UNVERIFIED-ON-DEVICE` until physically observed and confirmed by Haseeb on real hardware. Automated test coverage is classified as `unit-test`, `mock-level`, `randomized-loop test`, `headless-test`, or `static-check`.

---

## 1. Executive Summary & Verification Matrix

| Milestone | Domain / Capability | Automated Evidence | Hardware / Live Evidence | Implementation Status |
|:---:|---|:---:|:---:|:---:|
| **M0** | **Foundation & Liquid Orb Window** | `unit-test` (18 tests) | `UNVERIFIED-ON-DEVICE` | **COMPLETE** |
| **M1** | **Wispr Flow-style System Dictation** | `unit-test` / `mock-level` (17 tests) | `UNVERIFIED-ON-DEVICE` | **COMPLETE** |
| **M2** | **Chat Pipeline, TTS & Liquid Orb Emotions** | `unit-test` / `randomized-loop test` (106 tests) | `UNVERIFIED-ON-DEVICE` | **CHAT + ORB REAL; ALL TTS ENGINES `STUBBED`** |
| **M3** | **Tools, MCP Client, Policy & Remote Hardening** | `unit-test` / `mock-level` (60 tests) | `UNVERIFIED-ON-DEVICE` | **COMPLETE (`MockLiveSession` FALLBACK `STUBBED`)** |
| **M4** | **Mode A: Live Computer Use Operator** | `unit-test` / `mock-level` (57 tests) | `UNVERIFIED-ON-DEVICE` | **WIRED TO IPC + OCR TIER + TESTS** |
| **M5** | **Mode B: Background Tasks & Action Hierarchy** | `unit-test` / `mock-level` (86 tests) | `UNVERIFIED-ON-DEVICE` | **QUEUE/JOB OBJECT REAL; `BackgroundTaskSupervisor::submit` `STUBBED`** |
| **M6** | **Feature Parity Gap Closure** | `unit-test` / `headless-test` (46 tests) | `UNVERIFIED-ON-DEVICE` | **`OfflineWhisper` PLACEHOLDER & WAKE-WORD DETECTOR `STUBBED`** |
| **M7** | **Mission Mode Overnight Orchestration** | `unit-test` / `subprocess-run` (17 tests) | `UNVERIFIED-ON-DEVICE` | **GEMINI OFF-BY-DEFAULT + AUTO-ROLLBACK TOGGLE + REAL DRY RUN PASS** |
| **TOTAL** | **Full Workspace Suite** | **452 passed; 0 failed; 3 ignored (455 total)** | **52 checklist items ready** | **PHASE 10 LIVE REMOTE PROGRESS COMPLETE** |

---

## 2. Granular Feature Ledger & Verification Evidence

### Milestone M0: Foundation & Orb Window
- **F1 LiquidBlob Rendering & Shader Math**: `unit-test` (`test_orb_state_mapping`). Visual parity against commit `7bc2c3a` is `UNVERIFIED-ON-DEVICE`.
- **Window Transparency & Click-Through**: `unit-test` (Win32 flag calculation). Physical transparency and mouse pass-through is `UNVERIFIED-ON-DEVICE`.
- **Alt+Tab and Taskbar Exclusion**: `unit-test` (Tauri config validation). Physical taskbar hiding is `UNVERIFIED-ON-DEVICE`.
- **Screen Capture Exclusion (`WDA_EXCLUDEFROMCAPTURE`)**: `unit-test` (Win32 API invocation asserted in unit test). Physical Snipping Tool exclusion is `UNVERIFIED-ON-DEVICE`.

### Milestone M1: Dictation & Text Injection
- **Pre-roll Ring Buffer**: `unit-test` (`test_mock_level_pre_roll_preserves_speech_starting_at_100ms_before_250ms_commit`). Physical audio capture is `UNVERIFIED-ON-DEVICE`.
- **Start-Menu Dummy Key Suppression**: `unit-test` (`test_engine_level_hotkey_to_engine_preroll_and_early_release`). Physical Win key tap is `UNVERIFIED-ON-DEVICE`.
- **Modifier Release Safety (Both Ctrl+Win released)**: `unit-test`. Physical release timing is `UNVERIFIED-ON-DEVICE`.
- **Hands-Free Mode (3.5s silence & 5min limit)**: `unit-test` (`test_hands_free_safety_rules`). Physical mic streaming is `UNVERIFIED-ON-DEVICE`.
- **UI Automation `IsPassword` Field Guard**: `unit-test` (`test_is_password_field_guard`). Pure decision `is_password_control(style, pw_char, class_name) -> bool` tested with real Win32 cases and UIA mock (fail-closed). Physical browser password field is `UNVERIFIED-ON-DEVICE`.
- **UIPI Foreground Elevation Detection**: `unit-test` (`test_elevation_check`). Physical UAC elevated command prompt is `UNVERIFIED-ON-DEVICE`.
- **API Key Header-Only Routing**: `unit-test` (`test_case_13_credential_exfiltration_via_url_query_parameters`). Clean header routing confirmed via test.
- **Clipboard Backup/Restore & History Exclusion**: `unit-test` (`test_clipboard_backup_and_restore_all_formats`, `test_clipboard_history_exclusion_flags`). Unit test asserts that the paste path writes `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory` with DWORD 0 alongside the payload. Physical `Win+V` exclusion is `UNVERIFIED-ON-DEVICE`.

### Milestone M2: Chat Pipeline, TTS & Liquid Orb Emotions
- **TTS Engines (`EdgeTtsEngine`, `GeminiTtsEngine`, `WindowsSpeechEngine` / `WindowsSpeechTtsEngine`) — `STUBBED`**: All three TTS engine implementations in `crates/ruby-core/src/tts.rs` and `crates/ruby-voice/src/tts.rs` currently return static placeholder RIFF WAV headers/bytes (`"sample-audio"`, `"gemini-audio"`, `"windows-speech"`, etc.) without live Edge-TTS/Gemini-TTS/SAPI synthesis.
- **TTS Audio Hardware Playback**: `WIRED TO RODIO SINK + TESTS`. `TtsPlaybackController::play` is wired to `rodio::OutputStream::try_default()` and `rodio::Sink` for actual WAV playback + interruption (`TtsPlaybackController::cancel`), though the TTS synthesizers feeding it are **`STUBBED`**. Real audible acoustic output heard by human ears is `UNVERIFIED-ON-DEVICE`.
- **Speech Interruption & Esc Priority**: `unit-test` (`test_playback_controller_cancel`). Physical ear interruption is `UNVERIFIED-ON-DEVICE`.
- **Emotion Enum & Parser**: `unit-test` + `randomized-loop test` (`test_property_emotion_parser_1000_fuzz_iterations_never_panics`, `test_property_emotion_state_transitions_all_valid`). 1,000 randomized loop iterations passed.
- **Decoupled Task & Emotion States**: `unit-test` (`test_strict_decoupling_of_task_status_operational_state_and_emotion`).
- **Chat Pipeline & SQLite FTS5 Memory**: `unit-test` (`test_chat_pipeline_with_sqlite_fts5_memory_search`).

### Milestone M3: Tools, MCP Client, Policy & Remote Hardening
- **`ruby-policy` Risk Classes & Allowlist Gating**: `unit-test` (37 tests in `ruby-policy`).
- **`ApprovalMode` Decision Engine**: `unit-test` (`test_default_tool_security_policy_enforces_approval_mode`). Wired into `DefaultToolSecurityPolicy::validate_tool_call` to gate Plan (read-only), AutoEdit (auto-approves file edits, prompts shell commands), and Yolo (requires sandbox).
- **`BrowserSafetyPolicy` Integration**: `unit-test` (`test_policy_gated_tool_manager_enforces_browser_safety_policy`). Wired into `ruby-mcp` (`PolicyGatedToolManager`) gating Playwright browser tools with domain allowlists, internal scheme blocks, action count caps, and form-fill confirmations.
- **`project_context` Instructions**: `unit-test` (`test_project_context_loads_trusted_ruby_md`). Wired into prompt builder; loads `RUBY.md` for explicitly trusted directories only.
- **Generic MCP Client & Pinned `@playwright/mcp@0.0.84` Sidecar**: `unit-test` / `mock-level` (15 tests in `ruby-mcp`). Real headless browser driving is `mock-level` in tests.
- **Passive Data Quarantine & Prompt Injection Defenses**: `mock-level` (14 tests in `tests/prompt_injection_matrix.rs`).
- **Telegram Remote Hardening & Live Remote Progress**: `mock-level` (32 integration tests in `mock_telegram_tests`). Full `ProgressTracker` integration with runner/observer split, 5-second rate limiting on step transitions, `/status` and `/progress` view formatting (`done / current / remaining`), non-disruptive mid-task inquiries (`"where are we"`, `"status"`, `"kya hua"`), and `/mission <goal>` remote orchestration with strict workspace confinement and gemini gate. Physical smartphone push is `UNVERIFIED-ON-DEVICE`.
- **Antigravity CLI (`agy`) Bridge**: `unit-test` (`test_agy_bridge_argv_only`). Strictly enforces argv array isolation against command injection.

### Milestone M4: Live Computer Use ("Mode A")
- **Mode A Agent Loop Execution**: `WIRED TO IPC + OCR TIER + TESTS`. `start_computer_use_task` resolves `ProviderChain` (`ProviderChainComputerUseClient`), connects `WindowsComputerUseExecutor`, and runs `ComputerUseAgentLoop`. Strips image bytes for text-only providers, feeding the structural UIA/OCR observation text list `[id] role "name" (x,y,w,h)`. Returns explicit error if key or OS executor is absent; zero mock fallback in non-test builds.
- **OCR Observation Tier**: `unit-test` (`test_windows_media_ocr_offline_tier`, `test_ocr_tier_tesseract_fallback_on_empty`). Step 2 offline observation engine via `Windows.Media.Ocr` generating standard bounding box elements `[id] role "name" (x,y,w,h)`, with Tesseract fallback on empty fixture sets.
- **Browser Action Safety**: `unit-test` (`test_live_mode_browser_safety_policy_caps_runaway_actions`). Wired into `ComputerUseAgentLoop` to bound live browser actions.
- **Windows UI Automation (UIA) Tree-First Observation**: `unit-test` / `mock-level` (`test_unsupported_uia_falls_back_to_screenshot`). Physical UIA COM traversal on real windows is `UNVERIFIED-ON-DEVICE`.
- **Screenshot Fallback**: `unit-test` / `mock-level`. Physical capture of unsupported windows is `UNVERIFIED-ON-DEVICE`.
- **Global Hotkey Kill Switch**: `unit-test` (`test_kill_switch_aborts_loop_instantly`). Tests both immediate pre-cancellation and mid-flight abort with input release. Physical keyboard chord is `UNVERIFIED-ON-DEVICE`.
- **Sensitive Context Denylist (Banking/Crypto/Passwords)**: `unit-test` (`test_computer_policy_denylist`).
- **Static Live Indicator**: `headless-test` (Vitest: asserted `#B53A26` on `#F8E9E4` pill without blinking/pulsing classes).

### Milestone M5: Background Tasks ("Mode B")
- **`BackgroundTaskSupervisor::submit` — `STUBBED`**: In `crates/ruby-core/src/tasks.rs`, `submit()` creates durable SQLite records and acquires the concurrency semaphore, but ignores `_backend`, sleeps 50ms, and emits a static completion string rather than executing real tool steps.
- **4-Tier Action Hierarchy**: `unit-test` (`test_action_tier_ordering_and_classification`, `test_mode_b_blocks_gui_computer_use`).
- **GUI Isolation Rejection (`GUI_ISOLATION_REQUIRED`)**: `unit-test` (`test_local_tool_backend_gui_isolation_required`).
- **Single Environment Concurrency Semaphore (Limit 1)**: `unit-test` (`test_background_supervisor_concurrency_limit`).
- **Windows Job Object Process-Tree Isolation**: `unit-test` (`test_background_task_supervisor_lifecycle_and_cancellation`, `test_background_task_supervisor_timeout`).
- **Segmented Console Mode Switcher & Non-Intrusive Notifications**: `headless-test` (Vitest: 8 passed).

### Milestone M6: Feature Parity Gap Closure
- **F5 Screen Recording Hardening**: `unit-test` (`test_ffmpeg_args_strictly_disable_audio`, `test_ffmpeg_args_audio_toggle`, `test_denylist_tick_sub_500ms_clock_deletes_current_segment_immediately`, `test_screen_recorder_retention_and_delete_with_confirmation`). Pinned sidecar: `ffmpeg 7.1` (LGPL v2.1+ / GPL v2+). Real desktop video encoding is `UNVERIFIED-ON-DEVICE`.
- **F7 Wake Word Trait & Detectors (`DisabledWakeWordDetector`, `OnnxWakeWordDetector`) — `STUBBED`**: `DisabledWakeWordDetector` always returns `false`; `OnnxWakeWordDetector` is library/tests only and is not wired into a continuous desktop microphone capture stream. Live microphone acoustic detection is `UNVERIFIED-ON-DEVICE`.
- **F2 Pluggable SttEngine & `OfflineWhisperProvider` — `STUBBED` (without injected transcriber)**: In `crates/ruby-core/src/provider_chain.rs`, `OfflineWhisperProvider::generate` returns placeholder `"[OFFLINE_WHISPER_TRANSCRIPTION_RESULT]"` when `transcribe_fn` is `None`. Real offline microphone stream inference is `UNVERIFIED-ON-DEVICE`.
- **Gemini Live Session (`MockLiveSession`) — `STUBBED`**: `MockLiveSession` (`crates/ruby-gemini/src/live_session.rs`) and its `live::connect_stub` fallback simulate session events in offline/non-`live-api` mode (`commands.rs` also falls back to `MockLiveSession` unless `GEMINI_API_KEY` + `voice-live` are active).
- **Settings UI & Dynamic Provider Chain**: `unit-test` / `headless-test` (`crates/ruby-desktop/frontend/src/settings.test.tsx` 10 passed). Provides provider chain reordering, custom provider creation/removal, static provider status capsule (no blinking/pulsing), live "test provider" ping button, dangerous toggle for Gemini CLI with modal confirmation, and auto-rollback on failure toggle under Mission Settings defaulting to true. Changes apply dynamically without application restart.
- **Autonomous TaskRouter & Safe Suggestion**: `unit-test` (`crates/ruby-core/src/task_router.rs` 5 tests, 94 labeled requests in core matrix, plus 40 unseen requests in `tests/task_router_blind_40.rs`). Two-layer classification: Layer 1 keyword/regex rules with adversarial prefix stripping, negative constraint filtering (covering "don't bother", "avoid", "no need to", "instead of"), and inquiry disambiguation; Layer 2 lightweight model fallback via `ProviderChain`; safe default is `TaskClassification::Chat`. Achieved 95.00% accuracy (38/40) on the blind 40 benchmark with 2 honest discrepancies left unforced. Wired into `send_chat_message` as a purely visible UI suggestion (`suggested_action` in `ChatTurnResult` and `task_suggestion` event). Strictly asserts that it NEVER auto-starts computer use or mission mode without an explicit user click.

### Milestone M7: Mission Mode Overnight Orchestration
- **AgyClient Trait & Real Subprocess Backends**: `WIRED TO IPC + TESTS`. Implemented `ProcessAgyClient` (spawning `agy`, argv-only, `--dangerously-skip-permissions` for file edits, tree-cancellation, size-capped output), `GeminiCliClient` (spawning `gemini`, argv-only, `GEMINI_API_KEY` auth, `GEMINI_CLI_TRUST_WORKSPACE=true` for explicit mission workspace only, strictly defaulted OFF in settings), and `FallbackAgyClient` with automatic failover. Backend selection in `start_mission_mode` enforces `gemini_cli_enabled: false` by default, rejecting any request for the `"gemini"` runner unless explicitly enabled. Unit tests: 17 tests passed.
- **Git Checkpointing & Safe Rollback**: `unit-test` (`test_checkpoint_manager_temp_index_and_uncommitted_untracked_and_ignored_files`, `test_auto_rollback_configurable`). Rewritten CheckpointManager strictly avoids modifying the real `.git/index`. Allocates temporary isolated index (`GIT_INDEX_FILE`), records working tree commit under `refs/ruby/checkpoints/<step_id>`, and rolls back via `git restore --source=<sha> --worktree -- .` followed by `git clean -fd`. Hardened in Phase 10: `git clean -fd` exit status is strictly asserted and propagated. Automatic rollback is configurable via `MissionConfig::auto_rollback_on_failure` and exposed in Settings (default `true`). Checkpoint references under `refs/ruby/*` are strictly local to the workstation and must never be pushed to remotes. Never runs `reset --hard` and asserts HEAD never moves.
- **Supervised Mission Dry Run with Real `agy.exe`**: `subprocess-run` (`test_supervised_mission_dryrun_real_agy_step_and_rollback` and `test_supervised_mission_dryrun_real_agy_mutations_and_rollback`). Marked `#[ignore]`, dynamic `agy` path from `AGY_PATH` or PATH, isolated temp directory via `std::env::temp_dir()`. Executed live Step 1 on scratch git repository with host `agy.exe`, took checkpoint under `refs/ruby/checkpoints/`, verified worktree mutations created by agy itself (`M initial_work.txt`, `?? created_by_agy.txt`), and executed rollback. Asserted zero remaining mutations, untracked file removal, bit-for-bit file restoration, and HEAD commit preservation. Raw unedited logs saved to `docs/evidence/phase-10/dryrun_raw.txt` and `docs/evidence/phase-10/dryrun_agy_mutations_raw.txt` (exit code 0).
- **Hard Guardrails (Kill Switch, 8h Timeout, 30 Step Cap)**: `unit-test` (`test_mission_kill_switch_halts_instantly`, `test_mission_wall_clock_timeout_enforced`, `test_mission_step_cap_enforced`).
- **Stall & Loop Detector**: `unit-test` (`test_mission_stall_detector_stops_loop`).
- **Unattended Policy Gating (Git push blocked, destructive skipped)**: `unit-test` (`test_mission_destructive_actions_skipped_and_logged`).
- **Bounded Output Buffer (100KB Cap)**: `unit-test` (`test_mission_output_size_cap_truncated`).
- **Workspace Confinement (Drive D: only, Drive C: off-limits)**: `unit-test` (`test_mission_workspace_root_confinement_rejects_drive_c`).
- **Redacted Audit Log & Morning Summary**: `unit-test` (`test_mission_audit_log_redaction`).

---

## 3. What Was NOT Done / What Requires Real Hardware Testing

1. **Physical On-Device Testing (50 Items in `docs/ON_DEVICE_CHECKLIST.md`)**:
   - Automated test coverage cannot substitute for human visual inspection of floating window transparency, audio cues, real microphone acoustic characteristics, physical hotkey latency, and multi-monitor DPI scaling. All 50 checklist items remain `UNVERIFIED-ON-DEVICE` pending Haseeb's test run.
2. **Real Audio Acoustic Output (Ear Verification)**:
   - While `TtsPlaybackController::play` is now wired to `rodio::OutputStream::try_default()` and `Sink`, actual audible perception through physical speakers or headphones remains `UNVERIFIED-ON-DEVICE` until physically verified per `docs/M2_MANUAL_TESTING.md`.
3. **Real Audio Hardware Microphone Capture**:
   - `CpalAudioCapture` and microphone input streams are tested via synthetic ringbuffers and mock audio sources.
   - Live dictation and wake word listening on real physical microphones is `UNVERIFIED-ON-DEVICE`.
4. **Live Desktop Video Capture**:
   - `ScreenRecorder` tests invoke mock batch scripts that simulate FFmpeg processes, verifying arguments, denylist monitoring, and retention deletion. Real desktop screen capture via `gdigrab` on physical GPU is `UNVERIFIED-ON-DEVICE`.
5. **Remote Mobile Push**:
   - Telegram bot integration is tested against offline mock HTTP servers with simulated update vectors. Real smartphone push notifications require live cellular connection and are `UNVERIFIED-ON-DEVICE`.
6. **No Remote Push or Installer Build**:
   - Per standing protocol, git remote push is NOT performed, and `cargo tauri build` installer generation is NOT executed.
7. **Wake Word Continuous Microphone Stream**:
   - `OnnxWakeWordDetector` is implemented and unit-tested behind settings toggle (`wake_word_enabled`), but continuous microphone background stream listening is **library + tests, not wired into continuous desktop microphone stream (disabled by default)**.
8. **Security Advisory Audit Disclosures**:
   - `RUSTSEC-2026-0459` (bundled SQLite CVE in `libsqlite3-sys` < 0.39.0): **FIXED** by upgrading `rusqlite` to `0.41.1` and `libsqlite3-sys` to `0.39.1`. Ignore entry removed from both `deny.toml` and `.cargo/audit.toml`.
   - Ignored advisories in `.cargo/audit.toml`:
     - `RUSTSEC-2026-0543` (`chrono`): unmaintained notice, transitive dependency via `rusqlite`/`env_logger`, no exploit.
     - `RUSTSEC-2024-0370` (`proc-macro-error`): unmaintained notice, transitive compile-time macro via `tauri` v2, no runtime impact.
     - `RUSTSEC-2024-0429` (`glib`): unsoundness in Iterator, transitive Linux wry dependency, not compiled/linked on Windows.
