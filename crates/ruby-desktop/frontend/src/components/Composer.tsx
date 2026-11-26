import { useEffect, useRef, useState } from "react";
import {
  ArrowUp,
  Check,
  ChevronDown,
  Lock,
  Slash,
  Sparkles,
  Square,
  Unlock,
  Volume2,
} from "lucide-react";
import type { ProviderOption } from "./types";

export interface SlashCommand {
  name: string;
  hint: string;
}

export const RUBY_SLASH_COMMANDS: SlashCommand[] = [
  { name: "/yes", hint: "Confirm pending action" },
  { name: "/private", hint: "Toggle private chat mode" },
  { name: "/memory", hint: "Open memory panel" },
  { name: "/doctor", hint: "Run system diagnostics" },
  { name: "/settings", hint: "Open system settings" },
  { name: "/briefing", hint: "Open morning briefing" },
  { name: "/alarms", hint: "View alarms & reminders" },
  { name: "/voice", hint: "Open voice & audio controls" },
];

export interface ComposerProps {
  running: boolean;
  onSend: (text: string) => void;
  onStop: () => void;
  value: string;
  setValue: (text: string) => void;
  providers: ProviderOption[];
  activeProviderId: string;
  onSelectProvider: (providerId: string) => void;
  privateMode: boolean;
  onTogglePrivate: () => void;
  ttsEngine: string;
  ttsEngines: string[];
  onSelectTts: (engine: string) => void;
  centered?: boolean;
}

export default function Composer({
  running,
  onSend,
  onStop,
  value,
  setValue,
  providers,
  activeProviderId,
  onSelectProvider,
  privateMode,
  onTogglePrivate,
  ttsEngine,
  ttsEngines,
  onSelectTts,
  centered = false,
}: ComposerProps) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const modelRef = useRef<HTMLDivElement>(null);
  const ttsRef = useRef<HTMLDivElement>(null);

  const [sel, setSel] = useState(0);
  const [dismissed, setDismissed] = useState(false);
  const [modelOpen, setModelOpen] = useState(false);
  const [ttsOpen, setTtsOpen] = useState(false);

  const word = value.split(/\s/).pop() ?? "";
  const isSlash = word.startsWith("/") && value.trim() === word;
  const menu = dismissed
    ? []
    : isSlash
      ? RUBY_SLASH_COMMANDS.filter((c) => c.name.startsWith(word.toLowerCase()))
      : [];

  useEffect(() => {
    setDismissed(false);
  }, [value]);

  useEffect(() => {
    if (!modelOpen && !ttsOpen) return;
    const onDoc = (e: MouseEvent) => {
      if (modelRef.current && !modelRef.current.contains(e.target as Node)) {
        setModelOpen(false);
      }
      if (ttsRef.current && !ttsRef.current.contains(e.target as Node)) {
        setTtsOpen(false);
      }
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [modelOpen, ttsOpen]);

  // Auto-grow textarea up to 6 lines (~156px)
  useEffect(() => {
    if (!ref.current) return;
    ref.current.style.height = "auto";
    ref.current.style.height = Math.min(ref.current.scrollHeight, 156) + "px";
  }, [value]);

  const pick = (cmd: string) => {
    setValue(cmd);
    setSel(0);
    setDismissed(true);
    ref.current?.focus();
  };

  const submit = () => {
    if (!value.trim() || running) return;
    onSend(value.trim());
    setValue("");
  };

  const activeProvider =
    providers.find((p) => p.id === activeProviderId) ?? providers[0] ?? null;

  return (
    <div
      className={
        centered
          ? "relative w-full"
          : "relative shrink-0 bg-gradient-to-t from-bg via-bg/95 to-transparent px-6 pt-3 pb-5"
      }
    >
      <div className={centered ? "relative" : "relative mx-auto max-w-[660px]"}>
        {menu.length > 0 && (
          <div className="float-shadow rise absolute bottom-full z-30 mb-2 w-full overflow-hidden rounded-xl border border-line-strong bg-elevated p-1.5">
            {menu.map((m, i) => (
              <button
                key={m.name}
                type="button"
                onMouseEnter={() => setSel(i)}
                onClick={() => pick(m.name)}
                className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition ${
                  i === sel % menu.length ? "bg-fg/[0.08] text-fg" : "text-fg-soft"
                }`}
              >
                <span className="grid size-5 shrink-0 place-items-center rounded-md border border-line bg-surface text-muted">
                  <Slash size={11} />
                </span>
                <span className="font-mono font-medium">{m.name}</span>
                <span className="truncate text-[12px] text-muted">{m.hint}</span>
              </button>
            ))}
          </div>
        )}

        <div
          className={`float-shadow rounded-2xl border bg-elevated transition ${
            running
              ? "border-accent/45 ring-1 ring-accent/20"
              : "border-line-strong focus-within:border-accent/50"
          }`}
        >
          <textarea
            ref={ref}
            rows={centered ? 2 : 1}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={(e) => {
              if (menu.length) {
                if (e.key === "Escape") {
                  e.preventDefault();
                  setDismissed(true);
                  return;
                }
                if (e.key === "ArrowDown") {
                  e.preventDefault();
                  setSel(sel + 1);
                  return;
                }
                if (e.key === "ArrowUp") {
                  e.preventDefault();
                  setSel(sel + menu.length - 1);
                  return;
                }
                if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
                  e.preventDefault();
                  pick(menu[sel % menu.length].name);
                  return;
                }
              }
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                submit();
              }
            }}
            placeholder={privateMode ? "Private chat (not saved)…" : "Ask anything…"}
            className="max-h-[156px] w-full resize-none bg-transparent px-4 pt-3.5 pb-1.5 text-[14px] leading-relaxed text-fg outline-none placeholder:text-muted/80"
          />

          <div className="flex items-center gap-1 px-2.5 pb-2.5 pt-1">
            {/* Slash commands button */}
            <button
              type="button"
              title="Commands (/)"
              aria-label="Slash commands"
              onClick={() => {
                setValue("/");
                ref.current?.focus();
              }}
              className="rounded-lg p-1.5 text-muted transition hover:bg-fg/[0.06] hover:text-fg"
            >
              <Slash size={14} />
            </button>

            {/* Private-chat lock toggle */}
            <button
              type="button"
              onClick={onTogglePrivate}
              title={privateMode ? "Private chat enabled" : "Enable private chat"}
              aria-label="Toggle private chat"
              aria-pressed={privateMode}
              className={`rounded-lg p-1.5 transition ${
                privateMode
                  ? "bg-accent/15 text-accent"
                  : "text-muted hover:bg-fg/[0.06] hover:text-fg"
              }`}
            >
              {privateMode ? <Lock size={14} /> : <Unlock size={14} />}
            </button>

            <div className="ml-auto" />

            {/* TTS engine selector */}
            <div ref={ttsRef} className="relative mr-1">
              <button
                type="button"
                onClick={() => setTtsOpen((v) => !v)}
                aria-label="Select TTS engine"
                className="flex h-8 items-center gap-1.5 rounded-xl border border-line bg-surface/80 px-2.5 text-[11.5px] font-medium text-fg-soft transition hover:border-line-strong hover:bg-surface hover:text-fg"
              >
                <Volume2 size={12} className="text-muted" />
                <span>{ttsEngine}</span>
                <ChevronDown size={11} className="text-muted" />
              </button>

              {ttsOpen && (
                <div
                  className={`float-shadow rise absolute right-0 z-30 w-40 overflow-hidden rounded-xl border border-line-strong bg-elevated p-1 ${
                    centered ? "top-full mt-1.5" : "bottom-full mb-1.5"
                  }`}
                >
                  {ttsEngines.map((eng) => (
                    <button
                      key={eng}
                      type="button"
                      onClick={() => {
                        onSelectTts(eng);
                        setTtsOpen(false);
                      }}
                      className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] text-fg transition hover:bg-fg/[0.06]"
                    >
                      <span className="min-w-0 flex-1 truncate">{eng}</span>
                      {eng === ttsEngine && <Check size={12} className="shrink-0 text-accent" />}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {/* Model pill with provider chain dropdown */}
            {activeProvider && (
              <div ref={modelRef} className="relative mr-1">
                <button
                  type="button"
                  onClick={() => setModelOpen((v) => !v)}
                  aria-label="Select model provider"
                  className="flex h-8 items-center gap-1.5 rounded-xl border border-line bg-surface/80 px-2.5 text-[12px] font-medium text-fg-soft transition hover:border-line-strong hover:bg-surface hover:text-fg"
                >
                  <Sparkles size={12} className="text-accent" />
                  <span className="max-w-[140px] truncate">{activeProvider.model}</span>
                  <ChevronDown size={12} className="text-muted" />
                </button>

                {modelOpen && (
                  <div
                    className={`float-shadow rise absolute right-0 z-30 w-60 overflow-hidden rounded-xl border border-line-strong bg-elevated p-1 ${
                      centered ? "top-full mt-1.5" : "bottom-full mb-1.5"
                    }`}
                  >
                    {providers.map((p) => (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => {
                          onSelectProvider(p.id);
                          setModelOpen(false);
                        }}
                        className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left transition hover:bg-fg/[0.06]"
                      >
                        <span className="min-w-0 flex-1 leading-tight">
                          <span className="block truncate text-[12.5px] font-medium text-fg">
                            {p.model}
                          </span>
                          <span className="block truncate font-mono text-[10.5px] text-muted">
                            {p.name}
                          </span>
                        </span>
                        {p.id === activeProvider.id && (
                          <Check size={13} className="shrink-0 text-accent" />
                        )}
                      </button>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* Stop / Send button */}
            {running ? (
              <button
                type="button"
                onClick={onStop}
                aria-label="Stop run"
                className="grid size-8 place-items-center rounded-xl bg-fg text-bg transition hover:opacity-90"
              >
                <Square size={10} fill="currentColor" />
              </button>
            ) : (
              <button
                type="button"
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
  );
}
