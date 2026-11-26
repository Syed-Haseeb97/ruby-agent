# Milestone M2 Manual Verification Guide

**Tester**: Syed Haseeb Bukhari  
**Target Platform**: Windows 11 Desktop  
**Binary Location**: `D:\projects\ruby-agent`  
**Status**: `UNVERIFIED` (Manual physical on-device verification required; simulated and unit test assertions passed)

---

## 1. Upstream Python Commits Ported

Per-emotion orb mathematical models and visual parameters were ported directly from the legacy Python prototype repository (`D:\projects\ai_agent`):
- `c53e62d`: "Finalize and integrate Ruby's liquid orb" (`ui/liquid_blob.py`)
- `0941214`: "feat: publish Ruby's operational and emotional orb state"
- `50527bd`: "refactor: extract Ruby orb component"
- `7bc2c3a`: "Improve Ruby orb face visibility on large displays"
- `07bf4bd`: "Scale Ruby orb up modestly for display visibility"

> [!WARNING]
> **Visual Parity Status**: `UNVERIFIED`.
> While the exact floating-point wave equations, mood colors (`MOOD_COLORS`), deformation factors, blink curves, and 30 FPS timing were ported 1:1 into `LiquidOrbCanvas.tsx`, final visual rendering parity and aesthetic alignment require physical human eye inspection on the host Windows display.

---

## 2. Test Setup

1. Ensure the Gemini API key is configured:
   ```powershell
   $env:GEMINI_API_KEY = "<YOUR_GEMINI_KEY>"
   ```
2. Launch the desktop assistant:
   ```powershell
   cd D:\projects\ruby-agent
   cargo run -p ruby-desktop
   ```
3. Observe the two windows:
   - Floating Liquid Orb (transparent, frameless, non-activating, top-right).
   - Control Console (adaptive Windows light/dark theme via `theme.css` CSS variables).

---

## 3. Test Cases to Perform on Host Machine

### Test Case 1: Audible Speech Output
- **Action**: In the Console input box, type: `"Hello Ruby, introduce yourself in two sentences."` and press Enter.
- **Expected Result**:
  1. The Orb turns into a rotating violet faceless sphere (`Thinking`).
  2. The assistant reply appears in the stream with an emotion badge (`NEUTRAL` or `HAPPY`).
  3. Audio is audible from your Windows speakers/headphones via `Edge-TTS` (Aria Neural voice).
  4. The Orb displays the speaking mouth animation during speech.
  5. The Orb returns to `Idle` / `Neutral` when speech concludes.
- **Verification Status**: `UNVERIFIED` (Requires physical human ear confirmation).

### Test Case 2: Visible Emotion Expressions
- **Action A (Empathetic)**: Type `"I had a really rough and exhausting day today."`
  - **Expected Result**: The emotion badge displays `EMPATHETIC`. The Orb displays calm, gentle downturned eyes without the harsh dark core, demonstrating distress mapping.
- **Action B (Excited)**: Type `"I just won first prize at the national hackathon!"`
  - **Expected Result**: The emotion badge displays `EXCITED`. The Orb displays joyful curved eyes and active animated open mouth.
- **Action C (Curious)**: Type `"How do quantum computers factor large primes?"`
  - **Expected Result**: The emotion badge displays `CURIOUS`. The Orb exhibits tilted gaze and inquisitive expression.
- **Verification Status**: `UNVERIFIED` (Requires physical human eye confirmation).

### Test Case 3: Speech Cancellation via Esc
- **Action**: Ask a longer question: `"Explain the history of the Apollo space program."`
- **Action**: While Ruby is speaking, press the **`Escape` (Esc)** key (or click the "Stop Audio" button in the Console).
- **Expected Result**:
  - The voice cuts off instantly.
  - The physical `rodio` audio sink stops playback immediately (< 50ms latency).
  - The Orb stops speaking and immediately resets to `Idle` / `Neutral`.
  - Console shows `"Speech cancelled"` notice.
- **Verification Status**: `UNVERIFIED-ON-DEVICE` (Audible sound and ear latency require human physical verification).

### Test Case 4: Real Rodio Hardware Playback & Fallback
- **Action**: In the Console input box, type: `"Count from 1 to 10 slowly."` and press Enter.
- **Expected Result**:
  - Sound streams physically through default Windows playback device via real `rodio` output stream.
  - If network is disconnected or Edge-TTS blocked, synthesis falls back to native Windows Speech (SAPI / WinRT), playing through rodio.
- **Verification Status**: `UNVERIFIED-ON-DEVICE` (Requires physical human ear confirmation).

### Test Case 5: Theme & Reduced Motion Verification
- **Action**: Inspect status capsules, badges, and counters in the Console across Windows Light/Dark mode and Reduced Motion settings.
- **Expected Result**:
  - Theme adapts cleanly to Windows Light and Dark mode via `theme.css`.
  - Animations respect `prefers-reduced-motion: reduce` when enabled.
- **Verification Status**: `UNVERIFIED-ON-DEVICE` (Requires physical visual inspection).

---

## 4. Milestone M2 Verification Sign-Off Checklist

Haseeb must execute each step in order and mark PASS / FAIL:

| Step # | Check Description | Expected Result | Result (PASS/FAIL) | Notes |
| :---: | :--- | :--- | :---: | :--- |
| **1** | **Console Launch & Theme** | Console opens with adaptive Windows light/dark theme (`theme.css`) and local Segoe UI Variable / Cascadia Code typography. | `[ ] PASS / [ ] FAIL` | |
| **2** | **Floating Orb Initialization** | Orb renders top-right, frameless, transparent background, black core present in Idle. | `[ ] PASS / [ ] FAIL` | |
| **3** | **Speak / Listen Turn** | Type question in Console. Orb transitions to Thinking (spinning yaw), reply streams in, audio speaks via Edge-TTS, mouth animates. | `[ ] PASS / [ ] FAIL` | |
| **4** | **Speech Interruption (Esc)** | While Ruby is speaking, press `Esc`. Audio halts immediately, Orb resets to Idle/Neutral, Console notices "Speech cancelled." | `[ ] PASS / [ ] FAIL` | |
| **5** | **7 Emotions Visual Verification** | Use Orb Preview Matrix to cycle through all 7 emotions (Neutral, Happy, Excited, Sad, Empathetic, Curious, Surprised). Confirm visual fidelity. | `[ ] PASS / [ ] FAIL` | |
| **6** | **Distress Mapping (Empathy)** | Enter "I am having a really hard day". Response maps to `Empathetic` (gentle expression, no dark core) instead of mechanical `Sad`. | `[ ] PASS / [ ] FAIL` | |
| **7** | **SQLite FTS5 Conversation Memory** | Store a memory ("remember I prefer dark roast coffee"). Ask "what coffee do I drink?". Reply cites remembered fact. | `[ ] PASS / [ ] FAIL` | |
| **8** | **TTS Engine Switching** | Select `Windows-Speech` or `Gemini-TTS`. Verify audio plays from the selected engine without crashing. | `[ ] PASS / [ ] FAIL` | |

**Gate Notice**: In accordance with `plan.md`, Milestone M2 work remains on branch `m2-wip`. Merging into `main` is strictly forbidden until Haseeb explicitly issues `MERGE M2`.
