import { useEffect, useMemo, useState } from "react";
import { Sparkles } from "lucide-react";

export const THINKING_VERBS = [
  "Pondering",
  "Brewing",
  "Weaving",
  "Untangling",
  "Connecting dots",
  "Sketching",
  "Percolating",
  "Reasoning",
  "Cross-checking",
  "Polishing",
  "Synthesizing",
  "Distilling",
  "Calibrating",
  "Brainstorming",
  "Sorting signal",
  "Drafting",
  "Assembling",
  "Inspecting",
  "Deliberating",
  "Tinkering",
  "Refining",
  "Composing",
  "Exploring",
  "Evaluating",
  "Organizing",
  "Tracing",
] as const;

function shuffleVerbs(seedList: readonly string[]): string[] {
  const arr = [...seedList];
  for (let i = arr.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [arr[i], arr[j]] = [arr[j], arr[i]];
  }
  return arr;
}

export interface ThinkingIndicatorProps {
  activityLabel?: string | null;
  compact?: boolean;
}

export default function ThinkingIndicator({
  activityLabel,
  compact = false,
}: ThinkingIndicatorProps) {
  const verbs = useMemo(() => shuffleVerbs(THINKING_VERBS), []);
  const [verbIdx, setVerbIdx] = useState(0);
  const [elapsedSec, setElapsedSec] = useState(0);

  useEffect(() => {
    const verbTimer = window.setInterval(() => {
      setVerbIdx((i) => (i + 1) % verbs.length);
    }, 2200);
    const secTimer = window.setInterval(() => {
      setElapsedSec((s) => s + 1);
    }, 1000);
    return () => {
      window.clearInterval(verbTimer);
      window.clearInterval(secTimer);
    };
  }, [verbs]);

  const label = activityLabel?.trim() || `${verbs[verbIdx]}…`;

  return (
    <div
      data-testid="thinking-indicator"
      className={`inline-flex items-center gap-2 ${compact ? "text-[12px]" : "text-[13.5px]"}`}
    >
      <span className="inline-flex size-4 shrink-0 items-center justify-center text-accent spin-slow">
        <Sparkles size={compact ? 12 : 14} />
      </span>
      <span key={label} className="shimmer rise font-medium">
        {label}
      </span>
      {elapsedSec >= 6 && (
        <span className="font-mono text-[11px] text-muted">{elapsedSec}s</span>
      )}
    </div>
  );
}
