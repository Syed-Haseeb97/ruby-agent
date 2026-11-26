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
    <div style={{ borderTop: "1px solid var(--border-hairline)", paddingTop: "0.5rem" }}>
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        style={{
          width: "100%",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          background: "none",
          border: "none",
          padding: "0.2rem 0",
          cursor: "pointer",
          fontFamily: "var(--font-mono)",
          fontSize: "11px",
          fontWeight: 600,
          textTransform: "uppercase",
          color: "var(--text-primary)",
        }}
      >
        <span>
          {title} {count !== undefined ? `(${count})` : ""}
        </span>
        <span>{open ? "−" : "+"}</span>
      </button>
      {open && <div style={{ marginTop: "0.35rem", display: "flex", flexDirection: "column", gap: "0.35rem" }}>{children}</div>}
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
      style={{
        backgroundColor: "var(--bg-surface)",
        border: "1px solid var(--border-hairline)",
        borderRadius: "1rem",
        padding: "1rem",
        display: "flex",
        flexDirection: "column",
        gap: "0.625rem",
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: "0.5rem" }}>
        <div>
          <h3 style={{ fontFamily: "var(--font-display)", fontSize: "1.25rem", margin: 0, fontWeight: 400, color: "var(--text-primary)" }}>
            Morning Briefing
          </h3>
          {report && (
            <span style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--text-muted)" }}>
              Generated {new Date(report.generated_at_utc).toLocaleTimeString()}
            </span>
          )}
        </div>
        <div style={{ display: "flex", gap: "0.375rem" }}>
          <button
            type="button"
            disabled={running}
            onClick={handleRun}
            style={{
              borderRadius: "9999px",
              border: "none",
              backgroundColor: "var(--bg-ink)",
              color: "var(--text-on-ink)",
              padding: "0.25rem 0.75rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            {running ? "Checking..." : "Run briefing now"}
          </button>
          {report && (
            <button
              type="button"
              onClick={onReadAloud}
              style={{
                borderRadius: "9999px",
                border: "1px solid var(--border-hairline)",
                backgroundColor: "var(--bg-surface)",
                color: "var(--text-primary)",
                padding: "0.25rem 0.75rem",
                fontFamily: "var(--font-mono)",
                fontSize: "11px",
                cursor: "pointer",
              }}
            >
              Read my briefing
            </button>
          )}
        </div>
      </div>

      {/* Static progress bar (no pulsing/blinking) */}
      {progressText && (
        <div
          style={{
            borderRadius: "0.5rem",
            border: "1px solid var(--border-hairline)",
            backgroundColor: "var(--bg-canvas)",
            padding: "0.35rem 0.625rem",
            fontFamily: "var(--font-mono)",
            fontSize: "11px",
            color: "var(--text-muted)",
          }}
        >
          {progressText}
        </div>
      )}

      {!report ? (
        <p style={{ margin: 0, fontSize: "12px", color: "var(--text-muted)" }}>
          No briefing generated yet. Click <strong>Run briefing now</strong> or ask Ruby &ldquo;what do we have today?&rdquo;
        </p>
      ) : (
        <>
          {/* Per-account statuses */}
          {report.account_statuses.length > 0 && (
            <div style={{ display: "flex", flexWrap: "wrap", gap: "0.375rem" }}>
              {report.account_statuses.map((st) => (
                <span
                  key={st.account_id}
                  style={{
                    borderRadius: "9999px",
                    border: "1px solid var(--border-hairline)",
                    backgroundColor: st.needs_reconnect ? "var(--accent-risk-bg)" : st.ok ? "var(--accent-safe-bg)" : "var(--accent-warn-bg)",
                    color: st.needs_reconnect ? "var(--accent-risk)" : st.ok ? "var(--accent-safe)" : "var(--accent-warn)",
                    padding: "0.15rem 0.6rem",
                    fontFamily: "var(--font-mono)",
                    fontSize: "10px",
                  }}
                >
                  {st.status_line}
                </span>
              ))}
            </div>
          )}

          {/* 1) Top priorities */}
          <Section title="1. Top Priorities" count={report.top_priorities.length}>
            {report.top_priorities.length === 0 ? (
              <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>No urgent priorities.</span>
            ) : (
              report.top_priorities.map((p, i) => (
                <div key={i} style={{ fontSize: "12px", display: "flex", justifyContent: "space-between", gap: "0.5rem" }}>
                  <span>• {p.title}</span>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--text-muted)", whiteSpace: "nowrap" }}>
                    {p.source_account} · {p.time_str}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 2) Today's schedule */}
          <Section title="2. Today's Schedule" count={report.schedule.length}>
            {report.schedule.length === 0 ? (
              <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>Calendar clear today.</span>
            ) : (
              report.schedule.map((s, i) => (
                <div key={i} style={{ fontSize: "12px", display: "flex", justifyContent: "space-between", gap: "0.5rem" }}>
                  <span>
                    <strong>{s.time_range}</strong> — {s.title}
                    {s.has_conflict && <span style={{ color: "var(--accent-risk)", marginLeft: 6 }}>[CONFLICT]</span>}
                    {s.tight_gap && <span style={{ color: "var(--accent-warn)", marginLeft: 6 }}>[TIGHT GAP]</span>}
                  </span>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--text-muted)" }}>
                    {s.source_account}
                  </span>
                </div>
              ))
            )}
            {report.free_blocks.length > 0 && (
              <div style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--accent-safe)" }}>
                Free blocks: {report.free_blocks.join(", ")}
              </div>
            )}
          </Section>

          {/* 3) Needs a reply */}
          <Section title="3. Needs a Reply" count={report.needs_reply.length}>
            {report.needs_reply.length === 0 ? (
              <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>No emails needing a reply.</span>
            ) : (
              report.needs_reply.map((r, i) => (
                <div key={i} style={{ fontSize: "12px", display: "flex", justifyContent: "space-between", gap: "0.5rem" }}>
                  <span>
                    <strong>{r.who}</strong>: {r.what} {r.by_when ? `(by ${r.by_when})` : ""}
                  </span>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--text-muted)" }}>
                    {r.source_account} · {r.time_str}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 4) Deadlines & Tasks */}
          <Section title="4. Deadlines & Tasks" count={report.deadlines_and_tasks.length}>
            {report.deadlines_and_tasks.length === 0 ? (
              <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>No upcoming deadlines or tasks.</span>
            ) : (
              report.deadlines_and_tasks.map((d, i) => (
                <div key={i} style={{ fontSize: "12px", display: "flex", justifyContent: "space-between", gap: "0.5rem" }}>
                  <span style={{ color: d.overdue ? "var(--accent-risk)" : "var(--text-primary)" }}>
                    {d.overdue ? "[OVERDUE] " : ""}
                    {d.title}
                  </span>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--text-muted)" }}>
                    {d.source_account} · {d.due_label}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 5) Alarms set for today */}
          <Section title="5. Alarms Set for Today" count={report.todays_alarms.length}>
            {report.todays_alarms.length === 0 ? (
              <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>No alarms scheduled for today.</span>
            ) : (
              report.todays_alarms.map((a) => (
                <div key={a.id} style={{ fontSize: "12px", display: "flex", justifyContent: "space-between" }}>
                  <span>{a.label}</span>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: "10px", color: "var(--text-muted)" }}>
                    {a.time_str}
                  </span>
                </div>
              ))
            )}
          </Section>

          {/* 6) Everything else */}
          <Section title="6. Everything Else" count={Object.values(report.other_category_counts).reduce((a, b) => a + b, 0)} defaultOpen={false}>
            {Object.keys(report.other_category_counts).length === 0 ? (
              <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>None.</span>
            ) : (
              Object.entries(report.other_category_counts).map(([cat, cnt]) => (
                <div key={cat} style={{ fontSize: "12px", display: "flex", justifyContent: "space-between" }}>
                  <span>{cat}</span>
                  <span style={{ fontFamily: "var(--font-mono)", fontSize: "11px" }}>{cnt}</span>
                </div>
              ))
            )}
          </Section>
        </>
      )}
    </div>
  );
};
