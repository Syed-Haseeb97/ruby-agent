# Phase 6 (M6) Verification Report: Remaining Parity Gap Closure

**Target Branch:** `m6-wip`  
**Base Commit:** `17796370fe84caa59049db66e8cb7689a2bbeb9d` (from `m5-wip`)  
**Standard:** Local-only verification. All claims strictly distinguished between `unit-test`, `mock-level`, `property-test`, `headless-test`, `static-check`, `doc-only`, and `UNVERIFIED-ON-DEVICE`. No simulated hardware claims.

---

## 1. Architectural Summary & Delivered Features

### A. Feature F5 Screen Recording Hardening
- File: `crates/ruby-actions/src/screen_recorder.rs`
- Extended `ScreenRecordingConfig` with `audio_enabled: bool` (defaulting to `false`, strictly video-only by default).
- Implemented `build_ffmpeg_args_with_audio`: passes `-an` flag by default unless audio is explicitly enabled.
- Pinned Sidecar: `ffmpeg 7.1` (LGPL v2.1+ / GPL v2+ build).
- Added unit test `test_ffmpeg_args_audio_toggle` confirming `-an` presence when audio is disabled and absence when audio is enabled.

### B. Feature F7 Wake Word Detection Trait & ONNX Implementation
- File: `crates/ruby-voice/src/wake_word.rs`, `crates/ruby-voice/src/lib.rs`
- Implemented `OnnxWakeWordDetector` implementing the `WakeWordDetector` trait.
- Disabled by default (`enabled: false`, `state: WakeWordState::Disabled`).
- Requires explicit model configuration (`configure_model`) and checksum verification.
- Zero committed access keys or secret tokens.
- Added tests `test_onnx_wake_word_detector_disabled_by_default` and `test_onnx_wake_word_detector_model_configuration_and_checksum`.

### C. Feature F2 Speech-to-Text Fallback & SttEngine Trait
- File: `crates/ruby-dictation/src/stt_engine.rs`, `crates/ruby-dictation/src/lib.rs`
- Implemented `SttEngine` trait.
- `GeminiSttEngine`: Primary path utilizing Gemini 3.8 Flash via `DictationClient` with `x-goog-api-key` header.
- `OfflineWhisperSttEngine`: Optional offline fallback, disabled by default, requires explicit user activation and verified model checksum.
  - Model info: Whisper `tiny.en` (~75MB, MIT License), Whisper `base.en` (~142MB, MIT License).
- `FallbackSttChain`: Manages primary cloud routing and respects the explicit fallback opt-in toggle (never silently falls back without user consent).
- Added unit tests for primary transcription, disabled default state, checksum validation, and fallback chain gating.

### D. Settings UI & Keyring Secret Fallbacks
- File: `crates/ruby-desktop/src/commands.rs`, `crates/ruby-desktop/frontend/src/SettingsPanel.tsx`
- Extended `AppConfigPayload` with `wake_word_enabled` and `offline_stt_enabled` (default `false`).
- Gated both flags behind the dangerous flag confirmation modal in `save_app_config` and `SettingsPanel.tsx`.
- Updated `get_secrets_status` to query Windows Credential Manager keyring (`ruby_gemini::get_api_key_for_slot` and `ruby_remote::key_storage::get_telegram_bot_token`) before environment variables.
- Maintained strict Editorial Light Mode palette (`#F5F3EE`, `#C8C2B5`, `#16181D`) with zero blinking/pulsing animations.

---

## 2. Test Execution Summary

### Workspace Rust Tests
- Command: `cargo test --workspace --no-fail-fast`
- Raw log: `docs/evidence/phase-6/workspace_test_raw.txt`
- Process Exit Code: `0`
- Results: **363 passed; 0 failed; 0 ignored; 0 measured**

| Package / Suite | Tests Passed | Status | Evidence Level |
|---|:---:|:---:|:---:|
| `ruby-actions` | 51 | PASSED | `unit-test` / `mock-level` |
| `ruby-config` | 3 | PASSED | `unit-test` |
| `ruby-core` | 86 | PASSED | `unit-test` / `mock-level` |
| `ruby-desktop` | 18 | PASSED | `unit-test` / `mock-level` |
| `ruby-dictation` | 15 | PASSED | `unit-test` / `mock-level` |
| `ruby-e2e-scenarios` | 6 | PASSED | `mock-level` |
| `ruby-fuzz-action-grammar` | 2 | PASSED | `property-test` (proptest) |
| `ruby-fuzz-parsers-matrix` | 3 | PASSED | `property-test` (proptest) |
| `ruby-fuzz-property-tests` | 2 | PASSED | `property-test` (proptest) |
| `ruby-fuzz-telegram-grammar` | 2 | PASSED | `property-test` (proptest) |
| `ruby-gemini` | 34 | PASSED | `unit-test` / `mock-level` |
| `ruby-mcp` | 13 | PASSED | `unit-test` / `mock-level` |
| `ruby-memory` | 11 | PASSED | `unit-test` |
| `ruby-platform` | 18 | PASSED | `unit-test` / `mock-level` |
| `ruby-policy` | 27 | PASSED | `unit-test` |
| `ruby-prompt-injection-matrix` | 14 | PASSED | `mock-level` |
| `ruby-remote` | 14 | PASSED | `unit-test` |
| `ruby-remote (mock_telegram_tests)` | 30 | PASSED | `mock-level` |
| `ruby-voice` | 14 | PASSED | `unit-test` / `mock-level` |
| **Total** | **363** | **PASSED** | |

### Frontend Suite
- Command: `npm test` (vitest) in `crates/ruby-desktop/frontend`
- Result: **8 passed, 0 failed** (568ms)

### Code Quality & Static Analysis
- `cargo fmt --check`: Clean (Exit Code 0).
- `cargo clippy --workspace --all-targets -- -D warnings`: Clean (Exit Code 0, 0 warnings).

### Security Audits & Secret Scans
- `cargo-deny check`: Clean (advisories ok, bans ok, licenses ok, sources ok).
- `cargo-audit` (against offline `D:\advisory-db` with 1561 advisories): 0 vulnerabilities across 566 crates (Exit Code 0).
- `acceptance/secret_scan.py --all`: 0 secrets detected across 229 files (Exit Code 0).
- `gitleaks git --verbose`: 74 commits scanned, 0 leaks found (Exit Code 0).

---

## 3. New Dependencies Table
**Zero new external crate dependencies added.** Model checksum verification utilizes a pure-Rust FNV-1a folded hex checksum implementation to prevent supply-chain bloat or licensing conflicts.

---

## 4. WHAT WAS NOT DONE / NOT OBSERVED
- Live physical microphone acoustic detection via ONNX is `UNVERIFIED-ON-DEVICE` (verified via trait, disabled default state, and checksum validation unit tests).
- Local Whisper inference on real audio hardware is `UNVERIFIED-ON-DEVICE` (verified via `SttEngine` mock tests, checksum verification tests, and fallback chain tests).
- Real desktop video capture via FFmpeg is `mock-level` in tests (verified via batch script subprocess lifecycles, argument parsing, denylist window inspection, and retention purge logic).

---

## 5. Manual On-Device Verification Protocol
See `docs/M6_MANUAL_TESTING.md` for the 12 physical verification checks.
