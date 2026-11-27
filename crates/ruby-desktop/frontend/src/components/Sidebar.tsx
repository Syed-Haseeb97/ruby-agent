import {
  Brain,
  CalendarClock,
  Command,
  Cpu,
  Eye,
  EyeOff,
  HelpCircle,
  Mic,
  Moon,
  Plus,
  Radio,
  Settings,
  Sparkles,
  Stethoscope,
  Sun,
  Terminal,
} from "lucide-react";
import type { SessionGroup, SessionItem, SessionStatus } from "./types";

const dot: Record<SessionStatus, string> = {
  running: "bg-accent glow ring-2 ring-accent/25",
  review: "bg-warn",
  done: "bg-muted/35",
};

const GROUP_ORDER: SessionGroup[] = ["Today", "Earlier"];

export interface SidebarProps {
  sessions: SessionItem[];
  activeId: string;
  onSelect: (id: string) => void;
  onNew: () => void;
  providerLabel: string;
  light: boolean;
  onToggleTheme: () => void;
  onOpenPalette: () => void;
  onOpenMemory: () => void;
  onOpenSettings: () => void;
  onOpenDoctor: () => void;
  onOpenDrawer: (drawer: "briefing" | "alarms" | "operator" | "mission" | "voice" | "remote") => void;
  awarenessOn: boolean;
  onToggleAwareness: () => void;
  onCaptureSelection: () => void;
  onOpenHelp: () => void;
}

export default function Sidebar({
  sessions,
  activeId,
  onSelect,
  onNew,
  providerLabel,
  light,
  onToggleTheme,
  onOpenPalette,
  onOpenMemory,
  onOpenSettings,
  onOpenDoctor,
  onOpenDrawer,
  awarenessOn,
  onToggleAwareness,
  onCaptureSelection,
  onOpenHelp,
}: SidebarProps) {
  const groups = GROUP_ORDER.filter((g) => sessions.some((s) => s.group === g));

  return (
    <aside className="flex h-full w-[232px] shrink-0 flex-col border-r border-line bg-surface select-none">
      {/* Static Ruby workspace header */}
      <div className="p-2.5">
        <div className="flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5">
          <span className="grid size-6 shrink-0 place-items-center rounded-lg bg-gradient-to-br from-accent to-accent/70 text-bg">
            <Terminal size={12} strokeWidth={2.4} />
          </span>
          <span className="min-w-0 flex-1 truncate text-[13px] font-semibold tracking-tight text-fg">
            Ruby
          </span>
        </div>
      </div>

      {/* New session button */}
      <div className="px-2.5 pb-3">
        <button
          type="button"
          onClick={onNew}
          className="flex w-full items-center gap-2 rounded-xl border border-line bg-elevated/80 px-3 py-2 text-[12.5px] font-medium text-fg transition hover:border-line-strong hover:bg-elevated"
        >
          <Plus size={14} className="text-accent" />
          <span>New session</span>
          <span className="ml-auto font-mono text-[10px] text-muted">Ctrl+N</span>
        </button>
      </div>

      {/* Session list grouped Today / Earlier */}
      <nav aria-label="Sessions" className="flex-1 overflow-y-auto px-2 pb-3">
        {groups.map((g) => (
          <div key={g} className="mb-4">
            <div className="px-2.5 pb-1 text-[10.5px] font-medium text-muted/70">{g}</div>
            <div className="space-y-0.5">
              {sessions
                .filter((s) => s.group === g)
                .map((s) => {
                  const active = s.id === activeId;
                  return (
                    <button
                      key={s.id}
                      type="button"
                      onClick={() => onSelect(s.id)}
                      className={`relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[12.5px] transition ${
                        active
                          ? "bg-fg/[0.075] font-medium text-fg"
                          : "text-fg-soft/80 hover:bg-fg/[0.04] hover:text-fg"
                      }`}
                    >
                      {active && (
                        <span className="absolute inset-y-1.5 left-0 w-0.5 rounded-full bg-accent" />
                      )}
                      <span className={`size-1.5 shrink-0 rounded-full ${dot[s.status]}`} />
                      <span className="min-w-0 flex-1 truncate">{s.title}</span>
                    </button>
                  );
                })}
            </div>
          </div>
        ))}
      </nav>

      {/* Footer: provider/model + quick actions */}
      <div className="border-t border-line px-2.5 py-2 text-muted">
        <div className="flex items-center gap-1.5 px-1 pb-1.5">
          <Cpu size={12} className="shrink-0 text-accent" />
          <span
            title={providerLabel}
            className="min-w-0 flex-1 truncate font-mono text-[11px] text-fg-soft"
          >
            {providerLabel}
          </span>
        </div>
        <div className="flex items-center justify-between gap-0.5 pb-1">
          <button
            type="button"
            onClick={() => onOpenDrawer("briefing")}
            title="Morning Briefing"
            aria-label="Morning Briefing"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Sun size={13} />
          </button>
          <button
            type="button"
            onClick={() => onOpenDrawer("alarms")}
            title="Alarms & Todos"
            aria-label="Alarms & Todos"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <CalendarClock size={13} />
          </button>
          <button
            type="button"
            onClick={() => onOpenDrawer("operator")}
            title="Operator & Background Jobs"
            aria-label="Operator & Background Jobs"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Cpu size={13} />
          </button>
          <button
            type="button"
            onClick={() => onOpenDrawer("mission")}
            title="Mission Mode"
            aria-label="Mission Mode"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Sparkles size={13} />
          </button>
          <button
            type="button"
            onClick={() => onOpenDrawer("voice")}
            title="Voice Live"
            aria-label="Voice Live"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Mic size={13} />
          </button>
          <button
            type="button"
            onClick={() => onOpenDrawer("remote")}
            title="Remote Control"
            aria-label="Remote Control"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Radio size={13} />
          </button>
        </div>
        <div className="flex items-center justify-between gap-0.5">
          <button
            type="button"
            onClick={onOpenMemory}
            title="Memory"
            aria-label="Open Memory"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Brain size={13} />
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            title="Settings"
            aria-label="Open Settings"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Settings size={13} />
          </button>
          <button
            type="button"
            onClick={onOpenDoctor}
            title="System Doctor"
            aria-label="Open System Doctor"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Stethoscope size={13} />
          </button>
          <button
            type="button"
            data-testid="awareness-toggle"
            onClick={onToggleAwareness}
            title={awarenessOn ? "Awareness ON" : "Awareness OFF"}
            aria-label={awarenessOn ? "Awareness ON" : "Awareness OFF"}
            className="relative rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            {awarenessOn ? <Eye size={13} /> : <EyeOff size={13} />}
            <span
              className={`absolute right-1 top-1 size-1.5 rounded-full ${
                awarenessOn ? "bg-add" : "bg-muted/40"
              }`}
            />
          </button>
          <button
            type="button"
            onClick={onCaptureSelection}
            title="Capture selected text"
            aria-label="Capture selected text"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <Terminal size={13} />
          </button>
          <button
            type="button"
            onClick={onOpenHelp}
            title="Shortcuts & Help"
            aria-label="Help"
            className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
          >
            <HelpCircle size={13} />
          </button>
          <div className="ml-auto flex items-center gap-0.5">
            <button
              type="button"
              onClick={onToggleTheme}
              title={light ? "Dark mode" : "Light mode"}
              aria-label="Toggle theme"
              className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
            >
              {light ? <Moon size={13} /> : <Sun size={13} />}
            </button>
            <button
              type="button"
              onClick={onOpenPalette}
              title="Commands (Ctrl+K)"
              aria-label="Open command palette"
              className="rounded-md p-1.5 transition hover:bg-fg/[0.06] hover:text-fg"
            >
              <Command size={13} />
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
}
