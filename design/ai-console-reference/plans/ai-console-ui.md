# AI Agent Console – Frontend-only UI (Antigravity / Claude Code inspired)

## Goal
A polished, fully client-side mock of an agentic AI console. No backend; all data is scripted/mocked with simulated streaming. Empty scaffold today (`src/App.tsx` is blank, `src/index.css` only imports Tailwind), so this is a greenfield build.

## Layout (desktop-first, responsive collapse)
1. **Left sidebar (260px, collapsible)**: workspace switcher, "New task" button, searchable task/conversation list grouped by Today / Earlier with status dots (running, done, needs-review), settings footer with model badge.
2. **Center: conversation / agent stream**
   - Header: task title, model selector dropdown (mock: Sonnet, Opus, Gemini), mode toggle (Plan / Act), token/context meter.
   - Message stream: user bubbles (minimal), assistant markdown-style text, and **agent step cards**: collapsible "Thinking", tool calls (Read file, Edit file, Run command, Search) with status spinner/check, inline diff blocks (red/green), terminal output blocks, and a task checklist with progress.
   - Approval card for risky actions (Allow once / Always allow / Deny).
   - Composer: autosizing textarea, `/` slash-command menu, `@` file mention menu, attach button, send/stop button, Enter to send, Shift+Enter newline.
3. **Right panel (360px, toggleable, tabs)**: *Artifacts* (rendered file preview with syntax-colored code), *Terminal* (mock live console), *Changes* (list of modified files with +/- counts).
4. **Bottom status bar**: branch, connection state, model, cwd, keyboard hints.
5. **Command palette** (Cmd/Ctrl+K): new task, toggle panels, switch model, toggle theme.

## Visual direction
- Dark-first, with light theme toggle. Near-black neutral surfaces (#0b0b0d / #111114), hairline borders (white/8%), one accent (warm coral/orange for a Claude-like feel, with a soft blue-violet gradient glow used sparingly for the "agent working" state).
- Typography: Inter for UI, JetBrains Mono for code/terminal (Google Fonts import in `index.css`, placed after the Tailwind import per rules; font defaults in `@layer base`).
- Details: subtle blinking caret while streaming, shimmer on "Thinking…", smooth panel transitions, custom scrollbars, focus rings, keyboard shortcuts hints as `kbd` chips.
- Icons: `lucide-react` (only new dependency).
- No emojis.

## Behavior (all simulated)
- Sending a message triggers a scripted run: thinking -> checklist appears -> tool call cards animate through running -> done -> diff appears -> approval card -> final streamed answer. Stop button halts the stream.
- Selecting a sidebar task loads a pre-seeded transcript.
- Right panel auto-opens to Changes/Terminal as the run progresses.
- Theme, sidebar, and panel state kept in React state (localStorage for theme).

## File structure
- `src/App.tsx` – shell layout and global state
- `src/components/` – `Sidebar`, `ChatHeader`, `MessageList`, `Message`, `ToolCard`, `DiffBlock`, `TerminalBlock`, `Checklist`, `ApprovalCard`, `Composer`, `RightPanel`, `StatusBar`, `CommandPalette`
- `src/data/mock.ts` – seeded tasks, transcripts, scripted run steps
- `src/hooks/useSimulatedRun.ts` – timer-driven step/stream engine
- `src/index.css` – theme tokens (CSS variables via Tailwind v4 `@theme`), fonts, scrollbars, keyframes

## Verification
- Run `pnpm build` once for type/build check; rely on the existing dev server for preview. Check console for errors only if something fails.

## Assumptions (change on request)
- Dark-first with coral accent; three-pane layout; simulated agent run; add `lucide-react`.
