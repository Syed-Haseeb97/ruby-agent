# Milestone M1: On-Device Manual Verification Guide & Checklist

**Tester**: Syed Haseeb Bukhari  
**Target Platform**: Windows 11 Desktop (Physical Hardware)  
**Binary Location**: `D:\projects\ruby-agent`  
**Status**: `UNVERIFIED-ON-DEVICE` (Checklist for human execution on workstation)  

---

## 0. Mandatory Pre-Flight Verification: AI Studio Paid Key Billing

> [!IMPORTANT]
> **Confirm Google AI Studio Billing Tier**:
> Haseeb must log in to [Google AI Studio](https://aistudio.google.com/) and verify that the API key assigned to the `dictation` slot is tied to a Google Cloud project with **active pay-as-you-go billing enabled**.
> A consumer Google One / Gemini "Pro" subscription does **not** grant paid-tier API access. Free-tier API keys are subject to aggressive RPM/RPD rate limits and may be logged/used by Google to train models. Dictation audio requires the **paid API tier** to ensure low-latency transcription and strict data privacy.
> 
> Set the paid key in environment or Windows Credential Manager:
> ```powershell
> # Dictation slot (Paid Tier)
> $env:GEMINI_API_KEY_DICTATION = "<YOUR_PAID_GOOGLE_AI_STUDIO_KEY>"
> 
> # General slot (Free Tier - for Mission Mode, tasks, dev)
> $env:GEMINI_API_KEY_GENERAL = "<YOUR_FREE_TIER_KEY>"
> ```

---

## 1. Ordered Hardware Test Checklist

Execute these 8 checks in order on your Windows workstation. Mark each check as PASS or FAIL.

### Check 1: `--diagnostic` Hook Logging
- **Command**:
  ```powershell
  cd D:\projects\ruby-agent
  cargo run -p ruby-desktop -- --diagnostic
  ```
- **Action**: Tap `Win`, press `Ctrl`, press `Ctrl+Win`, press normal letter keys.
- **Expected Result**: Terminal outputs real-time low-level hook event logs (`LowLevelHook: key_down / key_up`, chord state machine transitions). No key input is dropped or frozen.
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________

### Check 2: Notepad Dictation & Perceived Latency
- **Action**: Open Windows Notepad (`notepad.exe`). Hold `Ctrl + Win`. Wait for the 250 ms qualification cue. Speak: `"This is a test of real-time dictation latency."` Release `Ctrl + Win`.
- **Expected Result**:
  1. Liquid Orb transitions from `Idle` -> `Listening` -> `Thinking` -> `Idle`.
  2. Spoken text appears in Notepad at cursor within $\le 1.5\text{ s}$ total round-trip time.
  3. No filler words or repetitive hallucinations.
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________

### Check 3: Plain Win Tap vs Ctrl+Win Start-Menu Behavior
- **Action A (Plain Win tap)**: Tap the Windows key (`Win`) once quickly by itself and release.
  - **Expected Result**: Windows 11 Start Menu opens normally. Dummy `VK_NONAME` ($0\text{xFC}$) is **never** injected on isolated Win key taps.
- **Action B (Ctrl + Win Chord)**: Press `Ctrl + Win`, hold briefly, and release without speaking.
  - **Expected Result**: Windows Start Menu does **not** open. Start Menu suppression dummy key is injected strictly when `ctrl_down && win_down`.
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________

### Check 4: First-Word Clipping (Pre-Roll Buffer)
- **Action**: Open Notepad. Press `Ctrl + Win` and **immediately** speak the first word (within 50–100 ms of key-down, before the 250 ms threshold completes): `"Quantum computing leverages superposition."` Release.
- **Expected Result**: The initial word `"Quantum"` is captured in full and inserted into Notepad. The pre-roll ring buffer (recording from the moment of key-down) prevents first-word clipping.
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________

### Check 5: Speech Cancellation via Esc
- **Action A (During Recording)**: Press and hold `Ctrl + Win`. While speaking, press `Esc` on the physical keyboard.
  - **Expected Result**: Recording cancels instantly. Audio buffer is discarded. Orb resets to `Idle`. Nothing is inserted into the active window.
- **Action B (During Hands-Free)**: Double-tap `Ctrl + Win` to enter hands-free dictation. Speak, then press `Esc`.
  - **Expected Result**: Hands-free mode cancels immediately. No insertion.
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________

### Check 6: Browser & Password Field Guardrail
- **Action A (Browser Password Field)**: Open Chrome / Edge / Firefox. Navigate to any login page (e.g. `accounts.google.com` or `github.com/login`). Focus the password input box. Press `Ctrl + Win` and speak.
  - **Expected Result**: Dictation is **refused**. UI Automation `CurrentIsPassword` detects the masked field. An alert or toast indicates password field protection. No audio is transmitted to Google.
- **Action B (Win32 Password Field)**: Open an application with a native Win32 password box. Focus the password field. Press `Ctrl + Win`.
  - **Expected Result**: Win32 `ES_PASSWORD` / `EM_GETPASSWORDCHAR` guard triggers and refuses insertion.
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________

### Check 7: Elevated Window UIPI Behavior
- **Action**: Open an elevated Administrator command prompt or PowerShell (`Run as Administrator`). Focus the elevated window. Run Ruby as a regular (non-elevated) process. Press `Ctrl + Win`.
- **Expected Result**:
  - If UIPI hook blocks keystrokes: Ruby does not trigger.
  - If hook receives chord: `is_target_window_elevated` detects high integrity, refuses `SendInput` insertion, and surfaces notice: *"Target window is elevated (Administrator). Run Ruby as Administrator to dictate into elevated prompts."*
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________

### Check 8: Long-Paragraph Paste & Multi-Format Clipboard Restore
- **Action**:
  1. Copy an image file or formatted rich text into clipboard (`Ctrl+C`).
  2. Open Notepad. Press and hold `Ctrl + Win`. Speak a multi-sentence paragraph (> 64 characters). Release.
  3. Observe text pasted via simulated `Ctrl+V`.
  4. Press `Ctrl+V` again in Notepad or an image editor:
     - **Expected Result**: Your **original** copied item (image or rich text) is pasted intact.
  5. Press `Win+V` (Windows Clipboard History):
     - **Expected Result**: The dictated paragraph does **not** appear in Clipboard History (`ExcludeClipboardContentFromMonitorProcessing` / `CanIncludeInClipboardHistory = 0`).
- [ ] **PASS** / [ ] **FAIL** — Notes: __________________________
