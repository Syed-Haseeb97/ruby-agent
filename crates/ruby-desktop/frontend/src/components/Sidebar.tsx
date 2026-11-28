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

export type DrawerKind =
  | "briefing"
  | "alarms"
  | "operator"
  | "mission"
  | "voice"
  | "remote";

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
  activeDrawer?: DrawerKind | "none";
  onOpenDrawer: (drawer: DrawerKind) => void;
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
  activeDrawer = "none",
  onOpenDrawer,
  awarenessOn,
  onToggleAwareness,
  onCaptureSelection,
  onOpenHelp,
}: SidebarProps) {
  const groups = GROUP_ORDER.filter((g) => sessions.some((s) => s.group === g));

  const featureRows: Array<{
    id: string;
    label: string;
    hint?: string;
    active?: boolean;
    icon: typeof Sun;
    onClick: () => void;
  }> = [
    { id: "briefing", label: "Briefing", hint: "/briefing", active: activeDrawer === "briefing", icon: Sun, onClick: () => onOpenDrawer("briefing") },
    { id: "alarms", label: "Alarms & Todos", hint: "/alarms", active: activeDrawer === "alarms", icon: CalendarClock, onClick: () => onOpenDrawer("alarms") },
    { id: "operator", label: "Operator", active: activeDrawer === "operator", icon: Cpu, onClick: () => onOpenDrawer("operator") },
    { id: "mission", label: "Mission", active: activeDrawer === "mission", icon: Sparkles, onClick: () => onOpenDrawer("mission") },
    { id: "voice", label: "Voice Live", hint: "/voice", active: activeDrawer === "voice", icon: Mic, onClick: () => onOpenDrawer("voice") },
    { id: "remote", label: "Remote", active: activeDrawer === "remote", icon: Radio, onClick: () => onOpenDrawer("remote") },
    { id: "memory", label: "Memory", hint: "/memory", icon: Brain, onClick: onOpenMemory },
    { id: "doctor", label: "Doctor", hint: "/doctor", icon: Stethoscope, onClick: onOpenDoctor },
  ];

  return (
    <aside
      data-testid="console-sidebar"
      className="flex h-full w-[232px] shrink-0 flex-col border-r border-line bg-surface select-none"
    >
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

      {/* Primary New Session CTA */}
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

      {/* Scrollable Sessions + Features */}
      <nav aria-label="Sessions and features" className="flex-1 overflow-y-auto px-2 pb-3">
        {groups.map((g) => (
          <div key={g} className="mb-3">
            <div className="px-2.5 pb-1 text-[10.5px] font-medium text-muted">{g}</div>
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
                      className={`relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] transition ${
                        active
                          ? "bg-fg/[0.075] font-medium text-fg"
                          : "text-fg-soft/85 hover:bg-fg/[0.045] hover:text-fg"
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

        {/* Features Section */}
        <div className="mt-2 border-t border-line pt-3">
          <div className="px-2.5 pb-1.5 text-[10.5px] font-medium uppercase tracking-wider text-muted">
            Features
          </div>
          <div className="space-y-0.5">
            {featureRows.map((row) => {
              const Icon = row.icon;
              return (
                <button
                  key={row.id}
                  type="button"
                  onClick={row.onClick}
                  className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] transition ${
                    row.active
                      ? "bg-fg/[0.075] font-medium text-fg"
                      : "text-fg-soft/85 hover:bg-fg/[0.045] hover:text-fg"
                  }`}
                >
                  <Icon size={13} className="shrink-0 text-muted" />
                  <span className="min-w-0 flex-1 truncate">{row.label}</span>
                  {row.hint && (
                    <span className="font-mono text-[10px] text-muted">{row.hint}</span>
                  )}
                </button>
              );
            })}

            <button
              type="button"
              data-testid="awareness-toggle"
              onClick={onToggleAwareness}
              aria-label={awarenessOn ? "Awareness ON" : "Awareness OFF"}
              className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] text-fg-soft/85 transition hover:bg-fg/[0.045] hover:text-fg"
            >
              {awarenessOn ? (
                <Eye size={13} className="shrink-0 text-add" />
              ) : (
                <EyeOff size={13} className="shrink-0 text-muted" />
              )}
              <span className="min-w-0 flex-1 truncate">Awareness</span>
              <span className="inline-flex items-center gap-1 font-mono text-[10px] text-muted">
                <span
                  className={`size-1.5 rounded-full ${
                    awarenessOn ? "bg-add" : "bg-muted/40"
                  }`}
                />
                {awarenessOn ? "ON" : "OFF"}
              </span>
            </button>

            <button
              type="button"
              onClick={onCaptureSelection}
              className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] text-fg-soft/85 transition hover:bg-fg/[0.045] hover:text-fg"
            >
              <Terminal size={13} className="shrink-0 text-muted" />
              <span className="min-w-0 flex-1 truncate">Capture selection</span>
            </button>

            <button
              type="button"
              onClick={onOpenSettings}
              className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] text-fg-soft/85 transition hover:bg-fg/[0.045] hover:text-fg"
            >
              <Settings size={13} className="shrink-0 text-muted" />
              <span className="min-w-0 flex-1 truncate">Settings</span>
              <span className="font-mono text-[10px] text-muted">/settings</span>
            </button>

            <button
              type="button"
              onClick={onOpenHelp}
              className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] text-fg-soft/85 transition hover:bg-fg/[0.045] hover:text-fg"
            >
              <HelpCircle size={13} className="shrink-0 text-muted" />
              <span className="min-w-0 flex-1 truncate">Help &amp; shortcuts</span>
            </button>
          </div>
        </div>
      </nav>

      {/* Clean Footer: provider label + ONLY Theme toggle & Command Palette */}
      <div className="flex items-center gap-1.5 border-t border-line px-2.5 py-2 text-muted">
        <Cpu size={12} className="shrink-0 text-accent" />
        <span
          title={providerLabel}
          className="min-w-0 flex-1 truncate font-mono text-[11px] text-fg-soft"
        >
          {providerLabel}
        </span>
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
    </aside>
  );
}
