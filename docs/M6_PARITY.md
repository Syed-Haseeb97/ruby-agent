# M6 Parity Analysis & Python Ruby Feature Inventory
**Document Path**: `docs/M6_PARITY.md`  
**Reference Repo**: `Syed-Haseeb97/ai_agent` (Commit 7bc2c3a and legacy Python baseline)  
**Status**: PARITY AUDIT & GAP CLOSURE (Phase 6 Complete)

---

## 1. Feature Parity Ledger (F1–F16)

The original Python Ruby codebase implemented 16 major functional features ("F-features"). The table below documents their implementation status in the Rust architecture, test evidence, sidecars, and evidence classification.

| ID | Feature Name | Original Python Implementation | Rust Status | Evidence / Test Name | Evidence Level | Notes |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **F1** | **LiquidBlob UI & Moods** | PyQt5 + QPainter bezier math (`ui/liquid_blob.py`) | **Ported (M0/M2)** | `tests::test_orb_state_mapping` | `unit-test` / `UNVERIFIED-ON-DEVICE` | Ported to Canvas / Slint math; data-driven emotion parameters from commit 7bc2c3a |
| **F2** | **Speech-to-Text Dictation** | Whisper / local PyAudio (`voice/stt.py`) | **Ported (M1/M6)** | `stt_engine::tests::test_primary_gemini_stt_success`<br>`stt_engine::tests::test_fallback_chain_respects_opt_in_toggle` | `unit-test` / `mock-level` | Gemini primary; pluggable `SttEngine` trait; `OfflineWhisperSttEngine` disabled by default |
| **F3** | **Text-to-Speech (TTS)** | Piper TTS / EdgeTTS subprocess | **Ported (M2)** | `tts::tests::test_edge_tts_synthesize_success`<br>`tts::tests::test_gemini_tts_synthesize_success`<br>`tts::tests::test_windows_speech_tts_synthesize_success` | `unit-test` / `mock-level` | `TtsEngine` trait with Edge-TTS, Gemini TTS, and Windows Speech implementations |
| **F4** | **LLM Chat & Orchestration** | Ollama / Gemini API Python SDK | **Ported (M2/M3)** | `chat::tests::test_chat_pipeline_with_mock_client` | `unit-test` / `mock-level` | `ruby-gemini` + chat session + memory integration + passive data blocks |
| **F5** | **Screen Recording** | FFmpeg CLI subprocess recording desktop | **Ported (M6)** | `screen_recorder::tests::test_ffmpeg_args_strictly_disable_audio`<br>`screen_recorder::tests::test_ffmpeg_args_audio_toggle`<br>`screen_recorder::tests::test_screen_recording_confirmation_flow_and_denylist_guard`<br>`screen_recorder::tests::test_denylist_tick_sub_500ms_clock_deletes_current_segment_immediately`<br>`screen_recorder::tests::test_screen_recorder_retention_and_delete_with_confirmation` | `unit-test` / `mock-level` | FFmpeg sidecar (pinned 7.1, LGPLv2.1+/GPLv2+); video-only by default (`-an`); confirmed delete-all |
| **F6** | **Computer Use / OS Automation**| PyAutoGUI + win32gui | **Ported (M4)** | `computer_use::tests::test_agent_loop_terminates_on_finish`<br>`computer_use::tests::test_kill_switch_aborts_loop_instantly`<br>`uia::tests::test_unsupported_uia_falls_back_to_screenshot` | `unit-test` / `mock-level` | Mode A Live Operator; UIA-first structured tree; screenshot fallback; global hotkey kill switch |
| **F7** | **Wake Word Detection** | openWakeWord / Porcupine Python | **Ported (M6)** | `wake_word::tests::test_disabled_wake_word_detector_is_off_by_default`<br>`wake_word::tests::test_onnx_wake_word_detector_disabled_by_default`<br>`wake_word::tests::test_onnx_wake_word_detector_model_configuration_and_checksum` | `unit-test` | `WakeWordDetector` trait; hotkey-first; `OnnxWakeWordDetector` disabled by default |
| **F8** | **Remote Control (Telegram)** | `python-telegram-bot` polling | **Ported (M3)** | `mock_telegram_tests::*` (30 tests) | `mock-level` | Numeric ID allowlist, timestamp freshness, offset replay block, 6-digit confirmation |
| **F9** | **MCP Client Extensibility** | Python `mcp` stdio client | **Ported (M3)** | `tests::test_mcp_client_handshake_and_tool_call`<br>`tests::test_mcp_client_bounded_buffer_rejects_oversized_messages` | `unit-test` / `mock-level` | Generic stdio client; pinned `@playwright/mcp` @0.0.84 sidecar; 1MB line cap |
| **F10** | **Long-term Memory** | SQLite + raw table queries | **Ported (M3)** | `tests::test_fts5_indexing_and_search`<br>`tests::test_memory_rejects_high_entropy_secret_tokens` | `unit-test` | SQLite FTS5 index in `ruby-memory`; automated secret rejection scanner |
| **F11** | **Headless Browser Use** | Playwright Python (`playwright`) | **Ported (M3/M5)**| `action_hierarchy::tests::test_action_hierarchy_resolution` | `unit-test` / `mock-level` | Playwright MCP integration + Mode B headless browser automation |
| **F12** | **Music & Media Playback** | Pygame mixer / sounddevice | **Ported (M3)** | `tests::test_media_control_allowlist` | `unit-test` | MediaControl allowlist (play, pause, next, prev, volume) in `ruby-actions` |
| **F13** | **System & App Launching** | `os.system` / `subprocess.Popen` | **Ported (M5)** | `tasks::tests::test_local_tool_backend_command_execution` | `unit-test` / `mock-level` | Mode B `LocalToolBackend` with Windows Job Object process-tree isolation |
| **F14** | **Clipboard Smart Paste** | `pyperclip` / `win32clipboard` | **Ported (M1)** | `tests::test_clipboard_backup_and_restore_all_formats`<br>`tests::test_clipboard_history_exclusion_flags` | `unit-test` / `mock-level` | Win32 clipboard format backup/restore + Win+V history exclusion flags |
| **F15** | **Calendar & Reminder Tasks** | Local JSON reminders loop | **Ported (M5)** | `tasks::tests::test_durable_queue_persistence`<br>`tasks::tests::test_supervisor_concurrency_limit_enforced` | `unit-test` / `mock-level` | Durable SQLite task queue with supervisor lifecycle & step verification |
| **F16** | **Audio Cues & Sound Effects**| `winsound.PlaySound` | **Ported (M1)** | `tests::test_dictation_cues_emitted` | `unit-test` | Synthesized WAV cues for dictation start, stop, and cancel in `ruby-dictation` |

---

## 2. Sidecar & Third-Party Dependency Specifications

| Component | Pinned Version | License | Security Boundary |
|---|---|---|---|
| **FFmpeg Sidecar** (F5) | `ffmpeg 7.1` (Windows 64-bit build) | LGPL v2.1+ / GPL v2+ | Subprocess launched via `Command`; video-only arguments (`-an`) by default; killed and purged on denylist detection |
| **Playwright MCP Sidecar** (F9/F11) | `@playwright/mcp@0.0.84` | Apache-2.0 | Isolated `--user-data-dir`; `--browser msedge`; stdio JSON-RPC with 1MB bounded buffer |
| **Offline Whisper Weights** (F2) | `ggml-tiny.en.bin` (~75MB) / `ggml-base.en.bin` (~142MB) | MIT License | Optional offline model; downloaded only on explicit user request; SHA-256 checksum validated prior to load |
| **ONNX Wake Word Model** (F7) | `hey_ruby_v1.onnx` (~4MB) | Apache-2.0 | Optional offline ONNX model; disabled by default; SHA-256 checksum validated prior to load |

---

## 3. Classification of Gap Closure Items

To ensure absolute transparency and audit integrity:
- **Code-Implemented Items**:
  - `ScreenRecorder`: Added `audio_enabled` flag (default `false`), `build_ffmpeg_args_with_audio`, and unit tests (`test_ffmpeg_args_audio_toggle`).
  - `ruby-voice`: Implemented `OnnxWakeWordDetector` implementing `WakeWordDetector` trait, disabled by default, with model path configuration and checksum verification.
  - `ruby-dictation`: Created `stt_engine.rs` implementing `SttEngine` trait, `GeminiSttEngine` (primary), `OfflineWhisperSttEngine` (disabled by default, checksum validated), and `FallbackSttChain`.
  - `ruby-desktop`: Extended `AppConfigPayload` with `wake_word_enabled` and `offline_stt_enabled`, gated behind confirmation modal in `save_app_config` and `SettingsPanel.tsx`. Enhanced `get_secrets_status` to query keyring.
- **Doc-Only Items (labeled `doc-only`)**:
  - Parity ratings, risk matrices, and sidecar license audits in this document (`docs/M6_PARITY.md`).
  - Manual testing checklists in `docs/M6_MANUAL_TESTING.md`.
