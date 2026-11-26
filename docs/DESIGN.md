# Ruby Desktop Design System (`docs/DESIGN.md`)

> **Single Design Source of Truth** for Ruby (`ruby-desktop`).

## 1. Platform & Theme Philosophy

Ruby is a **Windows desktop assistant** built with Tauri v2, React, and Tailwind CSS v4.
All theme tokens, typography imports, and motion utilities live in a single stylesheet: `crates/ruby-desktop/frontend/src/theme.css`.

- **Dark default**: `:root` defines the dark palette (`--bg: #0c0c0e`, `--surface: #111114`, `--elevated: #17171b`, `--panel: #131317`).
- **Light theme**: `.light` (and `@media (prefers-color-scheme: light)` on `:root:not(.dark)`) defines the warm light palette (`--bg: #faf9f6`, `--surface: #f3f1ec`, `--elevated: #ffffff`, `--panel: #f6f4ef`).
- **Windows system default + override**: Follows Windows `prefers-color-scheme` by default, with a sidebar theme toggle that applies `.light` or `.dark` on `:root`.
- **Zero hardcoded hex colors** in UI components: use semantic Tailwind tokens (`bg-bg`, `bg-surface`, `bg-elevated`, `bg-panel`, `border-line`, `border-line-strong`, `text-fg`, `text-fg-soft`, `text-muted`, `text-accent`, `text-add`, `text-del`, `text-warn`).
- **Transparent Orb window**: The floating Liquid Orb window (`OrbView.tsx` / `LiquidOrbCanvas.tsx`) renders on a separate transparent, frameless, non-activating window (`background: transparent`) with emotion-driven orb colors.

## 2. Typography (Local Bundled Fonts, Zero CDN)

Fonts are bundled locally via `@fontsource` (zero external CDN or network requests):

| Role | CSS Variable / Class | Font Stack |
| :--- | :--- | :--- |
| **UI & Body** | `--font-sans` / `font-sans` | `'Inter', ui-sans-serif, system-ui, sans-serif` (`@fontsource/inter` 400, 500, 600) |
| **Metadata, Badges & Code** | `--font-mono` / `font-mono` | `'JetBrains Mono', ui-monospace, monospace` (`@fontsource/jetbrains-mono` 400, 500) |

## 3. Reference Color Tokens

| Token | Dark (`:root`) | Light (`.light`) | Tailwind Utility |
| :--- | :--- | :--- | :--- |
| `--bg` | `#0c0c0e` | `#faf9f6` | `bg-bg`, `text-bg` |
| `--surface` | `#111114` | `#f3f1ec` | `bg-surface` |
| `--elevated` | `#17171b` | `#ffffff` | `bg-elevated` |
| `--panel` | `#131317` | `#f6f4ef` | `bg-panel` |
| `--line` | `rgba(255, 255, 255, 0.075)` | `rgba(24, 24, 27, 0.085)` | `border-line` |
| `--line-strong` | `rgba(255, 255, 255, 0.14)` | `rgba(24, 24, 27, 0.16)` | `border-line-strong` |
| `--fg` | `#f0f0f3` | `#18181b` | `text-fg` |
| `--fg-soft` | `#c4c4cc` | `#3f3f46` | `text-fg-soft` |
| `--muted` | `#7f7f8c` | `#71717a` | `text-muted` |
| `--accent` | `#e07a5f` | `#d2603c` | `bg-accent`, `text-accent` |
| `--accent-2` | `#818cf8` | `#6366f1` | `text-accent-2` |
| `--add` | `#4ade80` | `#16a34a` | `text-add` |
| `--del` | `#f87171` | `#dc2626` | `text-del` |
| `--warn` | `#fbbf24` | `#d97706` | `text-warn` |

## 4. Component Patterns

- **Modal chrome**: Scrim `bg-black/55 backdrop-blur-sm`; container `bg-elevated border border-line-strong rounded-2xl float-shadow`.
- **Section headers**: `text-muted text-[10.5px] uppercase tracking-wider font-medium`.
- **Inputs & selects**: `bg-surface border border-line rounded-lg text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55`.
- **Primary buttons**: `bg-accent text-bg rounded-lg font-medium`.
- **Secondary buttons**: `border border-line bg-elevated text-fg rounded-lg`.

## 5. Motion & Accessibility (`prefers-reduced-motion`)

- Purposeful animations (`.shimmer`, `.caret::after`, `.rise`, `.glow`, `.hero-aurora`, `.orbit-slow`, `.float-a/b/c`) are defined in `theme.css`.
- `@media (prefers-reduced-motion: reduce)` disables all keyframe animations (`animation: none !important`).
- Interactive controls provide explicit accessible roles, labels, and `:focus-visible` outlines.
