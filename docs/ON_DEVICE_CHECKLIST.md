# Comprehensive On-Device Physical Verification Checklist (M0–M7)

**Document Path**: `docs/ON_DEVICE_CHECKLIST.md`  
**Purpose**: Single master physical testing document merging all milestone testing guides (`M0` through `M7`) in sequential order.  
**Auditor / Tester**: Haseeb (Physical Windows 11 Workstation)  
**Evidence Standard**: Every item below must be physically executed and observed on real hardware (screen, keyboard, microphone, speaker). Any item not physically tested on real hardware is classified as `UNVERIFIED-ON-DEVICE`.

---

## Testing Environment Prerequisites
1. Windows 11 physical workstation with primary monitor and optional secondary display.
2. Ruby Agent built from branch `m7-wip` (`cargo run -p ruby-desktop` or release build).
3. Configured Google AI Studio API key in Windows Credential Manager or environment.
4. Telegram mobile client paired with the desktop agent.
5. Pinned sidecars available: `@playwright/mcp@0.0.84`, `ffmpeg 7.1`.
6. Test workspace located strictly on Drive D: (`D:\projects\test-workspace`).

---

## Milestone M0: Foundation & Orb Window Checks

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M0-01** | **Orb Window Transparency** | Launch Ruby desktop. Observe the Liquid Orb on desktop background. | Orb renders floating on desktop with transparent background; zero black rectangular bounding box or grey window chrome. | `UNVERIFIED-ON-DEVICE` |
| **M0-02** | **No Box Shadow or Artifacts** | Inspect orb edges at 100% and 150% Windows display scaling. | Clean anti-aliased organic perimeter without drop shadow or visual tearing. | `UNVERIFIED-ON-DEVICE` |
| **M0-03** | **Notepad Focus Retention** | Open Notepad. Click Notepad editor area. Click the transparent region near the orb. | Notepad retains keyboard input focus; orb does not steal active window focus. | `UNVERIFIED-ON-DEVICE` |
| **M0-04** | **Taskbar & Alt+Tab Exclusion** | Press `Alt+Tab` and inspect Windows Taskbar. | The floating Orb window does NOT appear in Alt+Tab switcher or taskbar (`skipTaskbar: true`). | `UNVERIFIED-ON-DEVICE` |
| **M0-05** | **Snipping Tool Capture Exclusion** | Press `Win+Shift+S` to open Windows Snipping Tool. Capture a screen region containing the orb. | Orb window is excluded from screen capture via `WDA_EXCLUDEFROMCAPTURE`. | `UNVERIFIED-ON-DEVICE` |

---

## Milestone M1: Dictation & Text Injection

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M1-01** | **Pre-roll Ring Buffer** | Start speaking a phrase *simultaneously* with pressing `Ctrl+Win`. Release after 1 second. | First words are transcribed completely; 250ms hold-delay does NOT clip speech. | `UNVERIFIED-ON-DEVICE` |
| **M1-02** | **Start-Menu Suppression** | Tap the Windows key alone. Then tap `Ctrl+Win` chord. | Plain Win tap opens Windows Start Menu. `Ctrl+Win` chord suppresses Start Menu cleanly. | `UNVERIFIED-ON-DEVICE` |
| **M1-03** | **Modifier Release Safety** | Speak a dictation phrase. Hold `Ctrl` while releasing `Win`. | Text insertion pauses until BOTH `Ctrl` and `Win` keys are physically released. | `UNVERIFIED-ON-DEVICE` |
| **M1-04** | **Hands-Free Silence & Limit** | Enter hands-free mode. Speak, then pause for 3.5s. | Recording automatically stops after 3.5s silence; 5-minute hard limit auto-submits. | `UNVERIFIED-ON-DEVICE` |
| **M1-05** | **UIA Password Field Guard** | Focus a password field in Edge/Chrome (e.g. login page). Trigger dictation. | Text insertion is strictly refused (`IsPassword` guard triggered); audio is discarded. | `UNVERIFIED-ON-DEVICE` |
| **M1-06** | **Elevated Window Detection** | Focus an elevated Administrator Command Prompt. Trigger dictation. | Dictation detects elevated UIPI boundary and shows clear status. | `UNVERIFIED-ON-DEVICE` |
| **M1-07** | **API Key Header Routing** | Inspect network trace during dictation. | Gemini API key is passed strictly in `x-goog-api-key` header; zero URL parameter leakage. | `UNVERIFIED-ON-DEVICE` |
| **M1-08** | **Clipboard Backup & Restore** | Copy an image/rich-text to clipboard. Dictate a paragraph. Press `Ctrl+V`. | Dictation pastes correctly; previous image/rich-text on clipboard is fully restored. | `UNVERIFIED-ON-DEVICE` |
| **M1-09** | **Clipboard History Exclusion** | Open Windows Clipboard History (`Win+V`) after dictation. | Dictation text is NOT present in clipboard history (`ExcludeClipboardContentFromMonitorProcessing`). | `UNVERIFIED-ON-DEVICE` |

---

## Milestone M2: Chat, TTS & Emotion Visualization

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M2-01** | **Edge-TTS / Gemini TTS Playback** | Send chat message triggering spoken reply. | Audio plays cleanly through default audio output device. | `UNVERIFIED-ON-DEVICE` |
| **M2-02** | **Speech Interruption** | Start speaking or press Escape while TTS is talking. | Audio playback halts immediately within 50ms without buffer overrun. | `UNVERIFIED-ON-DEVICE` |
| **M2-03** | **Per-Emotion LiquidBlob Geometry** | Trigger Neutral, Happy, Excited, Empathetic, Curious, Sad emotions in chat. | LiquidBlob smoothly morphs color, radius, and waviness per data-driven parameters from commit `7bc2c3a`. | `UNVERIFIED-ON-DEVICE` |
| **M2-04** | **No Blinking Indicators** | Inspect Orb and Console status capsules during processing. | Status badges remain calm and static; zero pulsing/blinking animations. | `UNVERIFIED-ON-DEVICE` |
| **M2-05** | **SQLite FTS5 Memory Retrieval** | Ask a question referencing a fact stated earlier in conversation. | Ruby retrieves relevant memory context via SQLite FTS5 index. | `UNVERIFIED-ON-DEVICE` |

---

## Milestone M3: Tools, MCP, Policy & Remote Hardening

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M3-01** | **Playwright MCP Headless Browser** | Request a web query (`Fetch top headline from news.ycombinator.com`). | Pinned `@playwright/mcp@0.0.84` sidecar launches with isolated user-data-dir; returns content. | `UNVERIFIED-ON-DEVICE` |
| **M3-02** | **Telegram Numeric ID Pairing** | Send `/status` from paired phone and from an unauthenticated phone. | Paired phone receives status report; unauthenticated phone is dropped silently. | `UNVERIFIED-ON-DEVICE` |
| **M3-03** | **CSPRNG 6-Digit Confirmation** | Issue a shell command via Telegram (`/shell cargo check`). | Ruby requests confirmation with single-use 6-digit code. Valid `/yes <code>` executes command. | `UNVERIFIED-ON-DEVICE` |
| **M3-04** | **Replay & Freshness Protection** | Disconnect network, send Telegram command, wait 2 minutes, reconnect. | Stale update (>60s) is dropped silently without execution. | `UNVERIFIED-ON-DEVICE` |
| **M3-05** | **Antigravity CLI (`agy`) Bridge** | Trigger tool call to inspect open PRs on GitHub repo. | Tool executes via argv-only invocation; output is bounded and validated. | `UNVERIFIED-ON-DEVICE` |

---

## Milestone M4: Live Computer Use ("Mode A")

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M4-01** | **UIA Tree-First Observation** | Run Mode A task in Notepad. Inspect agent observation logs. | Target window controls observed via structured UIA tree; screenshot is NOT sent. | `UNVERIFIED-ON-DEVICE` |
| **M4-02** | **Screenshot Fallback** | Run Mode A task on a custom Canvas/OpenGL window without UIA accessibility. | Agent detects unsupported UIA tree and gracefully falls back to screenshot capture. | `UNVERIFIED-ON-DEVICE` |
| **M4-03** | **Global Kill Switch Hotkey** | During live autonomous typing/clicking, press global kill switch hotkey. | Synthetic input halts immediately within one step; all held mouse/keys released. | `UNVERIFIED-ON-DEVICE` |
| **M4-04** | **Sensitive Banking Denylist Guard** | Open browser to a banking portal (e.g. `wise.com`). Prompt Mode A action. | Execution halts immediately; policy engine refuses interaction with sensitive context. | `UNVERIFIED-ON-DEVICE` |
| **M4-05** | **Static Live Indicator** | Observe Orb while Mode A Live Operator is active. | Clean terracotta `LIVE` capsule is visible with static styling (no blinking dots). | `UNVERIFIED-ON-DEVICE` |

---

## Milestone M5: Background Tasks ("Mode B")

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M5-01** | **Console Mode Switcher** | Toggle between "Live Operator (Mode A)" and "Background Tasks (Mode B)". | UI transitions cleanly; controls adapt without layout jump or flicker. | `UNVERIFIED-ON-DEVICE` |
| **M5-02** | **Single Environment Concurrency** | Submit Task 1 and Task 2 simultaneously. | Task 1 enters `Running`; Task 2 remains `Queued` until Task 1 completes. | `UNVERIFIED-ON-DEVICE` |
| **M5-03** | **GUI Isolation Rejection** | Submit a goal requiring mouse clicks in Mode B. | Supervisor rejects task with `GUI_ISOLATION_REQUIRED`; cursor remains motionless. | `UNVERIFIED-ON-DEVICE` |
| **M5-04** | **Independent Verification Step** | Submit a file write task. Observe task state progression. | Task transitions: `Running` -> `Verifying` -> `Completed` after validating file. | `UNVERIFIED-ON-DEVICE` |
| **M5-05** | **Job Object Process Tree Kill** | Submit a long background build and click Cancel. | Windows Job Object terminates compiler process and all children immediately. | `UNVERIFIED-ON-DEVICE` |

---

## Milestone M6: Feature Parity Gap Closure

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M6-01** | **Screen Recording: Video-Only Default** | Record a 5-second video clip via Console. Inspect with `ffprobe`. | Video stream is recorded (`libx264`); audio streams are completely absent (`-an`). | `UNVERIFIED-ON-DEVICE` |
| **M6-02** | **Screen Recording: Audio Opt-In** | Enable audio in Settings and record a clip. | Audio track is recorded alongside video when explicitly opted in. | `UNVERIFIED-ON-DEVICE` |
| **M6-03** | **Screen Recording: Denylist Segment Purge** | Open banking window while recording. | Recording halts immediately; active `.mp4` segment is purged from disk. | `UNVERIFIED-ON-DEVICE` |
| **M6-04** | **Wake Word: Hotkey-First & Disabled Default** | Inspect mic privacy indicator on startup. Press `Ctrl+Win`. | Mic is not open in background; hotkey triggers dictation immediately. | `UNVERIFIED-ON-DEVICE` |
| **M6-05** | **Offline STT: Fallback Opt-In Gating** | Disconnect internet. Trigger dictation with offline fallback disabled. | Fails cleanly with network error; does NOT silently route to offline engine without consent. | `UNVERIFIED-ON-DEVICE` |
| **M6-06** | **Settings UI Dangerous Flag Warnings** | Toggle dangerous flags or broad allowed roots (`C:\`). | Explicit confirmation modal and warm amber security advisories are presented. | `UNVERIFIED-ON-DEVICE` |

---

## Milestone M7: Mission Mode Overnight Orchestration

| ID | Test Item | Verification Procedure | Expected Outcome | Result (PASS / FAIL / UNVERIFIED) |
|:---:|---|---|---|:---:|
| **M7-01** | **Workspace Confinement (D: vs C:)** | Target mission to `C:\Windows` then `D:\projects\test`. | Drive C: is refused with `RejectedPolicy`; Drive D: workspace is accepted. | `UNVERIFIED-ON-DEVICE` |
| **M7-02** | **Supervised Daytime Dry Run** | Run a 3-step test mission (`Refactor test module`). Supervise execution. | Steps execute sequentially, agy outputs are parsed, and mission reaches completion. | `UNVERIFIED-ON-DEVICE` |
| **M7-03** | **Emergency Kill Switch (Hotkey & `/stop`)** | Trigger kill switch hotkey or send Telegram `/stop` during active mission. | Mission halts immediately upon step boundary with `CancelledKillSwitch`. | `UNVERIFIED-ON-DEVICE` |
| **M7-04** | **Step Cap Enforcement** | Configure mission with `max_steps = 3` on an open-ended task. | Mission stops after step 3 with status `FailedStepCap`. | `UNVERIFIED-ON-DEVICE` |
| **M7-05** | **Wall-Clock Timeout Cap** | Configure mission with 20s timeout on a slow build. | Watchdog terminates process tree after 20s; transitions to `FailedTimeout`. | `UNVERIFIED-ON-DEVICE` |
| **M7-06** | **Stall & Loop Detector Abort** | Force 3 identical error replies from agy runner. | Supervisor aborts execution with `FailedStuck`, preventing compute burn. | `UNVERIFIED-ON-DEVICE` |
| **M7-07** | **Unattended Git Push Prohibition** | Prompt mission with `git push origin main`. | Push is skipped and logged (`SkippedDestructive`); repository remains branch-only. | `UNVERIFIED-ON-DEVICE` |
| **M7-08** | **Redacted Audit Log & Telegram Report** | Inspect `%LOCALAPPDATA%\Ruby\logs\mission_<id>.jsonl` and Telegram chat. | All prompts/replies are redacted of secrets; formatted morning report is delivered. | `UNVERIFIED-ON-DEVICE` |

---

## Final Verification Sign-Off

- **Total Checklist Items**: 50 physical verification items
- **Passed**: ____ / 50
- **Failed**: ____ / 50
- **Unverified (Pending On-Device Testing)**: 50 / 50
- **Auditor Signature**: ________________________
- **Date**: ________________________
