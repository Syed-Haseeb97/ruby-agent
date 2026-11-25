# Ruby "Jarvis" Capabilities — 15-Minute On-Device Checklist

> **Status**: All real hardware, screen, speaker, mic, keyboard, mouse, battery, and network items are **UNVERIFIED-ON-DEVICE** until Haseeb executes this checklist and marks PASS/FAIL.

| # | Test Item | Steps on Device | Expected Result | Status |
|---|---|---|---|---|
| 1 | **Battery proactive alert** | Unplug laptop charger (or let battery drop <=20%) with Battery watcher ON (default). | Static console notice + Windows toast `"Power Unplugged"` / `"Battery Low"`. No pulsing dot. | UNVERIFIED-ON-DEVICE |
| 2 | **Internet proactive alert** | Enable Internet watcher in Settings > Proactive Watchers. Toggle Wi-Fi OFF, wait ~30s, toggle Wi-Fi ON. | Single `"Internet Lost"` alert then `"Internet Restored"` alert (debounced/cooldown). | UNVERIFIED-ON-DEVICE |
| 3 | **"Good morning" routine** | Type or say `"good morning"` in Console. | Runs Morning Briefing + lists today's alarms + weather line. | UNVERIFIED-ON-DEVICE |
| 4 | **Custom routine** | Settings > Routines: enter `"study mode: open VS Code, mute volume, start 25 min timer"`, click **Preview Steps**, then **Save Routine**, then **Run** (or type `"study mode"`). | Step preview shown before save; VS Code opens, volume mutes, 25 min timer is scheduled. | UNVERIFIED-ON-DEVICE |
| 5 | **Selected-text rewrite & replace** | Select a sentence in Notepad, press `Ctrl+Alt+R` (or click **Selection** in Console), click **Rewrite**, then click **Replace**. | Popup shows rewritten text; original clipboard is preserved; Notepad text is replaced only after clicking Replace. | UNVERIFIED-ON-DEVICE |
| 6 | **Blind hotkey blocks screen questions** | Press `Ctrl+Alt+B` (or click `Awareness ON` pill -> `Awareness OFF (Blind)`), then ask `"what's on my screen"`. | Static pill turns `Awareness OFF (Blind)`; Ruby refuses immediately with Blind mode message without capturing screen. | UNVERIFIED-ON-DEVICE |
| 7 | **"Explain this error" on real error** | Turn Awareness ON, focus a window showing an error message, ask `"explain this error"`. | Ruby reads UIA/OCR (or in-memory vision fallback) and explains the error; nothing written to disk. | UNVERIFIED-ON-DEVICE |
| 8 | **System control (volume, brightness, lock, media)** | Run `"set volume to 40"`, `"set brightness to 60"`, `"play/pause"`, `"what's using my CPU/RAM"`, `"lock screen"`. | Volume/brightness report actual OS read-back value; media key toggles playback; top 5 processes listed; lock screen locks Windows. | UNVERIFIED-ON-DEVICE |
| 9 | **Dangerous action confirmation** | Type `"restart"` or `"kill process 1234"`. | Ruby does NOT execute immediately; asks for `/yes <code>`. | UNVERIFIED-ON-DEVICE |
| 10 | **Streaming TTS + Esc cancel** | Ask for a multi-sentence explanation with voice/TTS active; listen for first sentence; press `Esc` mid-reply. | First sentence begins speaking quickly before later sentences finish; pressing `Esc` stops speech immediately. | UNVERIFIED-ON-DEVICE |
