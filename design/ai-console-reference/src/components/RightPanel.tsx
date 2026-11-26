import { useEffect, useState } from 'react'
import {
  Check,
  ChevronRight,
  Copy,
  FileCode2,
  GitCompare,
  RotateCcw,
  SquareTerminal,
  Trash2,
  X,
} from 'lucide-react'
import type { Artifact, Change } from '../data/mock'

export type Tab = 'changes' | 'terminal' | 'artifacts'
const tabs: { id: Tab; label: string; icon: typeof GitCompare }[] = [
  { id: 'changes', label: 'Changes', icon: GitCompare },
  { id: 'artifacts', label: 'Code', icon: FileCode2 },
  { id: 'terminal', label: 'Terminal', icon: SquareTerminal },
]

function highlightTs(line: string) {
  const escaped = line.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
  if (escaped.trimStart().startsWith('//')) {
    return `<span style="color:var(--muted);font-style:italic">${escaped}</span>`
  }
  return escaped
    .replace(/('[^']*'|`[^`]*`)/g, '<span style="color:var(--add)">$1</span>')
    .replace(
      /\b(import|from|export|async|function|const|let|if|throw|return|await|new)\b/g,
      '<span style="color:var(--accent)">$1</span>',
    )
    .replace(
      /\b(Request|HttpError|Date|Promise|describe|expect|it|vi)\b/g,
      '<span style="color:var(--accent-2)">$1</span>',
    )
    .replace(/\b(\d[\d_]*)\b/g, '<span style="color:var(--warn)">$1</span>')
}

export default function RightPanel({
  tab,
  setTab,
  changes,
  terminal,
  artifacts,
  selectedArtifact,
  onSelectArtifact,
  onDecideChange,
  onRunTerminal,
  onClose,
}: {
  tab: Tab
  setTab: (t: Tab) => void
  changes: Change[]
  terminal: string[]
  artifacts: Artifact[]
  selectedArtifact: string | null
  onSelectArtifact: (file: string) => void
  onDecideChange: (file: string, decision: 'accepted' | 'reverted') => void
  onRunTerminal: (cmd: string) => void
  onClose: () => void
}) {
  const [expandedFile, setExpandedFile] = useState<string | null>(null)
  const [copiedCode, setCopiedCode] = useState(false)
  const [termInput, setTermInput] = useState('')

  useEffect(() => {
    if (selectedArtifact && changes.some((c) => c.file === selectedArtifact)) {
      setExpandedFile(selectedArtifact)
    } else if (changes.length && (!expandedFile || !changes.some((c) => c.file === expandedFile))) {
      setExpandedFile(changes[0].file)
    }
  }, [changes, expandedFile, selectedArtifact])

  const activeArtifact =
    artifacts.find((a) => a.file === selectedArtifact) ?? artifacts[0] ?? null

  const copyArtifact = () => {
    if (!activeArtifact) return
    navigator.clipboard?.writeText(activeArtifact.code)
    setCopiedCode(true)
    setTimeout(() => setCopiedCode(false), 1400)
  }

  return (
    <aside className="flex h-full w-[372px] shrink-0 flex-col border-l border-line bg-panel">
      <div className="flex h-12 shrink-0 items-center gap-1 border-b border-line px-2.5">
        {tabs.map(({ id, label, icon: I }) => {
          const count = id === 'changes' ? changes.length : 0
          return (
            <button
              key={id}
              onClick={() => setTab(id)}
              className={`flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-[12px] font-medium transition ${
                tab === id
                  ? 'bg-elevated text-fg shadow-xs ring-1 ring-line'
                  : 'text-muted hover:bg-fg/[0.04] hover:text-fg'
              }`}
            >
              <I size={13} className={tab === id ? 'text-accent' : ''} />
              <span>{label}</span>
              {count > 0 && (
                <span className="rounded-full bg-accent/15 px-1.5 font-mono text-[10px] text-accent">
                  {count}
                </span>
              )}
            </button>
          )
        })}
        <button
          onClick={onClose}
          aria-label="Close panel"
          className="ml-auto rounded-lg p-1.5 text-muted transition hover:bg-fg/[0.06] hover:text-fg"
        >
          <X size={14} />
        </button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto p-3">
        {tab === 'changes' &&
          (changes.length ? (
            <div className="space-y-2">
              {changes.map((c) => {
                const open = expandedFile === c.file
                return (
                  <div
                    key={c.file}
                    className="rise overflow-hidden rounded-xl border border-line bg-surface"
                  >
                    <button
                      onClick={() => setExpandedFile(open ? null : c.file)}
                      className="flex w-full items-center gap-2 px-3 py-2.5 text-left transition hover:bg-fg/[0.03]"
                    >
                      <ChevronRight
                        size={13}
                        className={`shrink-0 text-muted transition-transform ${open ? 'rotate-90' : ''}`}
                      />
                      <span className="min-w-0 flex-1 truncate font-mono text-[12px] font-medium text-fg">
                        {c.file}
                      </span>
                      <span className="shrink-0 font-mono text-[11px] text-add">+{c.add}</span>
                      <span className="shrink-0 font-mono text-[11px] text-del">-{c.del}</span>
                    </button>

                    {open && (
                      <>
                        <pre className="max-h-60 overflow-auto border-t border-line bg-bg/75 py-1.5 font-mono text-[11px] leading-[1.6]">
                          {c.lines.map((l, i) => (
                            <div
                              key={i}
                              className={`flex px-2.5 ${
                                l.t === '+'
                                  ? 'bg-add/[0.1] text-add'
                                  : l.t === '-'
                                    ? 'bg-del/[0.1] text-del'
                                    : 'text-muted'
                              }`}
                            >
                              <span className="w-6 shrink-0 select-none pr-1.5 text-right text-[10px] text-muted/45">
                                {l.newN ?? l.oldN ?? ''}
                              </span>
                              <span className="w-3.5 shrink-0 select-none opacity-80">{l.t}</span>
                              <span className={l.t === ' ' ? 'text-fg-soft/75' : ''}>
                                {l.s || ' '}
                              </span>
                            </div>
                          ))}
                        </pre>
                        <div className="flex items-center gap-1.5 border-t border-line bg-elevated/40 px-2.5 py-1.5 text-[11px]">
                          <button
                            onClick={() => onDecideChange(c.file, 'accepted')}
                            className={`inline-flex items-center gap-1 rounded-md px-2 py-1 font-medium transition ${
                              c.decision === 'accepted'
                                ? 'bg-add/20 text-add'
                                : 'text-muted hover:bg-add/12 hover:text-add'
                            }`}
                          >
                            <Check size={11} /> Accept
                          </button>
                          <button
                            onClick={() => onDecideChange(c.file, 'reverted')}
                            className={`inline-flex items-center gap-1 rounded-md px-2 py-1 font-medium transition ${
                              c.decision === 'reverted'
                                ? 'bg-del/20 text-del'
                                : 'text-muted hover:bg-del/12 hover:text-del'
                            }`}
                          >
                            <RotateCcw size={11} /> Revert
                          </button>
                        </div>
                      </>
                    )}
                  </div>
                )
              })}
            </div>
          ) : (
            <Empty title="No changes" />
          ))}

        {tab === 'terminal' && (
          <div className="card-shadow flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-bg">
            <div className="flex items-center justify-between border-b border-line bg-surface/80 px-3 py-2 text-[11px] text-muted">
              <span className="font-mono">zsh · northwind-api</span>
              <button
                onClick={() => onRunTerminal('clear')}
                title="Clear terminal"
                className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 transition hover:bg-fg/[0.06] hover:text-fg"
              >
                <Trash2 size={11} /> Clear
              </button>
            </div>
            <pre className="flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-[1.6] text-fg-soft">
              {terminal.map((l, i) => (
                <div
                  key={i}
                  className={
                    l.includes('✓') || l.includes('passed')
                      ? 'text-add'
                      : l.startsWith('$')
                        ? 'font-medium text-fg'
                        : l.trim().startsWith('RUN')
                          ? 'text-accent-2'
                          : 'text-fg-soft/85'
                  }
                >
                  {l || '\u00a0'}
                </div>
              ))}
            </pre>
            <form
              onSubmit={(e) => {
                e.preventDefault()
                if (!termInput.trim()) return
                onRunTerminal(termInput)
                setTermInput('')
              }}
              className="flex items-center gap-2 border-t border-line bg-surface/50 px-3 py-2 font-mono text-[12px]"
            >
              <span className="select-none text-accent">$</span>
              <input
                value={termInput}
                onChange={(e) => setTermInput(e.target.value)}
                placeholder="Try: git status, pnpm test, ls, help"
                className="w-full bg-transparent text-fg outline-none placeholder:text-muted/60"
              />
            </form>
          </div>
        )}

        {tab === 'artifacts' &&
          (activeArtifact ? (
            <div className="card-shadow flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-bg">
              {artifacts.length > 1 && (
                <div className="flex gap-1 overflow-x-auto border-b border-line bg-surface/90 px-2 pt-2">
                  {artifacts.map((art) => {
                    const active = art.file === activeArtifact.file
                    const shortName = art.file.split('/').pop()
                    return (
                      <button
                        key={art.file}
                        onClick={() => onSelectArtifact(art.file)}
                        className={`rounded-t-lg border-x border-t px-2.5 py-1.5 font-mono text-[11px] transition ${
                          active
                            ? 'border-line bg-bg text-fg'
                            : 'border-transparent text-muted hover:text-fg'
                        }`}
                      >
                        {shortName}
                      </button>
                    )
                  })}
                </div>
              )}
              <div className="flex items-center justify-between border-b border-line bg-surface/50 px-3 py-2 text-[11.5px]">
                <span className="truncate font-mono text-muted">{activeArtifact.file}</span>
                <button
                  onClick={copyArtifact}
                  className="inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-0.5 text-[11px] text-muted transition hover:bg-fg/[0.06] hover:text-fg"
                >
                  {copiedCode ? <Check size={11} className="text-add" /> : <Copy size={11} />}
                  {copiedCode ? 'Copied' : 'Copy'}
                </button>
              </div>
              <pre className="flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-[1.65]">
                {activeArtifact.code.split('\n').map((l, i) => (
                  <div key={i} className="flex gap-3">
                    <span className="w-5 shrink-0 select-none text-right text-[10.5px] text-muted/45">
                      {i + 1}
                    </span>
                    <span dangerouslySetInnerHTML={{ __html: highlightTs(l) || ' ' }} />
                  </div>
                ))}
              </pre>
              <div className="flex items-center justify-between border-t border-line bg-surface/60 px-3 py-1.5 font-mono text-[10.5px] text-muted">
                <span>{activeArtifact.language}</span>
                <span>{activeArtifact.code.split('\n').length} lines · UTF-8</span>
              </div>
            </div>
          ) : (
            <Empty title="No files" />
          ))}
      </div>
    </aside>
  )
}

const Empty = ({ title }: { title: string }) => (
  <div className="grid flex-1 place-items-center p-6 text-[12.5px] text-muted">{title}</div>
)
