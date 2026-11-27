# Deliberate Differences from `design/ai-console-reference`

This file documents every intentional difference between the shipped Ruby desktop console (`crates/ruby-desktop/frontend`) and the Figma Make reference (`design/ai-console-reference`).

1. **Keyboard Shortcut Labels (`⌘` -> `Ctrl+`)**:
   - Ruby targets Windows desktop; `CommandPalette.tsx` and `Sidebar.tsx` display `Ctrl+N`, `Ctrl+K`, `Ctrl+B`, and `Ctrl+J` instead of macOS `⌘` glyphs.
2. **Composer Controls (`Composer.tsx`)**:
   - **Omitted**: Fake attach file, `@` mention, and hold-to-talk Mic button (`BLOCKED`: no `ask_ruby_start` / `ask_ruby_stop` Tauri command exists in `crates/ruby-desktop/src/commands.rs`, and Rust crates are frozen).
   - **Added**: Real Ruby **Private Chat** lock toggle (`toggle_private_chat_cmd`), **TTS engine selector** (`Edge-TTS`, `ElevenLabs`, `System`), and **Provider/Model selector** wired to `get_provider_chain_status` / `update_provider_chain_order`.
   - **Removed**: Extra keyboard hint line under the composer in conversation mode (hints remain inside Help and Command Palette).
3. **Slash Commands (`Composer.tsx` & `ConsoleView.tsx`)**:
   - Replaced reference mock slash commands with real Ruby commands: `/yes`, `/private`, `/memory`, `/doctor`, `/settings`, `/briefing`, `/alarms`, and `/voice`.
4. **Sidebar Footer (`Sidebar.tsx`)**:
   - Replaced mock workspace switcher with a static `Ruby` header.
   - Added a compact icon row in the sidebar footer for Ruby drawers/actions (`Briefing`, `Alarms`, `Operator`, `Mission`, `Voice`, `Remote`) alongside `Memory`, `Settings`, `Doctor`, `Awareness` (with live ON/OFF status dot), `Capture Selection`, `Help`, `Theme Toggle`, and `Command Palette`.
5. **Right Inspector Panel (`RightPanel.tsx`)**:
   - `Activity` tab maps to real Ruby Computer Use steps, Mission status, and Background Jobs (with `Logs` and `Cancel` actions).
   - `Code` tab extracts fenced code blocks from real assistant replies.
   - `Logs` tab is strictly read-only (no terminal input line) and displays selected background job logs (`get_background_job_logs`) above the `Runtime` log section.
6. **Orb Window Isolation**:
   - `index.html` keeps `background: transparent` on `html, body, #root`; `--bg` is scoped to `.ruby-console-root` so the separate transparent Orb window (`OrbView.tsx` / `LiquidOrbCanvas.tsx`) is unaffected.
7. **Zero Mock Data**:
   - `src/data/mock.ts` and `src/hooks/useAgent.ts` are not shipped; starter prompts trigger real Ruby actions.
