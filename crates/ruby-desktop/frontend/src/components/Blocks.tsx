import { Fragment, useState } from "react";
import {
  Activity,
  ArrowUpRight,
  Brain,
  Check,
  ChevronRight,
  Circle,
  FileCode2,
  Loader2,
  RotateCcw,
  Sparkles,
  SquareTerminal,
  X,
} from "lucide-react";
import ThinkingIndicator from "./ThinkingIndicator";
import type {
  ApprovalData,
  DiffData,
  MemoryChipItem,
  TraceItemData,
} from "./types";

export function RichText({ text }: { text: string }) {
  const tokens = text.split(/(`[^`]+`|\*\*[^*]+\*\*|@[\w./-]+)/g);
  return (
    <>
      {tokens.map((tok, i) => {
        if (tok.startsWith("`") && tok.endsWith("`")) {
          return (
            <code
              key={i}
              className="mx-0.5 rounded-md border border-line bg-fg/[0.045] px-1.5 py-0.5 font-mono text-[12.5px] text-fg"
            >
              {tok.slice(1, -1)}
            </code>
          );
        }
        if (tok.startsWith("**") && tok.endsWith("**")) {
          return (
            <strong key={i} className="font-semibold text-fg">
              {tok.slice(2, -2)}
            </strong>
          );
        }
        if (tok.startsWith("@") && tok.length > 2) {
          return (
            <span
              key={i}
              className="inline-flex items-center rounded-md border border-accent/25 bg-accent/10 px-1.5 py-0.5 font-mono text-[12px] text-accent"
            >
              {tok}
            </span>
          );
        }
        return <Fragment key={i}>{tok}</Fragment>;
      })}
    </>
  );
}

export function TracePill({
  traces,
  durationLabel,
}: {
  traces: TraceItemData[];
  durationLabel?: string;
}) {
  const [open, setOpen] = useState(false);

  if (traces.length === 0) return null;

  const activeTrace = [...traces].reverse().find((t) => t.state === "running");
  const stepCount = traces.filter((t) => t.kind === "tool" || t.kind === "terminal").length;

  const summaryLabel = activeTrace
    ? activeTrace.kind === "thinking"
      ? "Thinking…"
      : `${activeTrace.title}${activeTrace.detail ? ` ${activeTrace.detail}` : ""}…`
    : `${stepCount || traces.length} ${(stepCount || traces.length) === 1 ? "step" : "steps"}${
        durationLabel ? ` · ${durationLabel}` : ""
      }`;

  return (
    <div className="rise">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="inline-flex items-center gap-2 rounded-full border border-line bg-surface/90 px-3 py-1 text-[12px] text-muted transition hover:border-line-strong hover:text-fg"
      >
        {activeTrace ? (
          <ThinkingIndicator
            compact
            activityLabel={
              activeTrace.kind === "thinking"
                ? undefined
                : `${activeTrace.title}${activeTrace.detail ? ` ${activeTrace.detail}` : ""}…`
            }
          />
        ) : (
          <>
            <Sparkles size={12} className="text-accent" />
            <span>{summaryLabel}</span>
          </>
        )}
        <ChevronRight
          size={12}
          className={`transition-transform ${open ? "rotate-90" : ""}`}
        />
      </button>

      {open && (
        <div className="mt-2.5 ml-2 space-y-2 border-l border-line pl-3.5">
          {traces.map((t) => (
            <TraceRow key={t.id} item={t} />
          ))}
        </div>
      )}
    </div>
  );
}

function TraceRow({ item }: { item: TraceItemData }) {
  if (item.kind === "thinking") {
    return (
      <div className="flex items-start gap-2 text-[12px] leading-relaxed text-muted">
        <Brain size={12} className="mt-1 shrink-0 text-accent-2" />
        <span>{item.detail || item.title}</span>
      </div>
    );
  }
  if (item.kind === "checklist" && item.items) {
    return (
      <ul className="space-y-1 text-[12px]">
        {item.items.map((sub) => (
          <li key={sub.label} className="flex items-center gap-2 text-muted">
            {sub.state === "done" ? (
              <Check size={11} className="text-add" />
            ) : sub.state === "doing" ? (
              <Loader2 size={11} className="animate-spin text-accent" />
            ) : (
              <Circle size={10} className="opacity-40" />
            )}
            <span className={sub.state === "doing" ? "text-fg" : ""}>{sub.label}</span>
          </li>
        ))}
      </ul>
    );
  }
  if (item.kind === "terminal") {
    return (
      <div className="flex items-center gap-2 font-mono text-[11.5px] text-add">
        <SquareTerminal size={12} className="shrink-0 text-muted" />
        <span className="truncate">
          {item.lines?.[item.lines.length - 1] ?? item.detail ?? item.title}
        </span>
      </div>
    );
  }
  return (
    <div className="flex items-center gap-2 text-[12px] text-muted">
      <Activity size={12} className="shrink-0 text-accent" />
      <span className="font-medium text-fg-soft">{item.title}</span>
      {item.detail && <code className="truncate font-mono text-[11.5px]">{item.detail}</code>}
      {item.meta && <span className="ml-auto font-mono text-[11px] opacity-70">{item.meta}</span>}
    </div>
  );
}

export function ApprovalCard({
  approval,
  onApprove,
}: {
  approval: ApprovalData;
  onApprove: (id: string, ok: boolean) => void;
}) {
  return (
    <div className="card-shadow rise flex flex-wrap items-center gap-3 rounded-xl border border-accent/35 bg-accent/[0.06] px-3.5 py-2.5">
      <div className="min-w-0 flex-1">
        <code className="block truncate font-mono text-[12.5px] text-fg">
          <span className="mr-1.5 text-accent">$</span>
          {approval.command}
        </code>
        {approval.description && (
          <div className="mt-0.5 text-[11.5px] text-muted">{approval.description}</div>
        )}
      </div>
      {approval.state === "pending" ? (
        <div className="flex items-center gap-1.5 text-[12px]">
          <button
            type="button"
            onClick={() => onApprove(approval.id, true)}
            className="rounded-lg bg-accent px-3 py-1 font-medium text-bg transition hover:brightness-110"
          >
            Allow
          </button>
          <button
            type="button"
            onClick={() => onApprove(approval.id, false)}
            className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-muted transition hover:text-fg"
          >
            Deny
          </button>
        </div>
      ) : (
        <span
          className={`text-[11.5px] font-medium ${
            approval.state === "allowed" ? "text-add" : "text-del"
          }`}
        >
          {approval.state === "allowed" ? "Allowed" : "Denied"}
        </span>
      )}
    </div>
  );
}

export function FileChip({
  file,
  add,
  del,
  onInspect,
}: {
  file: string;
  add?: number;
  del?: number;
  onInspect?: (file: string) => void;
}) {
  const shortName = file.split(/[\\/]/).pop() || file;
  return (
    <button
      type="button"
      onClick={() => onInspect?.(file)}
      className="group inline-flex items-center gap-2 rounded-xl border border-line bg-surface px-3 py-1.5 text-[12px] transition hover:border-accent/45 hover:bg-elevated"
    >
      <FileCode2 size={13} className="text-accent" />
      <span className="font-mono text-fg">{shortName}</span>
      {typeof add === "number" && <span className="font-mono text-[11px] text-add">+{add}</span>}
      {typeof del === "number" && <span className="font-mono text-[11px] text-del">-{del}</span>}
      <ArrowUpRight
        size={12}
        className="text-muted transition group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-fg"
      />
    </button>
  );
}

export function DiffCard({
  diff,
  expanded,
  onToggle,
  onDecide,
}: {
  diff: DiffData;
  expanded: boolean;
  onToggle: () => void;
  onDecide?: (file: string, decision: "accepted" | "reverted") => void;
}) {
  return (
    <div className="rise overflow-hidden rounded-xl border border-line bg-surface">
      <button
        type="button"
        onClick={onToggle}
        className="flex w-full items-center gap-2 px-3 py-2.5 text-left transition hover:bg-fg/[0.03]"
      >
        <ChevronRight
          size={13}
          className={`shrink-0 text-muted transition-transform ${expanded ? "rotate-90" : ""}`}
        />
        <span className="min-w-0 flex-1 truncate font-mono text-[12px] font-medium text-fg">
          {diff.file}
        </span>
        <span className="shrink-0 font-mono text-[11px] text-add">+{diff.add}</span>
        <span className="shrink-0 font-mono text-[11px] text-del">-{diff.del}</span>
      </button>

      {expanded && (
        <>
          <pre className="max-h-60 overflow-auto border-t border-line bg-bg/75 py-1.5 font-mono text-[11px] leading-[1.6]">
            {diff.lines.map((l, i) => (
              <div
                key={i}
                className={`flex px-2.5 ${
                  l.t === "+"
                    ? "bg-add/[0.1] text-add"
                    : l.t === "-"
                      ? "bg-del/[0.1] text-del"
                      : "text-muted"
                }`}
              >
                <span className="w-6 shrink-0 select-none pr-1.5 text-right text-[10px] text-muted/45">
                  {l.newN ?? l.oldN ?? ""}
                </span>
                <span className="w-3.5 shrink-0 select-none opacity-80">{l.t}</span>
                <span className={l.t === " " ? "text-fg-soft/75" : ""}>{l.s || " "}</span>
              </div>
            ))}
          </pre>
          {onDecide && (
            <div className="flex items-center gap-1.5 border-t border-line bg-elevated/40 px-2.5 py-1.5 text-[11px]">
              <button
                type="button"
                onClick={() => onDecide(diff.file, "accepted")}
                className={`inline-flex items-center gap-1 rounded-md px-2 py-1 font-medium transition ${
                  diff.decision === "accepted"
                    ? "bg-add/20 text-add"
                    : "text-muted hover:bg-add/12 hover:text-add"
                }`}
              >
                <Check size={11} /> Accept
              </button>
              <button
                type="button"
                onClick={() => onDecide(diff.file, "reverted")}
                className={`inline-flex items-center gap-1 rounded-md px-2 py-1 font-medium transition ${
                  diff.decision === "reverted"
                    ? "bg-del/20 text-del"
                    : "text-muted hover:bg-del/12 hover:text-del"
                }`}
              >
                <RotateCcw size={11} /> Revert
              </button>
            </div>
          )}
        </>
      )}
    </div>
  );
}

export function ActivityCard({
  title,
  status,
  subtitle,
  active = false,
  details,
  onLogs,
  onCancel,
}: {
  title: string;
  status: string;
  subtitle?: string;
  active?: boolean;
  details?: string;
  onLogs?: () => void;
  onCancel?: () => void;
}) {
  const [expanded, setExpanded] = useState(false);

  return (
    <div className="rise overflow-hidden rounded-xl border border-line bg-surface">
      <div className="flex items-center gap-2 px-3 py-2.5">
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="flex min-w-0 flex-1 items-center gap-2 text-left"
        >
          <ChevronRight
            size={13}
            className={`shrink-0 text-muted transition-transform ${expanded ? "rotate-90" : ""}`}
          />
          {active ? (
            <Loader2 size={12} className="shrink-0 animate-spin text-accent" />
          ) : (
            <Activity size={12} className="shrink-0 text-muted" />
          )}
          <span className="min-w-0 flex-1 truncate text-[12px] font-medium text-fg">{title}</span>
        </button>
        <span
          className={`shrink-0 rounded-full px-2 py-0.5 font-mono text-[10px] ${
            active
              ? "bg-accent/15 text-accent"
              : status === "failed" || status === "error"
                ? "bg-del/15 text-del"
                : "bg-add/15 text-add"
          }`}
        >
          {status}
        </span>
        {onLogs && (
          <button
            type="button"
            onClick={onLogs}
            className="shrink-0 rounded-md border border-line bg-elevated px-2 py-0.5 text-[10.5px] font-medium text-fg transition hover:bg-hover"
          >
            Logs
          </button>
        )}
        {active && onCancel && (
          <button
            type="button"
            onClick={onCancel}
            title="Cancel"
            aria-label={`Cancel ${title}`}
            className="rounded-md p-1 text-muted transition hover:bg-del/15 hover:text-del"
          >
            <X size={12} />
          </button>
        )}
      </div>
      {subtitle && (
        <div className="border-t border-line/60 px-3 py-1.5 font-mono text-[11px] text-muted">
          {subtitle}
        </div>
      )}
      {expanded && details && (
        <pre className="max-h-40 overflow-auto border-t border-line bg-bg/70 p-2.5 font-mono text-[11px] leading-relaxed text-fg-soft whitespace-pre-wrap">
          {details}
        </pre>
      )}
    </div>
  );
}

export function MemoryChips({ memories }: { memories: MemoryChipItem[] }) {
  if (!memories || memories.length === 0) return null;
  return (
    <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
      {memories.map((mem) => (
        <span
          key={mem.id}
          title={mem.detail || mem.label}
          className="inline-flex items-center rounded-md border border-accent/25 bg-accent/10 px-1.5 py-0.5 font-mono text-[11.5px] text-accent"
        >
          @{mem.label}
        </span>
      ))}
    </div>
  );
}
