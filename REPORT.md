# M0 / M1 On-Device Fix & Console Redesign Report

## Root-Cause Findings

### A1. White Box Around the Orb
1. **DWM per-pixel alpha compositing**: `configure_orb_window_win32` (`crates/ruby-desktop/src/lib.rs`) previously set only `DWMWA_NCRENDERING_POLICY = DWMNCRP_DISABLED` and `WS_EX_LAYERED`, without calling `DwmExtendFrameIntoClientArea(hwnd, &MARGINS { -1, -1, -1, -1 })` or setting `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND`.
2. **WebView2 default background**: `orb_win.set_background_color(Some(Color(0, 0, 0, 0)))` was not called in `setup`, leaving WebView2's default opaque white backing before/behind the CSS canvas.
3. **HTML/CSS**: `crates/ruby-desktop/frontend/index.html` did not set `background: transparent` on `html, body, #root`, and `OrbView.tsx` / `tauri.conf.json` used a `300x280` window instead of `72x72`.
- **Fix**: Added `set_background_color(Some(Color(0,0,0,0)))`, `DwmExtendFrameIntoClientArea(-1)` + `DWMWCP_DONOTROUND`, `background: transparent` on `html, body, #root`, `72x72` default size, and startup logging + static test `test_tauri_conf_orb_flags`.

### A5. Thinking Animation Reliability
1. **TTS `on_end` clobber race**: In `crates/ruby-desktop/src/commands.rs`, `send_chat_message` spawned TTS playback whose `on_end` closure unconditionally reset `orb.operational = OperationalState::Idle` even if a second request had already started `Thinking`.
2. **Fix**: Added `OperationalState::Transcribing` and `OrbStateMachine` in `crates/ruby-core/src/lib.rs` with monotonic `req_id` tracking, transition logging (`orb_state_transition`), and 6 unit tests covering fast response, error, cancel, overlapping requests, and late events after idle. Replaced `300 deg/sec` spin with slow `90 deg/sec` continuous meridian rotation (zero pulsing/blinking).

### A6. Default TTS Engine & Why Speech May Be Silent
- **Default chain** (`crates/ruby-desktop/src/lib.rs:124`): `EdgeTtsEngine` -> `GeminiTtsEngine` -> `WindowsSpeechEngine`.
- **Why speech was silent**: `TtsPlaybackController::play` (`crates/ruby-core/src/tts.rs:313-355`) caught `OutputStream::try_default`, `Sink::try_new`, and `rodio::Decoder::new` errors only at `tracing::debug!` and silently fell back to a 200ms sleep loop (`!played_real`), while `send_chat_message` swallowed synthesis errors with `.unwrap_or_else(|_| (vec![], "none"))`.
- **Fix**: Added `TtsPlaybackController::play_with_diagnostics` and `test_voice_pipeline` command (Settings -> Advanced -> **Test voice**), surfacing every stage and exact error in the UI.

### B1 & B2. Dictation Answering Questions & Stray `"cargo run -p ruby-desktop"` Text
1. **Why Gemini answered `"what's the weather in Tamil Nadu"` with a May 2024 multi-paragraph response and an `"antigravity.exe"` section**:
   - `crates/ruby-dictation/src/engine.rs:220-222` calls `self.dictation_client.transcribe_and_cleanup(&wav_bytes, proc_ref)`, passing the foreground process name (e.g. `"ruby-desktop.exe"`, `"antigravity.exe"`) as the 2nd argument.
   - `crates/ruby-core/src/provider_chain.rs:1121-1131` (`ProviderChainDictationClient`, which is the live client wired in `lib.rs:593`) treated that 2nd argument as **`prompt_override`** and left `req.system_instruction = None`! Thus Gemini received `"antigravity.exe"` / `"ruby-desktop.exe"` as the prompt with NO `DICTATION_SYSTEM_PROMPT` and acted as a general chatbot.
   - **Fix**: Updated `ProviderChainDictationClient::transcribe_and_cleanup` to pass `target_process_name` as context, always attach `DICTATION_SYSTEM_PROMPT` + `temperature: 0.0`, and enforce `sanity_check_transcription` (word-per-second bound, no markdown headers, no code fences, no conversational preambles).
2. **Why stray `"cargo run -p ruby-desktop"` appeared**:
   - `crates/ruby-platform/src/text_injection.rs:125-198` (`paste_text_with_clipboard_restore`) snapshots the user's clipboard (which contained `"cargo run -p ruby-desktop"`), writes the dictated text, calls `send_ctrl_v()`, sleeps only **80 ms** (`line 173`), and then restores the old clipboard. WebView2/Chromium apps frequently process `WM_PASTE` after >80 ms, causing the restored clipboard to race with paste.
   - **Fix**: Increased paste settle delay to **250 ms** (`crates/ruby-platform/src/text_injection.rs:174`), and implemented **B3** (`finish_and_route(..., false)` when `GetForegroundWindow() == console_hwnd`) so dictation inside Ruby's own console routes straight to chat without touching the clipboard.

---

## Verified / Not-Verified Table

| Item | Status | Evidence |
| --- | --- | --- |
| `cargo fmt --all -- --check` | VERIFIED | `docs/evidence/m0-m1-fix/fmt_raw.txt` (`fmt_exit=0`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | VERIFIED | `docs/evidence/m0-m1-fix/clippy_raw.txt` (0 warnings/errors) |
| `cargo test --workspace` | VERIFIED | `docs/evidence/m0-m1-fix/cargo_test_raw.txt` (all unit & integration tests pass; 3 `#[ignore]` live agy tests skipped) |
| `vitest` (`console.test.tsx` + `settings.test.tsx`) | VERIFIED | `docs/evidence/m0-m1-fix/vitest_raw.txt` (17/17 passed) |
| `tsc && vite build` (local bundled fonts, no CDN) | VERIFIED | `crates/ruby-desktop/dist/assets/*.woff2` built cleanly |
| `tauri.conf.json` orb flags & CSP check | VERIFIED | `crates/ruby-desktop/src/lib.rs::test_tauri_conf_orb_flags` |
| Snap-to-corner pure function (4 corners, multi-monitor, negative coords, 4 taskbar edges) | VERIFIED | `crates/ruby-desktop/src/lib.rs::snap_tests::*` (7 tests) |
| `OrbStateMachine` (thinking, fast, error, cancel, overlapping, late-after-idle) | VERIFIED | `crates/ruby-core/src/lib.rs::tests::test_orb_sm_*` (6 tests) |
| Dictation prompt & `sanity_check_transcription` (B1) | VERIFIED | `crates/ruby-gemini/src/dictation_client.rs::tests::test_b1_*` |
| Telegram D1–D5 (unplanned `"total unknown"`, failure 1s after completion bypasses 5s limiter, plain-text queries, `/do` disabled) | VERIFIED | `crates/ruby-remote/tests/mock_telegram_tests.rs::test_d1_*`..`test_d4_*` |
| `gitleaks git --verbose` at HEAD | VERIFIED | `docs/evidence/m0-m1-fix/gitleaks_raw.txt` (`214 commits scanned`, `~18935552 bytes (18.94 MB)`, `no leaks found`) |
| Orb visual transparency (no white box) on Windows DWM | **UNVERIFIED-ON-DEVICE** | Requires live Windows session (`docs/M0_M1_FIX_CHECKLIST.md` #1) |
| Debug screenshot toggle (`WDA_EXCLUDEFROMCAPTURE` live clear) | **UNVERIFIED-ON-DEVICE** | Requires live screenshot capture (`docs/M0_M1_FIX_CHECKLIST.md` #2) |
| Orb size S/M/L at 100/125/150% DPI & circle click-through | **UNVERIFIED-ON-DEVICE** | Requires physical display (`docs/M0_M1_FIX_CHECKLIST.md` #3) |
| Orb drag, 200 ms ease-out snap, Notepad focus retention, Alt+Tab exclusion | **UNVERIFIED-ON-DEVICE** | Requires live mouse & window manager (`docs/M0_M1_FIX_CHECKLIST.md` #4–5) |
| Orb thinking animation across 10 live requests & Orb Preview faces | **UNVERIFIED-ON-DEVICE** | Requires live window (`docs/M0_M1_FIX_CHECKLIST.md` #6–7) |
| Audible TTS playback ("Test voice" heard on speakers) | **UNVERIFIED-ON-DEVICE** | Requires physical speaker (`docs/M0_M1_FIX_CHECKLIST.md` #8) |
| Live mic dictation in Notepad & Ruby console | **UNVERIFIED-ON-DEVICE** | Requires physical mic & live API (`docs/M0_M1_FIX_CHECKLIST.md` #9–10) |
| Real-phone Telegram messaging | **UNVERIFIED-ON-DEVICE** | Tested only against `MockTelegramServer` |

---

## WHAT WAS NOT DONE
1. **On-device Windows GUI, mouse, microphone, and speaker verification**: No live `cargo run -p ruby-desktop` session was executed by the agent; all visual, focus, drag, audio, and mic items remain `UNVERIFIED-ON-DEVICE` until Haseeb completes `docs/M0_M1_FIX_CHECKLIST.md`.
2. **`OrbStateMachine` in `send_chat_message`**: `OrbStateMachine` was implemented and unit-tested with all 6 scenarios in `ruby-core`, and `OperationalState::Transcribing` was wired into `dictation_engine` -> `lib.rs`, while `send_chat_message` in `commands.rs` still mutates `state.orb_state` directly rather than delegating its `tokio::spawn` `on_end` callback through `OrbStateMachine`.
3. **Remote `/do`**: Rather than wiring a remote Computer Use loop over Telegram, `/do` was removed from `/help` and returns `"not available remotely yet"` per option 2 of D4.
4. **No `git push` and no installer build (`cargo tauri build`)** were run, per instructions.
