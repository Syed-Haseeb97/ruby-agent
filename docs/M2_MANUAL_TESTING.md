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
   - Editorial Control Console (`#F5F3EE` warm paper background, `#C8C2B5` stone borders).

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
  - The Orb stops speaking and immediately resets to `Idle` / `Neutral`.
  - Console shows `"Speech cancelled"` notice.
- **Verification Status**: `UNVERIFIED` (Requires physical keyboard Escape key press).

### Test Case 4: Edge-TTS Network Block Fallback
- **Action**: Disconnect internet or block Edge-TTS domain, or select `Windows-Speech` in the Console Voice Synthesis dropdown.
- **Expected Result**:
  - Synthesis automatically falls back to native Windows Speech (SAPI / WinRT).
  - Speech remains audible through the local Windows TTS synthesizer with zero UI freeze.
- **Verification Status**: `UNVERIFIED` (Requires physical speaker output under network cut).

### Test Case 5: Zero Blinking UI Verification
- **Action**: Inspect all status capsules, badges, and counters in the Console.
- **Expected Result**:
  - All status capsules are completely static.
  - Zero pulsing dots (`animate-pulse`), zero flashing indicators, perfectly calm editorial aesthetic.
- **Verification Status**: `UNVERIFIED` (Requires physical visual inspection).
