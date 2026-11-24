# M0 & M1 On-Device Verification Checklist (~15 minutes)

Run Ruby Desktop with:
```powershell
cd D:\projects\ruby-agent\crates\ruby-desktop\frontend; npm run build
cd D:\projects\ruby-agent; cargo run -p ruby-desktop
```

## Part A: Orb Window (M0)

1. **No White Box Around Orb (A1)**
   - Look at the floating orb over a dark window (e.g. VS Code / terminal) and a light window (e.g. Notepad).
   - Expected: Pure transparent background around the circular orb; no white rectangle, no frame, no drop shadow, no rounded-corner border.
   - `[ ] PASS   [ ] FAIL`

2. **Debug Screenshot Toggle (A2)**
   - Open Console -> **Settings** -> **Advanced — Orb & Voice Diagnostics**.
   - Take a screenshot while **"Allow screenshots of Ruby (debug)"** is OFF: orb should be invisible in the screenshot.
   - Turn **"Allow screenshots of Ruby (debug)"** ON and take another screenshot: orb should now appear in the screenshot. Turn it back OFF.
   - `[ ] PASS   [ ] FAIL`

3. **Small Orb Size & Click-Through (A3)**
   - Verify the default orb is small (~72x72 logical px, unobtrusive on 1080p/125% laptop).
   - Switch **Orb Size** between **S (56)**, **M (72)**, and **L (104)** in Settings -> Advanced.
   - Click just outside the orb circle: click should pass through to the underlying window.
   - `[ ] PASS   [ ] FAIL`

4. **Drag & Snap to Each Corner (A4)**
   - Drag the orb near each of the 4 corners of the screen (Top-Left, Top-Right, Bottom-Left, Bottom-Right) and release.
   - Expected: Smooth ~200 ms ease-out slide (no bounce/pulse) to the nearest corner with a 16 px margin, respecting the Windows taskbar.
   - Restart Ruby and verify it restores at the last snapped corner.
   - `[ ] PASS   [ ] FAIL`

5. **Notepad Keeps Focus & Not in Alt+Tab (A4)**
   - Open Notepad, click inside it, and start typing.
   - Drag the orb and release it, then continue typing in Notepad without clicking Notepad again.
   - Press `Alt+Tab` and check the Windows taskbar.
   - Expected: Notepad never loses focus; Ruby Orb does NOT appear in Alt+Tab or the taskbar.
   - `[ ] PASS   [ ] FAIL`

6. **Thinking Animation Every Time — 10 Tries (A5)**
   - Send 10 consecutive messages in the Console (including quick follow-ups).
   - Expected: On every single request (10/10), the orb enters the faceless **Thinking** state with slow continuous meridian rotation (no pulsing/blinking) the moment the request leaves, and exits only on response/error/cancel.
   - `[ ] PASS   [ ] FAIL`

7. **Orb Preview Shows Every State & Emotion (A6)**
   - In **Settings -> Advanced -> Orb Preview**, click each state (`Idle`, `Listening`, `Transcribing`, `Thinking`, `Speaking`, `Acting`, `Error`), each emotion (`Neutral`, `Happy`, `Excited`, `Sad`, `Empathetic`, `Curious`, `Surprised`), and **Test Speaking Animation (No Audio)**.
   - Expected: The floating orb visibly updates to each state/emotion for 5 seconds with zero AI call.
   - `[ ] PASS   [ ] FAIL`

8. **Test Voice Is Heard (A6)**
   - In **Settings -> Advanced**, click **Test voice**.
   - Expected: You hear `"Hello, I am Ruby. This is a voice test."` on your speakers, and the stage log shows engine selected, bytes synthesized, audio sink opened, playback started, and finished (or exact error if a stage failed).
   - `[ ] PASS   [ ] FAIL`

## Part B: Dictation (M1)

9. **Dictation Pastes Only the Transcript in Notepad (B1, B2)**
   - Focus Notepad, hold `Ctrl+Win`, and ask `"what's the weather in Tamil Nadu?"`. Release.
   - Expected: Notepad receives **only** the spoken question (`"What's the weather in Tamil Nadu?"`), NEVER a multi-paragraph answer, NEVER stray clipboard text like `"cargo run -p ruby-desktop"`, and NEVER an `"antigravity.exe"` section.
   - `[ ] PASS   [ ] FAIL`

10. **Dictation in Ruby's Console Becomes a Chat Message (B3)**
    - Focus Ruby's Console window, hold `Ctrl+Win`, and say `"Hello Ruby, what time is it?"`. Release.
    - Expected: The transcript is sent directly as a chat message to Ruby (not pasted into an external app), and Ruby's reply appears in chat and is spoken.
    - `[ ] PASS   [ ] FAIL`

## Part C: Editorial Console (C)

11. **Console Scroll, Stick-to-Bottom, Code Blocks & Input (C)**
    - Send enough messages to overflow the message list.
    - Expected: Only the message list scrolls (header and input stay fixed); new replies stick to the bottom; scrolling up shows **"Jump to latest ↓"**; code blocks scroll horizontally with a working **Copy** button; `Enter` sends and `Shift+Enter` adds a newline (auto-growing up to 6 lines).
    - `[ ] PASS   [ ] FAIL`
