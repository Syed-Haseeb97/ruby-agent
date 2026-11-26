# Ruby Desktop Design System (`docs/DESIGN.md`)

> **Single Design Source of Truth** for Ruby (`ruby-desktop`).

## 1. Platform & Theme Philosophy

Ruby is a native-feeling **Windows desktop assistant** built with Tauri v2 and React.
Its UI adapts automatically to the **Windows system theme (Light and Dark mode)** via CSS custom properties (`@media (prefers-color-scheme: light)` and `@media (prefers-color-scheme: dark)`), defined in a single stylesheet: `crates/ruby-desktop/frontend/src/theme.css`.

- **No hardcoded palette literals** in UI components; all surfaces, borders, text, and semantic accents reference CSS variables (`var(--bg-canvas)`, `var(--bg-surface)`, `var(--border-hairline)`, `var(--text-primary)`, etc.).
- **No external CDNs or network font requests**: Ruby runs offline-first and uses local Windows system fonts exclusively.

## 2. Typography (Zero CDN, Local System Stack)

| Role | CSS Variable | Font Stack |
| :--- | :--- | :--- |
| **UI & Body** | `--font-sans` | `"Segoe UI Variable", "Segoe UI", system-ui, -apple-system, sans-serif` |
| **Display & Headings** | `--font-display` | `"Segoe UI Variable Display", "Segoe UI Variable", "Segoe UI", system-ui, sans-serif` |
| **Metadata, Badges & Code** | `--font-mono` | `"Cascadia Code", "Cascadia Mono", "Consolas", ui-monospace, monospace` |

## 3. Color Tokens

All color tokens are defined in `crates/ruby-desktop/frontend/src/theme.css` for both Light and Dark color schemes:

- **Surfaces**: `--bg-canvas`, `--bg-surface`, `--bg-elevated`, `--bg-muted`, `--bg-ink`
- **Borders**: `--border-hairline`, `--border-subtle`
- **Text**: `--text-primary`, `--text-muted`, `--text-on-ink`, `--text-on-accent`
- **Semantic Status**:
  - Safe / Active: `--accent-safe`, `--accent-safe-bg`
  - Warning / Caution: `--accent-warn`, `--accent-warn-bg`
  - Risk / Error / Destructive: `--accent-risk`, `--accent-risk-bg`

## 4. Liquid Orb & Emotion-Driven Colors

The floating **Liquid Orb** (`LiquidOrbCanvas.tsx` / `OrbView.tsx`) renders on a transparent, frameless, non-activating window and uses **emotion-driven orb colors** and fluid motion to communicate operational and affective states (`Neutral`, `Happy`, `Excited`, `Sad`, `Empathetic`, `Curious`, `Surprised`, plus `Thinking` and `Error`).

## 5. Motion & Accessibility (`prefers-reduced-motion`)

- Subtle, purposeful animations and transitions are allowed across the orb and console UI to provide responsive feedback.
- All animations and transitions **must respect `@media (prefers-reduced-motion: reduce)`**, collapsing animation and transition durations when reduced motion is enabled in Windows Settings.
- Interactive controls must provide explicit accessible roles, labels, and keyboard navigation.
