import { useEffect, useRef, useState } from 'react'
import { Check, ChevronsUpDown, Command, FolderGit2, GitBranch, Moon, Plus, Sun, Terminal } from 'lucide-react'
import type { Task, Workspace } from '../data/mock'

const dot = {
  running: 'bg-accent glow ring-2 ring-accent/25',
  review: 'bg-warn',
  done: 'bg-muted/35',
}

export default function Sidebar({
  tasks,
  activeId,
  onSelect,
  onNew,
  workspaces,
  workspace,
  onSelectWorkspace,
  onOpenPalette,
  light,
  onToggleTheme,
}: {
  tasks: Task[]
  activeId: string
  onSelect: (id: string) => void
  onNew: () => void
  workspaces: Workspace[]
  workspace: Workspace
  onSelectWorkspace: (w: Workspace) => void
  onOpenPalette: () => void
  light: boolean
  onToggleTheme: () => void
}) {
  const [wsOpen, setWsOpen] = useState(false)
  const wsRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!wsOpen) return
    const onDoc = (e: MouseEvent) => {
      if (wsRef.current && !wsRef.current.contains(e.target as Node)) setWsOpen(false)
    }
    document.addEventListener('mousedown', onDoc)
    return () => document.removeEventListener('mousedown', onDoc)
  }, [wsOpen])

  const groups = [...new Set(tasks.map((t) => t.group))]

  return (
    <aside className="flex h-full w-[232px] shrink-0 flex-col border-r border-line bg-surface select-none">
      <div ref={wsRef} className="relative p-2.5">
        <button
          onClick={() => setWsOpen((v) => !v)}
          className="flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left transition hover:bg-fg/[0.045]"
        >
          <span className="grid size-6 shrink-0 place-items-center rounded-lg bg-gradient-to-br from-accent to-accent/70 text-bg">
            <Terminal size={12} strokeWidth={2.4} />
          </span>
          <span className="min-w-0 flex-1 truncate text-[13px] font-semibold tracking-tight text-fg">
            {workspace.name}
          </span>
          <ChevronsUpDown size={13} className="shrink-0 text-muted" />
        </button>

        {wsOpen && (
          <div className="float-shadow rise absolute inset-x-2.5 top-full z-30 mt-1 overflow-hidden rounded-xl border border-line-strong bg-elevated p-1">
            {workspaces.map((w) => (
              <button
                key={w.id}
                onClick={() => {
                  onSelectWorkspace(w)
                  setWsOpen(false)
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left transition hover:bg-fg/[0.06]"
              >
                <FolderGit2 size={13} className="shrink-0 text-muted" />
                <span className="min-w-0 flex-1 truncate text-[12.5px] text-fg">{w.name}</span>
                {w.id === workspace.id && <Check size={13} className="shrink-0 text-accent" />}
              </button>
            ))}
          </div>
        )}
      </div>

      <div className="px-2.5 pb-3">
        <button
          onClick={onNew}
          className="flex w-full items-center gap-2 rounded-xl border border-line bg-elevated/80 px-3 py-2 text-[12.5px] font-medium text-fg transition hover:border-line-strong hover:bg-elevated"
        >
          <Plus size={14} className="text-accent" />
          <span>New session</span>
          <span className="ml-auto font-mono text-[10px] text-muted">⌘N</span>
        </button>
      </div>

      <nav className="flex-1 overflow-y-auto px-2 pb-3">
        {groups.map((g) => (
          <div key={g} className="mb-4">
            <div className="px-2.5 pb-1 text-[10.5px] font-medium text-muted/70">
              {g}
            </div>
            <div className="space-y-0.5">
              {tasks
                .filter((t) => t.group === g)
                .map((t) => {
                  const active = t.id === activeId
                  return (
                    <button
                      key={t.id}
                      onClick={() => onSelect(t.id)}
                      className={`relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition ${
                        active
                          ? 'bg-fg/[0.075] font-medium text-fg'
                          : 'text-fg-soft/80 hover:bg-fg/[0.04] hover:text-fg'
                      }`}
                    >
                      {active && (
                        <span className="absolute inset-y-1.5 left-0 w-0.5 rounded-full bg-accent" />
                      )}
                      <span className={`size-1.5 shrink-0 rounded-full ${dot[t.status]}`} />
                      <span className="min-w-0 flex-1 truncate">{t.title}</span>
                    </button>
                  )
                })}
            </div>
          </div>
        ))}
      </nav>

      <div className="flex items-center gap-1.5 border-t border-line px-3 py-2.5 text-muted">
        <GitBranch size={12} className="shrink-0" />
        <span className="min-w-0 flex-1 truncate font-mono text-[11px]">{workspace.branch}</span>
        <button
          onClick={onToggleTheme}
          title={light ? 'Dark mode' : 'Light mode'}
          aria-label="Toggle theme"
          className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
        >
          {light ? <Moon size={13} /> : <Sun size={13} />}
        </button>
        <button
          onClick={onOpenPalette}
          title="Commands (⌘K)"
          aria-label="Open command palette"
          className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
        >
          <Command size={13} />
        </button>
      </div>
    </aside>
  )
}
