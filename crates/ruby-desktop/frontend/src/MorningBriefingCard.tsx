import React, { useState } from "react";

export interface AccountCheckStatus {
  account_id: string;
  label: string;
  unread_count: number;
  ok: boolean;
  needs_reconnect: boolean;
  status_line: string;
}

export interface PriorityEntry {
  title: string;
  source_account: string;
  time_str: string;
  kind: string;
}

export interface ScheduleSlot {
  title: string;
  time_range: string;
  source_account: string;
  all_day: boolean;
  has_conflict: boolean;
  tight_gap: boolean;
}

export interface ReplyEntry {
  who: string;
  what: string;
  by_when?: string | null;
  source_account: string;
  time_str: string;
}

export interface DeadlineTaskEntry {
  title: string;
  due_label: string;
  overdue: boolean;
  source_account: string;
}

export interface AlarmSummaryEntry {
  id: string;
  label: string;
  time_str: string;
}

export interface MorningBriefingReport {
  generated_at_utc: string;
  account_statuses: AccountCheckStatus[];
  top_priorities: PriorityEntry[];
  schedule: ScheduleSlot[];
  free_blocks: string[];
  needs_reply: ReplyEntry[];
  deadlines_and_tasks: DeadlineTaskEntry[];
  todays_alarms: AlarmSummaryEntry[];
  other_category_counts: Record<string, number>;
}

interface Props {
  report: MorningBriefingReport | null;
  progressText: string | null;
  onRefresh: () => void;
  onReadAloud: () => void;
}

const Section: React.FC<{ title: string; count?: number; defaultOpen?: boolean; children: React.ReactNode }> = ({
  title,
  count,
  defaultOpen = true,
  children,
}) => {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className="border-t border-line pt-2">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="w-full flex justify-between items-center bg-transparent border-0 py-1 cursor-pointer text-muted text-[10.5px] uppercase tracking-wider font-medium font-mono"
      >
        <span>
          {title} {count !== undefined ? `(${count})` : ""}
        </span>
        <span>{open ? "−" : "+"}</span>
      </button>
      {open && <div className="mt-1.5 flex flex-col gap-1.5">{children}</div>}
    </div>
  );
};

export const MorningBriefingCard: React.FC<Props> = ({ report, progressText, onRefresh, onReadAloud }) => {
  const [running, setRunning] = useState(false);

  const handleRun = async () => {
    setRunning(true);
    try {
      await onRefresh();
    } finally {
      setRunning(false);
    }
  };

  return (
    <div
      data-testid="morning-briefing-card"
      className="bg-elevated border border-line-strong rounded-2xl card-shadow p-4 flex flex-col gap-2.5 text-fg font-sans"
    >
      <div className="flex justify-between items-center flex-wrap gap-2">
        <div>
          <h3 className="font-sans text-lg font-semibold m-0 text-fg">
            Morning Briefing
          </h3>
          {report && (
            <span className="font-mono text-[10px] text-muted">
              Generated {new Date(report.generated_at_utc).toLocaleTimeString()}
            </span>
          )}
        </div>
        <div className="flex gap-1.5">
          <button
            type="button"
            disabled={running}
            onClick={handleRun}
            className="bg-accent text-bg rounded-lg px-3 py-1.5 font-mono text-[11px] font-medium cursor-pointer hover:opacity-90 transition-opacity"
          >
            {running ? "Checking..." : "Run briefing now"}
          </button>
          {report && (
            <button
              type="button"
              onClick={onReadAloud}
              className="border border-line bg-elevated text-fg rounded-lg px-3 py-1.5 font-mono text-[11px] cursor-pointer hover:border-line-strong transition-colors"
            >
              Read my briefing
            </button>
          )}
        </div>
      </div>

      {/* Progress status */}
      {progressText && (
        <div className="rounded-lg border border-line bg-surface px-2.5 py-1.5 font-mono text-[11px] text-muted">
          {progressText}
        </div>
      )}

      {!report ? (
        <p className="m-0 text-xs text-muted">
          No briefing generated yet. Click <strong className="text-fg">Run briefing now</strong> or ask Ruby &ldquo;what do we have today?&rdquo;
        </p>
      ) : (
        <>
          {/* Per-account statuses */}
          {report.account_statuses.length > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {report.account_statuses.map((st) => (
                <span
                  key={st.account_id}
                  className={`rounded-full border px-2.5 py-0.5 font-mono text-[10px] ${
                    st.needs_reconnect
                      ? "bg-del/15 text-del border-del/40"
                      : st.ok
                      ? "bg-add/15 text-add border-add/40"
                      : "bg-warn/15 text-warn border-warn/40"
                  }`}
                >
                  {st.status_line}
                </span>
              ))}
            </div>
          )}

          {/* 1) Top priorities */}
          <Section title="1. Top Priorities" count={report.top_priorities.length}>
            {report.top_priorities.length === 0 ? (
              <span className="text-xs text-muted">No urgent priorities.</span>
            ) : (
              report.top_priorities.map((p, i) => (
                <div key={i} className="text-xs flex justify-between gap-2 text-fg-soft">
                  <span>• {p.title}</span>
                  <span className="font-mono text-[10px] text-muted whitespace-nowrap">
                    {p.source_account} · {p.time_str}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 2) Today's schedule */}
          <Section title="2. Today's Schedule" count={report.schedule.length}>
            {report.schedule.length === 0 ? (
              <span className="text-xs text-muted">Calendar clear today.</span>
            ) : (
              report.schedule.map((s, i) => (
                <div key={i} className="text-xs flex justify-between gap-2 text-fg-soft">
                  <span>
                    <strong className="text-fg">{s.time_range}</strong> — {s.title}
                    {s.has_conflict && <span className="text-del ml-1.5">[CONFLICT]</span>}
                    {s.tight_gap && <span className="text-warn ml-1.5">[TIGHT GAP]</span>}
                  </span>
                  <span className="font-mono text-[10px] text-muted">
                    {s.source_account}
                  </span>
                </div>
              ))
            )}
            {report.free_blocks.length > 0 && (
              <div className="font-mono text-[10px] text-add">
                Free blocks: {report.free_blocks.join(", ")}
              </div>
            )}
          </Section>

          {/* 3) Needs a reply */}
          <Section title="3. Needs a Reply" count={report.needs_reply.length}>
            {report.needs_reply.length === 0 ? (
              <span className="text-xs text-muted">No emails needing a reply.</span>
            ) : (
              report.needs_reply.map((r, i) => (
                <div key={i} className="text-xs flex justify-between gap-2 text-fg-soft">
                  <span>
                    <strong className="text-fg">{r.who}</strong>: {r.what} {r.by_when ? `(by ${r.by_when})` : ""}
                  </span>
                  <span className="font-mono text-[10px] text-muted">
                    {r.source_account} · {r.time_str}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 4) Deadlines & Tasks */}
          <Section title="4. Deadlines & Tasks" count={report.deadlines_and_tasks.length}>
            {report.deadlines_and_tasks.length === 0 ? (
              <span className="text-xs text-muted">No upcoming deadlines or tasks.</span>
            ) : (
              report.deadlines_and_tasks.map((d, i) => (
                <div key={i} className="text-xs flex justify-between gap-2">
                  <span className={d.overdue ? "text-del" : "text-fg-soft"}>
                    {d.overdue ? "[OVERDUE] " : ""}
                    {d.title}
                  </span>
                  <span className="font-mono text-[10px] text-muted">
                    {d.source_account} · {d.due_label}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 5) Alarms set for today */}
          <Section title="5. Alarms Set for Today" count={report.todays_alarms.length}>
            {report.todays_alarms.length === 0 ? (
              <span className="text-xs text-muted">No alarms scheduled for today.</span>
            ) : (
              report.todays_alarms.map((a) => (
                <div key={a.id} className="text-xs flex justify-between text-fg-soft">
                  <span>{a.label}</span>
                  <span className="font-mono text-[10px] text-muted">
                    {a.time_str}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 6) Everything else */}
          <Section title="6. Everything Else" count={Object.values(report.other_category_counts).reduce((a, b) => a + b, 0)} defaultOpen={false}>
            {Object.keys(report.other_category_counts).length === 0 ? (
              <span className="text-xs text-muted">None.</span>
            ) : (
              Object.entries(report.other_category_counts).map(([cat, cnt]) => (
                <div key={cat} className="text-xs flex justify-between text-fg-soft">
                  <span>{cat}</span>
                  <span className="font-mono text-[11px]">{cnt}</span>
                </div>
              ))
            )}
          </Section>
        </>
      )}
    </div>
  );
};
