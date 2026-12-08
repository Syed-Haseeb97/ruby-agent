# Security TODO — Computer Use (`ruby-actions`)

This file tracks remaining security risks in the Computer Use agent loop (`crates/ruby-actions/src/computer_use/`) that are **not** fully eliminated by current OS/policy guardrails:

1. **Prompt Injection via Untrusted Screen / UIA Content**
   - **Risk**: Malicious text inside web pages, documents, emails, or UIA element names/values is fed into the vision/action model and can attempt to steer tool calls or synthesize unintended input.
   - **Current Mitigation**: Window-title/process denylist, browser safety policy, and elevation/password-field guardrails.
   - **Remaining Work**: Strict untrusted-data framing/isolation, per-action scope pinning to the user's explicit target app/domain, and confirmation gates for high-impact actions.

2. **TOCTOU (Time-of-Check to Time-of-Use) Between Observation and Action**
   - **Risk**: Between step-start security checks (`is_session_locked`, `is_foreground_elevated_or_secure_desktop`, denylist check, UIA/screenshot capture) and `executor.execute(action)`, the desktop state can change (e.g., session lock, UAC prompt, or focus shift).
   - **Current Mitigation**: Checks run at the start of every step and `is_session_locked()` now fails closed via `OpenInputDesktop`.
   - **Remaining Work**: Re-verify foreground window identity and input-desktop lock state immediately before `SendInput` / mouse/keyboard dispatch inside the executor.

3. **Stale Coordinates**
   - **Risk**: Window movement, resizing, scrolling, DPI changes, or layout shifts between screenshot/UIA observation and click execution can cause clicks to hit an unintended control.
   - **Current Mitigation**: UIA-first observation provides semantic element bounds.
   - **Remaining Work**: Re-resolve target element bounding box or abort if the target window bounds/scroll offset changed since observation.

4. **Wrong Foreground Window / Focus Steal**
   - **Risk**: Background notifications, toasts, or popups stealing foreground focus can redirect `TypeText` or `Click` to an unintended window (including sensitive dialogs).
   - **Current Mitigation**: Pre-step foreground window inspection and denylist check.
   - **Remaining Work**: Pin the expected `HWND` / process ID at task or step start, verify `GetForegroundWindow()` still matches immediately prior to input injection, and abort on unexpected focus change.
