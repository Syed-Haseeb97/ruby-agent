export type SessionStatus = "running" | "review" | "done";
export type SessionGroup = "Today" | "Earlier";

export interface SessionItem {
  id: string;
  title: string;
  group: SessionGroup;
  status: SessionStatus;
}

export interface MemoryChipItem {
  id: string;
  label: string;
  detail?: string;
}

export interface TraceItemData {
  id: string;
  kind: "thinking" | "checklist" | "tool" | "terminal";
  title: string;
  detail?: string;
  meta?: string;
  state?: "running" | "done" | "error";
  lines?: string[];
  items?: Array<{ label: string; state: "pending" | "doing" | "done" }>;
}

export interface ApprovalData {
  id: string;
  command: string;
  description?: string;
  state: "pending" | "allowed" | "denied";
}

export interface DiffLine {
  t: "+" | "-" | " ";
  s: string;
  oldN?: number;
  newN?: number;
}

export interface DiffData {
  file: string;
  add: number;
  del: number;
  lines: DiffLine[];
  decision?: "accepted" | "reverted";
}

export interface CodeArtifact {
  id: string;
  title: string;
  language: string;
  code: string;
}

export interface ComputerStepData {
  step: number;
  timestamp: string;
  action_type: string;
  coordinates: [number, number] | null;
  target_window_title: string;
  status: string;
}

export interface BgJobData {
  id: string;
  goal: string;
  status: string;
  created_at: string;
  output: string | null;
}

export interface MissionSummaryData {
  mission_id: string;
  goal: string;
  total_steps: number;
  elapsed_seconds: number;
  final_status: string;
  skipped_destructive_count: number;
}

export interface ProviderOption {
  id: string;
  name: string;
  model: string;
  isHealthy?: boolean;
}

export interface StarterPrompt {
  title: string;
  prompt: string;
}

export interface ChatMessage {
  id: string;
  role: "user" | "assistant";
  text: string;
  emotion?: string;
  servedBackend?: string;
  ttsEngine?: string;
  suggestedAction?: string;
  memoriesUsed?: MemoryChipItem[];
  traces?: TraceItemData[];
  approvals?: ApprovalData[];
  diffs?: DiffData[];
  timestamp: string;
}
