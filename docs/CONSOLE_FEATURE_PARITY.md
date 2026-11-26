# Console & Settings Feature Parity Inventory

| Feature | Status | Proven By (File / Test) |
| --- | --- | --- |
| Chat message list & user/assistant turn cards | [x] | `crates/ruby-desktop/frontend/src/ConsoleView.tsx`, `console.test.tsx` |
| Fixed header, flex `min-h-0` scroll container, composer footer | [x] | `ConsoleView.tsx`, `console.test.tsx` (`renders fixed header...`) |
| Stick-to-bottom + "Jump to latest" when scrolled up | [x] | `ConsoleView.tsx`, `console.test.tsx` (`sticks to bottom...`) |
| Scroll position preserved when messages arrive above fold | [x] | `ConsoleView.tsx` (`useLayoutEffect` delta), `console.test.tsx` |
| Markdown rendering (headings, lists, tables, inline code) | [x] | `ConsoleMarkdown.tsx`, `console.test.tsx` (`renders markdown...`) |
| Code blocks with horizontal scroll & Copy button | [x] | `ConsoleMarkdown.tsx`, `console.test.tsx` (`renders markdown...`) |
| Auto-growing input (max 6 lines), Enter send, Shift+Enter newline | [x] | `ConsoleView.tsx`, `console.test.tsx` (`supports Enter to send...`) |
| Very long messages (50k+ chars) & small window resize (`320x240`) | [x] | `ConsoleView.tsx`, `console.test.tsx` (`renders very long messages...`) |
| Keyboard focus, tab order, & 100/125/150% DPI flex layout | [x] | `ConsoleView.tsx`, `console.test.tsx` (`supports keyboard focus...`) |
| Windows light/dark theme via CSS variables, local system fonts (no CDN), `prefers-reduced-motion` support | [x] | `theme.css`, `main.tsx`, `index.html`, `ConsoleView.tsx`, `console.test.tsx`, `lib.rs::test_tauri_conf_orb_flags` |
| Task suggestion chips (`computer_use`, `mission`, `background_task`, never auto-started) | [x] | `ConsoleView.tsx` (`pendingSuggestion`), `commands.rs::test_send_chat_message_suggestion_never_launches_agent_loop_or_supervisor` |
| Dictation mode documentation (`Ctrl+Win` external vs Ruby console) & error banner | [x] | `ConsoleView.tsx` (`console-help-panel`, `dictation_chat_message`, `dictation_error`), `console.test.tsx` |
| TTS engine selector & Stop Speech button (`cancel_speech`) | [x] | `ConsoleView.tsx` |
| Computer Use (Mode A): goal, dry-run toggle, Start/Stop, step log | [x] | `ConsoleView.tsx` (`activeDrawer === "operator"`) |
| Tool Confirmation modal (`/yes <code>` / `confirm_tool_execution`) | [x] | `ConsoleView.tsx` (`cuConfirmation`) |
| Background Tasks (Mode B): submit, list, cancel, view logs | [x] | `ConsoleView.tsx` (`activeOperatorTab === "background"`) |
| Mission Mode: start, stop, status, workspace root, dry-run | [x] | `ConsoleView.tsx` (`activeDrawer === "mission"`) |
| Voice Live: start, stop, status, transcript | [x] | `ConsoleView.tsx` (`activeDrawer === "voice"`) |
| Telegram Remote status & disconnect | [x] | `ConsoleView.tsx` (`activeDrawer === "remote"`) |
| Setup Wizard (`is_first_run`) | [x] | `ConsoleView.tsx`, `SetupWizard.tsx` |
| Doctor Diagnostics modal (`run_doctor`) | [x] | `ConsoleView.tsx`, `DoctorModal.tsx` |
| Settings Panel: allowed roots, Computer Use, Gemini CLI toggle, auto-rollback toggle, provider chain reorder/add/remove/test, Orb size S/M/L, Allow screenshots of Ruby (debug), Orb Preview 5s force state/emotion, Test voice | [x] | `SettingsPanel.tsx`, `settings.test.tsx` |
