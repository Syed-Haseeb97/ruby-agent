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
4. **Header & Sidebar (`ConsoleView.tsx` & `Sidebar.tsx`)**:
   - **Header** matches reference (`h-12`): three-lines hamburger toggle (`Menu`) on left, active session title only when a conversation is open (no `"Ruby Console"` on home), and right workbench toggle (`PanelRight`).
   - **Sidebar**: Replaced mock workspace switcher with static `Ruby` header; added a scrollable **Features** section of full-width labeled rows (`Briefing`, `Alarms & Todos`, `Operator`, `Mission`, `Voice Live`, `Remote`, `Memory`, `Doctor`, `Awareness` with ON/OFF dot, `Capture selection`, `Settings`, `Help & shortcuts`). Footer keeps **only** the Theme toggle and Command Palette button.
   - Narrow viewports (`< 820px`) open the sidebar as an overlay drawer with backdrop scrim that closes on selection or `Escape`.
5. **Light Mode Polish (`theme.css`)**:
   - Documented light-mode contrast and hairline overrides inside `.light` and `@media (prefers-color-scheme: light)`: `--line: rgba(24, 20, 16, 0.16)`, `--line-strong: rgba(24, 20, 16, 0.30)`, `--muted: #57534e`, `--accent: #b84725`, `--accent-2: #4f46e5`, `--add: #15803d`, `--del: #b91c1c`, `--warn: #b45309`, plus stronger `--shadow-card` / `--shadow-float` and custom styled native checkboxes/radios/selects (`accent-color: var(--accent)`). All `fg-soft`, `muted`, and `accent` combinations achieve `>= 4.5:1` contrast against `bg`, `surface`, and `elevated`.
6. **Right Inspector Panel (`RightPanel.tsx`)**:
   - `Activity` tab maps to real Ruby Computer Use steps, Mission status, and Background Jobs (with `Logs` and `Cancel` actions).
   - `Code` tab extracts fenced code blocks from real assistant replies.
   - `Logs` tab is strictly read-only (no terminal input line) and displays selected background job logs (`get_background_job_logs`) above the `Runtime` log section.
6. **Orb Window Isolation**:
   - `index.html` keeps `background: transparent` on `html, body, #root`; `--bg` is scoped to `.ruby-console-root` so the separate transparent Orb window (`OrbView.tsx` / `LiquidOrbCanvas.tsx`) is unaffected.
7. **Zero Mock Data**:
   - `src/data/mock.ts` and `src/hooks/useAgent.ts` are not shipped; starter prompts trigger real Ruby actions.
