# M6 Manual On-Device Verification Guide: Parity Gap Closure

**Target Branch:** `m6-wip`  
**Standard:** Every item in this checklist must be physically exercised on a real Windows workstation. Until physically observed on real hardware, all automated tests are classified as `unit-test`, `mock-level`, or `UNVERIFIED-ON-DEVICE`.

---

## Prerequisites
1. Windows 11 workstation running Ruby Agent from branch `m6-wip`.
2. Developer console open (`cargo run -p ruby-desktop`).
3. FFmpeg binary installed on PATH or placed in Ruby bin directory.

---

## Test Checklist

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|---|---|---|---|---|
| **M6-01** | **Screen Recording: Video-Only Default** | Start screen recording via Console. Speak into the microphone and play system audio. Stop recording. Inspect resulting `.mp4` file via `ffprobe` or Media Player. | Video stream is present (`libx264`). Zero audio streams exist in the container (`-an` flag enforced). | `UNVERIFIED-ON-DEVICE` |
| **M6-02** | **Screen Recording: Audio Opt-In** | In Settings, explicitly toggle "Enable Audio Capture for Screen Recording". Record a 5-second clip while speaking. | Audio track is now recorded alongside the video stream. | `UNVERIFIED-ON-DEVICE` |
| **M6-03** | **Screen Recording: Security Denylist Purge** | Start recording. Open a browser window or text document titled `SensitiveBank - Personal Account`. Observe recording status. | Recording stops immediately (`PausedByDenylist`). The active `.mp4` segment is deleted from disk to prevent sensitive frame retention. | `UNVERIFIED-ON-DEVICE` |
| **M6-04** | **Screen Recording: Retention Cleanup** | Verify files in `%LOCALAPPDATA%\Ruby\recordings\` older than retention window (default: 7 days) are automatically deleted upon scheduled cleanup check. | Expired recording files are deleted; recent files remain untouched. | `UNVERIFIED-ON-DEVICE` |
| **M6-05** | **Screen Recording: Delete All Confirmation** | Click "Delete all recordings" in Console. Attempt to execute without confirmation code, then with valid 6-digit code. | Unconfirmed attempt is blocked. Valid code purges all `.mp4` files from recordings folder. | `UNVERIFIED-ON-DEVICE` |
| **M6-06** | **Wake Word: Hotkey-First Precedence** | Press `Ctrl+Win` while wake word is configured. Observe dictation start. | Hotkey triggers dictation immediately. Wake word detection does not interfere with or override keyboard hooks. | `UNVERIFIED-ON-DEVICE` |
| **M6-07** | **Wake Word: Disabled by Default** | Inspect Task Manager / Windows microphone privacy settings on fresh start. | Ruby does NOT hold open a continuous background microphone recording stream when wake word is disabled. | `UNVERIFIED-ON-DEVICE` |
| **M6-08** | **Wake Word: Model Checksum Rejection** | Place a modified/corrupted `.onnx` file in the model path with expected checksum. Attempt to enable wake word. | Engine fails checksum validation, logs a clear security error, and refuses to transition to `Listening`. | `UNVERIFIED-ON-DEVICE` |
| **M6-09** | **Offline STT: Primary Gemini Routing** | Perform standard dictation with internet connection. Inspect logs. | Audio is processed via Gemini 3.8 Flash (`GeminiSttEngine`), using `x-goog-api-key` header with zero URL parameter leaks. | `UNVERIFIED-ON-DEVICE` |
| **M6-10** | **Offline STT: Fallback Opt-In Gating** | Disconnect internet. With "Offline STT Fallback" disabled in settings, perform dictation. | Dictation fails with clear network error. Offline engine is NOT activated without explicit opt-in. | `UNVERIFIED-ON-DEVICE` |
| **M6-11** | **Settings UI: Dangerous Flag Confirmation** | In Settings dialog, click to enable "Wake Word Detection" or "Offline STT Fallback". | An explicit confirmation modal appears warning the user before the flag is enabled. Saving without confirmation fails. | `UNVERIFIED-ON-DEVICE` |
| **M6-12** | **Settings UI: Allowed Roots Whole-Drive Warning** | In Settings dialog, enter `C:\` or `D:\` into Allowed Roots. | A warm amber security advisory banner appears warning that whole-drive roots expose entire filesystems. | `UNVERIFIED-ON-DEVICE` |
