import { Fragment, useState } from 'react'
import {
  ArrowUpRight,
  Brain,
  Check,
  ChevronRight,
  Circle,
  FileCode2,
  FileText,
  Loader2,
  Pencil,
  Search,
  Sparkles,
  SquareTerminal,
} from 'lucide-react'
import type { Block } from '../data/mock'

const icons = { read: FileText, edit: Pencil, run: SquareTerminal, search: Search }

export function RichText({ text }: { text: string }) {
  const tokens = text.split(/(`[^`]+`|\*\*[^*]+\*\*|@[\w./-]+)/g)
  return (
    <>
      {tokens.map((tok, i) => {
        if (tok.startsWith('`') && tok.endsWith('`')) {
          return (
            <code
              key={i}
              className="mx-0.5 rounded-md border border-line bg-fg/[0.045] px-1.5 py-0.5 font-mono text-[12.5px] text-fg"
            >
              {tok.slice(1, -1)}
            </code>
          )
        }
        if (tok.startsWith('**') && tok.endsWith('**')) {
          return (
            <strong key={i} className="font-semibold text-fg">
              {tok.slice(2, -2)}
            </strong>
          )
        }
        if (tok.startsWith('@') && tok.length > 2) {
          return (
            <span
              key={i}
              className="inline-flex items-center rounded-md border border-accent/25 bg-accent/10 px-1.5 py-0.5 font-mono text-[12px] text-accent"
            >
              {tok}
            </span>
          )
        }
        return <Fragment key={i}>{tok}</Fragment>
      })}
    </>
  )
}

export function AssistantTurn({
  blocks,
  streaming,
  onApprove,
  onInspectFile,
}: {
  blocks: Block[]
  streaming: boolean
  onApprove: (ok: boolean) => void
  onInspectFile: (file: string) => void
}) {
  const [traceOpen, setTraceOpen] = useState(false)

  const traceBlocks = blocks.filter(
    (b) => b.type === 'thinking' || b.type === 'checklist' || b.type === 'tool' || b.type === 'terminal',
  )
  const diffs = blocks.filter((b): b is Extract<Block, { type: 'diff' }> => b.type === 'diff')
  const approvals = blocks.filter((b): b is Extract<Block, { type: 'approval' }> => b.type === 'approval')
  const texts = blocks.filter((b): b is Extract<Block, { type: 'text' }> => b.type === 'text')

  const activeTool = [...blocks].reverse().find(
    (b): b is Extract<Block, { type: 'tool' | 'thinking' }> =>
      (b.type === 'tool' && b.state === 'running') || (b.type === 'thinking' && !b.done),
  )

  const stepCount = traceBlocks.filter((b) => b.type === 'tool' || b.type === 'terminal').length
  const thinking = traceBlocks.find((b): b is Extract<Block, { type: 'thinking' }> => b.type === 'thinking')

  const summaryLabel = activeTool
    ? activeTool.type === 'thinking'
      ? 'Thinking…'
      : `${activeTool.title} ${activeTool.detail}…`
    : `${stepCount || 1} ${stepCount === 1 ? 'step' : 'steps'}${thinking?.duration ? ` · ${thinking.duration}` : ''}`

  return (
    <div className="space-y-3">
      {traceBlocks.length > 0 && (
        <div className="rise">
          <button
            type="button"
            onClick={() => setTraceOpen((v) => !v)}
            className="inline-flex items-center gap-2 rounded-full border border-line bg-surface/90 px-3 py-1 text-[12px] text-muted transition hover:border-line-strong hover:text-fg"
          >
            {activeTool ? (
              <Loader2 size={12} className="animate-spin text-accent" />
            ) : (
              <Sparkles size={12} className="text-accent" />
            )}
            <span className={activeTool ? 'shimmer font-medium' : ''}>{summaryLabel}</span>
            <ChevronRight
              size={12}
              className={`transition-transform ${traceOpen ? 'rotate-90' : ''}`}
            />
          </button>

          {traceOpen && (
            <div className="mt-2.5 ml-2 space-y-2 border-l border-line pl-3.5">
              {traceBlocks.map((b, i) => (
                <TraceItem key={i} b={b} />
              ))}
            </div>
          )}
        </div>
      )}

      {approvals.map((ap, i) => (
        <div
          key={i}
          className="card-shadow rise flex flex-wrap items-center gap-3 rounded-xl border border-accent/35 bg-accent/[0.06] px-3.5 py-2.5"
        >
          <code className="min-w-0 flex-1 truncate font-mono text-[12.5px] text-fg">
            <span className="mr-1.5 text-accent">$</span>
            {ap.command}
          </code>
          {ap.state === 'pending' ? (
            <div className="flex items-center gap-1.5 text-[12px]">
              <button
                onClick={() => onApprove(true)}
                className="rounded-lg bg-accent px-3 py-1 font-medium text-bg transition hover:brightness-110"
              >
                Allow
              </button>
              <button
                onClick={() => onApprove(false)}
                className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-muted transition hover:text-fg"
              >
                Deny
              </button>
            </div>
          ) : (
            <span className={`text-[11.5px] ${ap.state === 'allowed' ? 'text-add' : 'text-del'}`}>
              {ap.state === 'allowed' ? 'Allowed' : 'Denied'}
            </span>
          )}
        </div>
      ))}

      {texts.map((t, i) => (
        <p
          key={i}
          className={`rise text-[14.5px] leading-[1.68] text-fg ${
            streaming && i === texts.length - 1 ? 'caret' : ''
          }`}
        >
          <RichText text={t.text} />
        </p>
      ))}

      {diffs.length > 0 && (
        <div className="rise flex flex-wrap gap-2 pt-0.5">
          {diffs.map((d) => (
            <button
              key={d.file}
              onClick={() => onInspectFile(d.file)}
              className="group inline-flex items-center gap-2 rounded-xl border border-line bg-surface px-3 py-1.5 text-[12px] transition hover:border-accent/45 hover:bg-elevated"
            >
              <FileCode2 size={13} className="text-accent" />
              <span className="font-mono text-fg">{d.file.split('/').pop()}</span>
              <span className="font-mono text-[11px] text-add">+{d.add}</span>
              <span className="font-mono text-[11px] text-del">-{d.del}</span>
              <ArrowUpRight
                size={12}
                className="text-muted transition group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-fg"
              />
            </button>
          ))}
        </div>
      )}
    </div>
  )
}

function TraceItem({ b }: { b: Block }) {
  if (b.type === 'thinking') {
    return (
      <div className="flex items-start gap-2 text-[12px] leading-relaxed text-muted">
        <Brain size={12} className="mt-1 shrink-0 text-accent-2" />
        <span>
          <RichText text={b.text} />
        </span>
      </div>
    )
  }
  if (b.type === 'checklist') {
    return (
      <ul className="space-y-1 text-[12px]">
        {b.items.map((item) => (
          <li key={item.label} className="flex items-center gap-2 text-muted">
            {item.state === 'done' ? (
              <Check size={11} className="text-add" />
            ) : item.state === 'doing' ? (
              <Loader2 size={11} className="animate-spin text-accent" />
            ) : (
              <Circle size={10} className="opacity-40" />
            )}
            <span className={item.state === 'doing' ? 'text-fg' : ''}>{item.label}</span>
          </li>
        ))}
      </ul>
    )
  }
  if (b.type === 'tool') {
    const I = icons[b.kind]
    return (
      <div className="flex items-center gap-2 text-[12px] text-muted">
        <I size={12} className="shrink-0" />
        <span className="font-medium text-fg-soft">{b.title}</span>
        <code className="truncate font-mono text-[11.5px]">{b.detail}</code>
        {b.meta && <span className="ml-auto font-mono text-[11px] opacity-70">{b.meta}</span>}
      </div>
    )
  }
  if (b.type === 'terminal') {
    return (
      <div className="flex items-center gap-2 font-mono text-[11.5px] text-add">
        <SquareTerminal size={12} className="shrink-0 text-muted" />
        <span className="truncate">{b.lines[b.lines.length - 1] ?? b.command}</span>
      </div>
    )
  }
  return null
}
