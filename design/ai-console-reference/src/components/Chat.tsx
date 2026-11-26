import { useEffect, useRef, type ReactNode } from 'react'
import { Sparkles } from 'lucide-react'
import { starterPrompts, type Message } from '../data/mock'
import { AssistantTurn, RichText } from './Blocks'
import HeroScene from './HeroScene'

export default function Chat({
  messages,
  running,
  onApprove,
  onPick,
  onInspectFile,
  heroComposer,
}: {
  messages: Message[]
  running: boolean
  onApprove: (ok: boolean) => void
  onPick: (s: string) => void
  onInspectFile: (file: string) => void
  heroComposer: ReactNode
}) {
  const end = useRef<HTMLDivElement>(null)

  useEffect(() => {
    end.current?.scrollIntoView({ behavior: 'smooth', block: 'end' })
  }, [messages])

  if (!messages.length)
    return (
      <div className="relative flex flex-1 flex-col items-center justify-center overflow-hidden px-6 pb-14">
        <HeroScene />
        <div className="relative z-10 w-full max-w-[640px]">
          <div className="mb-7 text-center">
            <div className="card-shadow mx-auto mb-4 grid size-10 place-items-center rounded-2xl border border-line-strong bg-elevated text-accent">
              <Sparkles size={18} />
            </div>
            <h2 className="text-[24px] font-medium tracking-tight text-fg">
              Ready when you are.
            </h2>
          </div>

          {heroComposer}

          <div className="mt-4 flex flex-wrap justify-center gap-2">
            {starterPrompts.map((s) => (
              <button
                key={s.title}
                onClick={() => onPick(s.prompt)}
                className="rounded-full border border-line bg-surface/85 px-3.5 py-1.5 text-[12.5px] text-fg-soft backdrop-blur-sm transition hover:border-line-strong hover:bg-elevated hover:text-fg"
              >
                {s.title}
              </button>
            ))}
          </div>
        </div>
      </div>
    )

  return (
    <div className="flex-1 overflow-y-auto">
      <div className="mx-auto max-w-[660px] space-y-8 px-6 pt-8 pb-10">
        {messages.map((m, mi) =>
          m.role === 'user' ? (
            <div key={m.id} className="rise flex justify-end">
              <div className="max-w-[85%] rounded-2xl border border-line bg-elevated px-4 py-2.5 text-[14px] leading-relaxed text-fg">
                {m.blocks[0]?.type === 'text' && <RichText text={m.blocks[0].text} />}
              </div>
            </div>
          ) : (
            <div key={m.id} className="rise">
              {running && mi === messages.length - 1 && m.blocks.length === 0 ? (
                <div className="shimmer text-[13px]">Thinking…</div>
              ) : (
                <AssistantTurn
                  blocks={m.blocks}
                  streaming={running && mi === messages.length - 1}
                  onApprove={onApprove}
                  onInspectFile={onInspectFile}
                />
              )}
            </div>
          ),
        )}
        <div ref={end} />
      </div>
    </div>
  )
}
