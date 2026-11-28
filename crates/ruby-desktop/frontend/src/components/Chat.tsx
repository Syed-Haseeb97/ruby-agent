import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { ArrowDown, Play, Sparkles, X } from "lucide-react";
import { ConsoleMarkdown } from "../ConsoleMarkdown";
import { ApprovalCard, FileChip, MemoryChips, TracePill } from "./Blocks";
import HeroScene from "./HeroScene";
import ThinkingIndicator from "./ThinkingIndicator";
import type { ChatMessage, StarterPrompt } from "./types";

export const DEFAULT_STARTER_PROMPTS: StarterPrompt[] = [
  {
    title: "Morning briefing",
    prompt: "/briefing",
  },
  {
    title: "System health check",
    prompt: "/doctor",
  },
  {
    title: "Review my memories",
    prompt: "/memory",
  },
  {
    title: "What can you help with?",
    prompt: "What tools and capabilities do you have available right now?",
  },
];

export interface ChatProps {
  messages: ChatMessage[];
  running: boolean;
  activityLabel?: string | null;
  onApprove: (id: string, ok: boolean) => void;
  onRunSuggestedAction?: (prompt: string, action: string) => void;
  onDismissSuggestedAction?: (messageId: string) => void;
  onPick: (prompt: string) => void;
  onInspectFile?: (file: string) => void;
  heroComposer: ReactNode;
  starterPrompts?: StarterPrompt[];
}

export default function Chat({
  messages,
  running,
  activityLabel,
  onApprove,
  onRunSuggestedAction,
  onDismissSuggestedAction,
  onPick,
  onInspectFile,
  heroComposer,
  starterPrompts = DEFAULT_STARTER_PROMPTS,
}: ChatProps) {
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const [isUserScrolledUp, setIsUserScrolledUp] = useState(false);
  const prevScrollHeightRef = useRef<number>(0);
  const prevFirstIdRef = useRef<string | null>(messages[0]?.id ?? null);

  const handleScroll = () => {
    const el = scrollContainerRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    setIsUserScrolledUp(distanceFromBottom > 48);
  };

  // Preserve scroll position when prepending earlier messages
  useLayoutEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    const firstId = messages[0]?.id ?? null;
    if (
      prevFirstIdRef.current &&
      firstId &&
      prevFirstIdRef.current !== firstId &&
      el.scrollHeight > prevScrollHeightRef.current
    ) {
      const delta = el.scrollHeight - prevScrollHeightRef.current;
      el.scrollTop += delta;
    }
    prevFirstIdRef.current = firstId;
    prevScrollHeightRef.current = el.scrollHeight;
  }, [messages]);

  // Stick to bottom on new messages unless user scrolled up
  useEffect(() => {
    if (!isUserScrolledUp) {
      if (typeof endRef.current?.scrollIntoView === "function") {
        endRef.current.scrollIntoView({ behavior: "smooth", block: "end" });
      } else if (scrollContainerRef.current) {
        scrollContainerRef.current.scrollTop = scrollContainerRef.current.scrollHeight;
      }
    }
  }, [messages, running, isUserScrolledUp]);

  const jumpToLatest = () => {
    setIsUserScrolledUp(false);
    if (typeof endRef.current?.scrollIntoView === "function") {
      endRef.current.scrollIntoView({ behavior: "smooth", block: "end" });
    } else if (scrollContainerRef.current) {
      scrollContainerRef.current.scrollTop = scrollContainerRef.current.scrollHeight;
    }
  };

  if (!messages.length) {
    return (
      <div className="relative flex flex-1 flex-col items-center justify-center overflow-hidden px-6 pb-14">
        <HeroScene paused={false} />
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
            {starterPrompts.slice(0, 4).map((s) => (
              <button
                key={s.title}
                type="button"
                onClick={() => onPick(s.prompt)}
                className="rounded-full border border-line bg-surface/85 px-3.5 py-1.5 text-[12.5px] text-fg-soft backdrop-blur-sm transition hover:border-line-strong hover:bg-elevated hover:text-fg"
              >
                {s.title}
              </button>
            ))}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div
        ref={scrollContainerRef}
        onScroll={handleScroll}
        className="flex-1 overflow-y-auto"
      >
        <div className="mx-auto max-w-[660px] space-y-8 px-6 pt-8 pb-10">
          {messages.map((m, mi) => {
            const isLast = mi === messages.length - 1;
            const isStreaming = running && isLast && m.role === "assistant";

            if (m.role === "user") {
              return (
                <div key={m.id} className="rise flex justify-end">
                  <div className="max-w-[85%] rounded-2xl border border-line bg-elevated px-4 py-2.5 text-[14px] leading-relaxed text-fg whitespace-pre-wrap">
                    {m.text}
                  </div>
                </div>
              );
            }

            const hasActivity = Boolean(m.traces && m.traces.length > 0);
            const showThinking =
              isStreaming && !m.text && !hasActivity && (!m.approvals || m.approvals.length === 0);

            return (
              <div key={m.id} className="rise space-y-3">
                {showThinking ? (
                  <ThinkingIndicator activityLabel={activityLabel} />
                ) : (
                  <>
                    {hasActivity && m.traces && <TracePill traces={m.traces} />}

                    {m.approvals?.map((ap) => (
                      <ApprovalCard key={ap.id} approval={ap} onApprove={onApprove} />
                    ))}

                    {m.text && (
                      <div
                        className={`text-[14.5px] leading-[1.68] text-fg ${
                          isStreaming ? "caret" : ""
                        }`}
                      >
                        <ConsoleMarkdown content={m.text} />
                      </div>
                    )}

                    {m.suggestedAction && (
                      <div className="rise inline-flex items-center gap-2 rounded-xl border border-accent/30 bg-accent/[0.07] px-3 py-2 text-[12px]">
                        <span className="text-fg-soft">
                          Suggested action:{" "}
                          <code className="font-mono text-fg">{m.suggestedAction}</code>
                        </span>
                        {onRunSuggestedAction && (
                          <button
                            type="button"
                            onClick={() =>
                              onRunSuggestedAction(m.text, m.suggestedAction!)
                            }
                            className="inline-flex items-center gap-1 rounded-lg bg-accent px-2.5 py-1 text-[11.5px] font-medium text-bg transition hover:brightness-110"
                          >
                            <Play size={11} /> Run
                          </button>
                        )}
                        {onDismissSuggestedAction && (
                          <button
                            type="button"
                            aria-label="Dismiss suggestion"
                            onClick={() => onDismissSuggestedAction(m.id)}
                            className="rounded-md p-1 text-muted transition hover:text-fg"
                          >
                            <X size={12} />
                          </button>
                        )}
                      </div>
                    )}

                    {m.diffs && m.diffs.length > 0 && (
                      <div className="rise flex flex-wrap gap-2 pt-0.5">
                        {m.diffs.map((d) => (
                          <FileChip
                            key={d.file}
                            file={d.file}
                            add={d.add}
                            del={d.del}
                            onInspect={onInspectFile}
                          />
                        ))}
                      </div>
                    )}

                    {m.memoriesUsed && m.memoriesUsed.length > 0 && (
                      <MemoryChips memories={m.memoriesUsed} />
                    )}

                    {(m.emotion || m.servedBackend) && (
                      <div className="flex items-center gap-2 font-mono text-[10.5px] text-muted/75">
                        {m.emotion && <span>{m.emotion}</span>}
                        {m.emotion && m.servedBackend && <span>·</span>}
                        {m.servedBackend && <span>{m.servedBackend}</span>}
                      </div>
                    )}
                  </>
                )}
              </div>
            );
          })}
          {running && messages[messages.length - 1]?.role !== "assistant" && (
            <div className="rise py-1">
              <ThinkingIndicator activityLabel={activityLabel} />
            </div>
          )}
          <div ref={endRef} />
        </div>
      </div>

      {isUserScrolledUp && (
        <button
          type="button"
          onClick={jumpToLatest}
          className="float-shadow rise absolute bottom-4 left-1/2 z-20 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-line-strong bg-elevated px-3.5 py-1.5 text-[12px] font-medium text-fg transition hover:border-accent/50"
        >
          <ArrowDown size={13} className="text-accent" />
          <span>Jump to latest</span>
        </button>
      )}
    </div>
  );
}
