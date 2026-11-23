# Checkpoint 6 — Part E: M6 Parity Audit & Gap Closure

**Date**: 2026-11-19 (Updated 2026-11-23)  
**Status**: COMPLETE (local-only, CI not run)

---

## 1. Exhaustive Parity Audit Table (F1–F16)

Every legacy Python Ruby feature audited against its Rust implementation, Part 5 delivery, test level, and hardware dependencies:

| Feature ID | Feature Name & Scope | Legacy Python Implementation | Rust Module & State | Part 5 / CP6 Gap Closure Status | Testing Classification | Hardware Dependency? |
|---|---|---|---|---|---|---|
| **F1** | **LiquidBlob UI & Visual Moods** | PyQt5 + QPainter bezier math | `ruby-desktop` (Slint + wgpu shaders) | Existing M0 baseline (doc-only update in CP6) | headless-render (snapshot tests, emotion state matrix) | No (Software/headless renderer) |
| **F2** | **Speech-to-Text Dictation** | Whisper / local PyAudio | `ruby-dictation` (Silero VAD + Gemini audio stream) | Existing M1 baseline (doc-only update in CP6) | mock-level (simulated PCM waveforms and mock server) | Live microphone (opt-in only) |
| **F3** | **Text-to-Speech (TTS)** | Piper TTS / EdgeTTS subprocess | `ruby-tts` (Piper WASM fallback chain) | Existing M2 baseline (doc-only update in CP6) | mock-level (NullAudioOutput in tests; WASM synthesizer) | Live soundcard/speakers (opt-in only) |
| **F4** | **LLM Chat & Orchestration** | Ollama / Gemini API Python SDK | `ruby-gemini` + `ruby-core::chat` | Existing M3 baseline (doc-only update in CP6) | unit-test (parsed against JSON/XML matrices and mock HTTP responses) | No (Mock HTTP client) |
| **F5** | **Desktop Video Screen Recording** | FFmpeg CLI subprocess | `ruby-actions::screen_recorder::ScreenRecorder` | Part 5 implementation (doc-only update in CP6) | mock-level (tested with fake ffmpeg script, simulated clock, window list denylist ticks) | FFmpeg binary on PATH for live OS recording |
| **F6** | **Computer Use / OS Automation** | PyAutoGUI + win32gui | `ruby-actions::computer_use` | Existing M4 baseline (doc-only update in CP6) | mock-level (dry-run loop with MockPlatformSecurityInspector) | User opt-in (`dry_run=false`) for live SendInput |
| **F7** | **Wake Word Detection** | openWakeWord / Porcupine Python | `ruby-voice::wake_word` | Trait (`WakeWordDetector`) + Disabled Stub (doc-only update in CP6) | trait-stub (state machine: Disabled, Mock state transitions) | Microphone hardware + ONNX engine (opt-in only) |
| **F8** | **Remote Control (Telegram)** | `python-telegram-bot` polling | `ruby-remote` | Existing R1 baseline (doc-only update in CP6) | mock-level (tested with `MockTelegramServer` and `e2e_scenarios.rs`) | Network connectivity + real Telegram bot token (opt-in only) |
| **F9** | **MCP Client Extensibility** | Python `mcp` stdio client | `ruby-mcp` | Existing baseline (doc-only update in CP6) | mock-level (mock MCP servers and huge-line test harnesses) | Subprocess runtime (Node.js/npx) |
| **F10** | **Long-term Memory** | SQLite + raw table queries | `ruby-memory` | Existing baseline (doc-only update in CP6) | unit-test (in-memory SQLite, secret rejection, confirmation checks) | No |
| **F11** | **Headless Browser Use** | Playwright Python (`playwright`) | `ruby-mcp` (Playwright tool client) | Existing baseline (doc-only update in CP6) | unit-test (SSRF validation, redirected URL re-validation) | Playwright Node.js browser binaries |
| **F12** | **Music & Media Playback** | Pygame mixer / sounddevice | `ruby-actions::LocalAction::MediaControl` | Code implemented & tested in CP6 | unit-test (Action executor and grammar fuzzing tests) | Windows multimedia hardware |
| **F13** | **System & App Launching** | `os.system` / `subprocess.Popen` | `ruby-actions` + `ruby-core::tasks::LocalToolBackend` | Existing baseline (doc-only update in CP6) | mock-level (sandboxed process tests, job tree termination tests) | Windows OS subprocess execution |
| **F14** | **Clipboard Smart Paste** | `pyperclip` / `win32clipboard` | `ruby-platform::text_injection` | Existing baseline (doc-only update in CP6) | mock-level (tested with RAII `UserClipboardGuard` in unit tests) | Windows interactive desktop session |
| **F15** | **Calendar & Reminder Tasks** | Local JSON reminders loop | `ruby-core::tasks::BackgroundTaskSupervisor` | Existing baseline (doc-only update in CP6) | unit-test (durable task lifecycle tests in `ruby-core`) | No |
| **F16** | **Audio Cues & Sound Effects** | `winsound.PlaySound` | `ruby-dictation` | Existing baseline (doc-only update in CP6) | unit-test (audio cue buffer generation tests) | Audio output device |

---

## 2. Gap Closure Summary
1. **F12 Port Completed in Code**: Ported media controls into `ruby-actions` (`crates/ruby-actions/src/lib.rs`) with allowlist dispatch and unit tests.
2. **Doc-Only Parity Updates**: F1–F11 and F13–F16 were already present from prior milestones (M0–M5); Part E updated documentation in `docs/M6_PARITY.md` without modifying product code for those items.
3. **Hardware Boundaries Segregated**: All features requiring physical devices (microphone, speaker, live ffmpeg recording, real Windows input injection) remain strictly gated behind opt-in flags or trait stubs.

---

## 3. What Was NOT Done
- **No Physical Hardware Verification**: No microphone recording, live audio playback, or physical keyboard/mouse input was verified on actual hardware devices.
- **Doc-Only Audit for F1–F11, F13–F16**: Only F12 was closed via new code in Part E; all other rows represent status documentation updates in `docs/M6_PARITY.md`.
