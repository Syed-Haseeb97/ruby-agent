import { useState } from "react";
import {
  Activity,
  Check,
  Copy,
  FileCode2,
  ScrollText,
  Trash2,
  X,
} from "lucide-react";
import { ActivityCard } from "./Blocks";
import type {
  BgJobData,
  CodeArtifact,
  ComputerStepData,
  MissionSummaryData,
} from "./types";

export type RightPanelTab = "activity" | "code" | "logs";

const tabs: { id: RightPanelTab; label: string; icon: typeof Activity }[] = [
  { id: "activity", label: "Activity", icon: Activity },
  { id: "code", label: "Code", icon: FileCode2 },
  { id: "logs", label: "Logs", icon: ScrollText },
];

export interface RightPanelProps {
  tab: RightPanelTab;
  setTab: (t: RightPanelTab) => void;
  onClose: () => void;
  // Activity tab
  cuIsActing: boolean;
  cuCurrentGoal: string | null;
  cuSteps: ComputerStepData[];
  onCancelComputerUse?: () => void;
  missionActive: boolean;
  missionSummary: MissionSummaryData | null;
  onCancelMission?: () => void;
  bgJobs: BgJobData[];
  onCancelBgJob?: (id: string) => void;
  onViewBgJobLogs?: (job: BgJobData) => void;
  selectedJobLogs?: { id: string; goal: string; lines: string[] } | null;
  onClearJobLogs?: () => void;
  // Code tab
  artifacts: CodeArtifact[];
  selectedArtifactId: string | null;
  onSelectArtifact: (id: string) => void;
  // Logs tab (read-only)
  logs: string[];
  onClearLogs?: () => void;
}

export default function RightPanel({
  tab,
  setTab,
  onClose,
  cuIsActing,
  cuCurrentGoal,
  cuSteps,
  onCancelComputerUse,
  missionActive,
  missionSummary,
  onCancelMission,
  bgJobs,
  onCancelBgJob,
  onViewBgJobLogs,
  selectedJobLogs,
  onClearJobLogs,
  artifacts,
  selectedArtifactId,
  onSelectArtifact,
  logs,
  onClearLogs,
}: RightPanelProps) {
  const [copiedCode, setCopiedCode] = useState(false);

  const activeArtifact =
    artifacts.find((a) => a.id === selectedArtifactId) ?? artifacts[0] ?? null;

  const activityCount =
    (cuIsActing || cuSteps.length > 0 ? 1 : 0) +
    (missionActive || missionSummary ? 1 : 0) +
    bgJobs.length;

  const copyArtifact = () => {
    if (!activeArtifact) return;
    navigator.clipboard?.writeText(activeArtifact.code);
    setCopiedCode(true);
    setTimeout(() => setCopiedCode(false), 1400);
  };

  return (
    <aside className="flex h-full w-[372px] shrink-0 flex-col border-l border-line bg-panel">
      {/* Header tabs */}
      <div className="flex h-12 shrink-0 items-center gap-1 border-b border-line px-2.5">
        {tabs.map(({ id, label, icon: I }) => {
          const count =
            id === "activity"
              ? activityCount
              : id === "code"
                ? artifacts.length
                : 0;
          return (
            <button
              key={id}
              type="button"
              onClick={() => setTab(id)}
              className={`flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-[12px] font-medium transition ${
                tab === id
                  ? "bg-elevated text-fg shadow-xs ring-1 ring-line"
                  : "text-muted hover:bg-fg/[0.04] hover:text-fg"
              }`}
            >
              <I size={13} className={tab === id ? "text-accent" : ""} />
              <span>{label}</span>
              {count > 0 && (
                <span className="rounded-full bg-accent/15 px-1.5 font-mono text-[10px] text-accent">
                  {count}
                </span>
              )}
            </button>
          );
        })}
        <button
          type="button"
          onClick={onClose}
          aria-label="Close panel"
          className="ml-auto rounded-lg p-1.5 text-muted transition hover:bg-fg/[0.06] hover:text-fg"
        >
          <X size={14} />
        </button>
      </div>

      {/* Tab content */}
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto p-3">
        {tab === "activity" &&
          (activityCount > 0 ? (
            <div className="space-y-2.5">
              {(cuIsActing || cuSteps.length > 0) && (
                <ActivityCard
                  title={cuCurrentGoal || "Computer Use"}
                  status={cuIsActing ? "running" : "done"}
                  active={cuIsActing}
                  subtitle={`${cuSteps.length} ${cuSteps.length === 1 ? "step" : "steps"}`}
                  details={cuSteps
                    .map(
                      (s) =>
                        `#${s.step} [${s.status}] ${s.action_type} (${s.target_window_title})`
                    )
                    .join("\n")}
                  onCancel={cuIsActing ? onCancelComputerUse : undefined}
                />
              )}

              {(missionActive || missionSummary) && (
                <ActivityCard
                  title={missionSummary?.goal || "Autonomous Mission"}
                  status={
                    missionActive
                      ? "running"
                      : missionSummary?.final_status || "done"
                  }
                  active={missionActive}
                  subtitle={
                    missionSummary
                      ? `${missionSummary.total_steps} steps · ${missionSummary.elapsed_seconds}s`
                      : "In progress"
                  }
                  details={
                    missionSummary
                      ? `Mission ID: ${missionSummary.mission_id}\nStatus: ${missionSummary.final_status}\nSkipped destructive: ${missionSummary.skipped_destructive_count}`
                      : undefined
                  }
                  onCancel={missionActive ? onCancelMission : undefined}
                />
              )}

              {bgJobs.map((job) => {
                const isRunning =
                  job.status === "running" || job.status === "pending";
                return (
                  <ActivityCard
                    key={job.id}
                    title={job.goal}
                    status={job.status}
                    active={isRunning}
                    subtitle={`Job ${job.id} · ${job.created_at}`}
                    details={job.output || undefined}
                    onLogs={onViewBgJobLogs ? () => onViewBgJobLogs(job) : undefined}
                    onCancel={
                      isRunning && onCancelBgJob
                        ? () => onCancelBgJob(job.id)
                        : undefined
                    }
                  />
                );
              })}
            </div>
          ) : (
            <Empty title="No active tasks" />
          ))}

        {tab === "code" &&
          (activeArtifact ? (
            <div className="card-shadow flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-bg">
              {artifacts.length > 1 && (
                <div className="flex gap-1 overflow-x-auto border-b border-line bg-surface/90 px-2 pt-2">
                  {artifacts.map((art) => {
                    const active = art.id === activeArtifact.id;
                    return (
                      <button
                        key={art.id}
                        type="button"
                        onClick={() => onSelectArtifact(art.id)}
                        className={`rounded-t-lg border-x border-t px-2.5 py-1.5 font-mono text-[11px] transition ${
                          active
                            ? "border-line bg-bg text-fg"
                            : "border-transparent text-muted hover:text-fg"
                        }`}
                      >
                        {art.title}
                      </button>
                    );
                  })}
                </div>
              )}
              <div className="flex items-center justify-between border-b border-line bg-surface/50 px-3 py-2 text-[11.5px]">
                <span className="truncate font-mono text-muted">
                  {activeArtifact.title}
                </span>
                <button
                  type="button"
                  onClick={copyArtifact}
                  className="inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-0.5 text-[11px] text-muted transition hover:bg-fg/[0.06] hover:text-fg"
                >
                  {copiedCode ? (
                    <Check size={11} className="text-add" />
                  ) : (
                    <Copy size={11} />
                  )}
                  {copiedCode ? "Copied" : "Copy"}
                </button>
              </div>
              <pre className="flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-[1.65] text-fg-soft">
                {activeArtifact.code.split("\n").map((line, i) => (
                  <div key={i} className="flex gap-3">
                    <span className="w-5 shrink-0 select-none text-right text-[10.5px] text-muted/45">
                      {i + 1}
                    </span>
                    <span className="whitespace-pre">{line || " "}</span>
                  </div>
                ))}
              </pre>
              <div className="flex items-center justify-between border-t border-line bg-surface/60 px-3 py-1.5 font-mono text-[10.5px] text-muted">
                <span>{activeArtifact.language || "text"}</span>
                <span>{activeArtifact.code.split("\n").length} lines · UTF-8</span>
              </div>
            </div>
          ) : (
            <Empty title="No code snippets" />
          ))}

        {tab === "logs" && (
          <div className="flex min-h-0 flex-1 flex-col gap-2.5">
            {selectedJobLogs && (
              <div className="card-shadow flex max-h-[48%] min-h-[120px] flex-col overflow-hidden rounded-xl border border-line bg-bg">
                <div className="flex items-center justify-between gap-2 border-b border-line bg-surface/80 px-3 py-2 text-[11px] text-muted">
                  <span className="truncate font-mono text-fg" title={`${selectedJobLogs.id} — ${selectedJobLogs.goal}`}>
                    Job {selectedJobLogs.id} · {selectedJobLogs.goal}
                  </span>
                  {onClearJobLogs && (
                    <button
                      type="button"
                      onClick={onClearJobLogs}
                      title="Close job logs"
                      className="shrink-0 rounded px-1.5 py-0.5 transition hover:bg-fg/[0.06] hover:text-fg"
                    >
                      <X size={11} />
                    </button>
                  )}
                </div>
                <pre className="flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-[1.6] text-fg-soft">
                  {selectedJobLogs.lines.length > 0 ? (
                    selectedJobLogs.lines.map((l, i) => (
                      <div key={i}>{l || "\u00a0"}</div>
                    ))
                  ) : (
                    <span className="text-muted">No logs recorded for this job.</span>
                  )}
                </pre>
              </div>
            )}

            <div className="card-shadow flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-bg">
              <div className="flex items-center justify-between border-b border-line bg-surface/80 px-3 py-2 text-[11px] text-muted">
                <span className="font-mono">Runtime</span>
                {onClearLogs && logs.length > 0 && (
                  <button
                    type="button"
                    onClick={onClearLogs}
                    title="Clear logs"
                    className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 transition hover:bg-fg/[0.06] hover:text-fg"
                  >
                    <Trash2 size={11} /> Clear
                  </button>
                )}
              </div>
              <pre className="flex-1 overflow-auto p-3 font-mono text-[11.5px] leading-[1.6] text-fg-soft">
                {logs.length > 0 ? (
                  logs.map((l, i) => (
                    <div
                      key={i}
                      className={
                        l.includes("ERROR") || l.includes("FAIL")
                          ? "text-del"
                          : l.includes("WARN")
                            ? "text-warn"
                            : l.includes("OK") || l.includes("PASS")
                              ? "text-add"
                              : "text-fg-soft/85"
                      }
                    >
                      {l || "\u00a0"}
                    </div>
                  ))
                ) : (
                  <span className="text-muted">No logs recorded.</span>
                )}
              </pre>
            </div>
          </div>
        )}
      </div>
    </aside>
  );
}

const Empty = ({ title }: { title: string }) => (
  <div className="grid flex-1 place-items-center p-6 text-[12.5px] text-muted">
    {title}
  </div>
);
