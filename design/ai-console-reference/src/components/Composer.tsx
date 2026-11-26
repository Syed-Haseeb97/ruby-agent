import { useEffect, useRef, useState } from 'react'
import {
  ArrowUp,
  AtSign,
  Check,
  ChevronDown,
  FileCode2,
  Paperclip,
  Slash,
  Sparkles,
  Square,
  X,
} from 'lucide-react'
import { commands, files, models, type ModelOption } from '../data/mock'

export default function Composer({
  running,
  onSend,
  onStop,
  value,
  setValue,
  model,
  onSelectModel,
  centered = false,
}: {
  running: boolean
  onSend: (s: string) => void
  onStop: () => void
  value: string
  setValue: (s: string) => void
  model: ModelOption
  onSelectModel: (m: ModelOption) => void
  centered?: boolean
}) {
  const ref = useRef<HTMLTextAreaElement>(null)
  const modelRef = useRef<HTMLDivElement>(null)
  const [sel, setSel] = useState(0)
  const [dismissed, setDismissed] = useState(false)
  const [attached, setAttached] = useState<string[]>([])
  const [modelOpen, setModelOpen] = useState(false)

  const word = value.split(/\s/).pop() ?? ''
  const isSlash = word.startsWith('/') && value.trim() === word
  const isMention = word.startsWith('@')
  const menu = dismissed
    ? []
    : isSlash
      ? commands
          .filter((c) => c.name.startsWith(word))
          .map((c) => ({ k: c.name, h: c.hint, kind: 'cmd' as const }))
      : isMention
        ? files
            .filter((f) => f.toLowerCase().includes(word.slice(1).toLowerCase()))
            .map((f) => ({ k: '@' + f, h: 'Workspace file', kind: 'file' as const }))
        : []

  useEffect(() => {
    setDismissed(false)
  }, [value])

  useEffect(() => {
    if (!modelOpen) return
    const onDoc = (e: MouseEvent) => {
      if (modelRef.current && !modelRef.current.contains(e.target as Node)) setModelOpen(false)
    }
    document.addEventListener('mousedown', onDoc)
    return () => document.removeEventListener('mousedown', onDoc)
  }, [modelOpen])

  useEffect(() => {
    if (!ref.current) return
    ref.current.style.height = 'auto'
    ref.current.style.height = Math.min(ref.current.scrollHeight, 180) + 'px'
  }, [value])

  const pick = (k: string) => {
    setValue(value.slice(0, value.length - word.length) + k + ' ')
    setSel(0)
    ref.current?.focus()
  }

  const addAttachment = () => {
    const next = files.find((f) => !attached.includes(f))
    if (next) setAttached((a) => [...a, next])
    ref.current?.focus()
  }

  const submit = () => {
    if (!value.trim() || running) return
    const prefix = attached.length ? attached.map((f) => `@${f}`).join(' ') + ' ' : ''
    onSend((prefix + value.trim()).trim())
    setValue('')
    setAttached([])
  }

  return (
    <div
      className={
        centered
          ? 'relative w-full'
          : 'relative shrink-0 bg-gradient-to-t from-bg via-bg/95 to-transparent px-6 pt-3 pb-5'
      }
    >
      <div className={centered ? 'relative' : 'relative mx-auto max-w-[660px]'}>
        {menu.length > 0 && (
          <div className="float-shadow rise absolute bottom-full mb-2 w-full overflow-hidden rounded-xl border border-line-strong bg-elevated p-1.5">
            {menu.map((m, i) => (
              <button
                key={m.k}
                onMouseEnter={() => setSel(i)}
                onClick={() => pick(m.k)}
                className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition ${
                  i === sel % menu.length ? 'bg-fg/[0.08] text-fg' : 'text-fg-soft'
                }`}
              >
                <span className="grid size-5 shrink-0 place-items-center rounded-md border border-line bg-surface text-muted">
                  {m.kind === 'cmd' ? <Slash size={11} /> : <FileCode2 size={11} />}
                </span>
                <span className="font-mono font-medium">{m.k}</span>
                <span className="truncate text-[12px] text-muted">{m.h}</span>
              </button>
            ))}
          </div>
        )}

        <div
          className={`float-shadow rounded-2xl border bg-elevated transition ${
            running
              ? 'border-accent/45 ring-1 ring-accent/20'
              : 'border-line-strong focus-within:border-accent/50'
          }`}
        >
          {attached.length > 0 && (
            <div className="flex flex-wrap gap-1.5 border-b border-line px-3.5 py-2">
              {attached.map((f) => (
                <span
                  key={f}
                  className="inline-flex items-center gap-1.5 rounded-md border border-line bg-surface px-2 py-0.5 font-mono text-[11px] text-fg-soft"
                >
                  <FileCode2 size={11} className="text-accent" />
                  {f.split('/').pop()}
                  <button
                    type="button"
                    aria-label={`Remove ${f}`}
                    onClick={() => setAttached((a) => a.filter((x) => x !== f))}
                    className="text-muted hover:text-fg"
                  >
                    <X size={11} />
                  </button>
                </span>
              ))}
            </div>
          )}

          <textarea
            ref={ref}
            rows={centered ? 2 : 1}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => {
              if (menu.length) {
                if (e.key === 'Escape') {
                  e.preventDefault()
                  setDismissed(true)
                  return
                }
                if (e.key === 'ArrowDown') {
                  e.preventDefault()
                  setSel(sel + 1)
                  return
                }
                if (e.key === 'ArrowUp') {
                  e.preventDefault()
                  setSel(sel + menu.length - 1)
                  return
                }
                if (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey)) {
                  e.preventDefault()
                  pick(menu[sel % menu.length].k)
                  return
                }
              }
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault()
                submit()
              }
            }}
            placeholder="Ask anything…"
            className="max-h-[180px] w-full resize-none bg-transparent px-4 pt-3.5 pb-1.5 text-[14px] leading-relaxed text-fg outline-none placeholder:text-muted/80"
          />

          <div className="flex items-center gap-1 px-2.5 pb-2.5 pt-1">
            <button
              type="button"
              onClick={addAttachment}
              title="Attach file"
              aria-label="Attach file"
              className="rounded-lg p-1.5 text-muted transition hover:bg-fg/[0.06] hover:text-fg"
            >
              <Paperclip size={15} />
            </button>
            <button
              type="button"
              title="Mention file (@)"
              aria-label="Mention file"
              onClick={() => {
                setValue((value && !value.endsWith(' ') ? value + ' ' : value) + '@')
                ref.current?.focus()
              }}
              className="rounded-lg p-1.5 text-muted transition hover:bg-fg/[0.06] hover:text-fg"
            >
              <AtSign size={15} />
            </button>
            <button
              type="button"
              title="Commands (/)"
              aria-label="Slash commands"
              onClick={() => {
                setValue('/')
                ref.current?.focus()
              }}
              className="rounded-lg p-1.5 text-muted transition hover:bg-fg/[0.06] hover:text-fg"
            >
              <Slash size={14} />
            </button>

            <div className="ml-auto" />

            <div ref={modelRef} className="relative mr-1">
              <button
                type="button"
                onClick={() => setModelOpen((v) => !v)}
                className="flex h-8 items-center gap-1.5 rounded-xl border border-line bg-surface/80 px-2.5 text-[12px] font-medium text-fg-soft transition hover:border-line-strong hover:bg-surface hover:text-fg"
              >
                <Sparkles size={12} className="text-accent" />
                <span>{model.short}</span>
                <ChevronDown size={12} className="text-muted" />
              </button>

              {modelOpen && (
                <div
                  className={`float-shadow rise absolute right-0 z-30 w-52 overflow-hidden rounded-xl border border-line-strong bg-elevated p-1 ${
                    centered ? 'top-full mt-1.5' : 'bottom-full mb-1.5'
                  }`}
                >
                  {models.map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      onClick={() => {
                        onSelectModel(m)
                        setModelOpen(false)
                      }}
                      className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left transition hover:bg-fg/[0.06]"
                    >
                      <span className="min-w-0 flex-1 leading-tight">
                        <span className="block text-[12.5px] font-medium text-fg">{m.name}</span>
                        <span className="block text-[11px] text-muted">{m.tag}</span>
                      </span>
                      {m.id === model.id && <Check size={13} className="shrink-0 text-accent" />}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {running ? (
              <button
                onClick={onStop}
                aria-label="Stop run"
                className="grid size-8 place-items-center rounded-xl bg-fg text-bg transition hover:opacity-90"
              >
                <Square size={10} fill="currentColor" />
              </button>
            ) : (
              <button
                onClick={submit}
                disabled={!value.trim()}
                aria-label="Send message"
                className="grid size-8 place-items-center rounded-xl bg-accent text-bg shadow-sm transition hover:brightness-110 disabled:opacity-25 disabled:hover:brightness-100"
              >
                <ArrowUp size={16} strokeWidth={2.2} />
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  )
}
