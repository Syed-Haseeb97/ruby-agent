import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import {
  Bell,
  Brain,
  Menu,
  PanelRight,
  ShieldAlert,
  X,
} from "lucide-react";
import "./theme.css";
import Sidebar from "./components/Sidebar";
import Chat from "./components/Chat";
import Composer from "./components/Composer";
import RightPanel, { RightPanelTab } from "./components/RightPanel";
import CommandPalette, { PaletteItem } from "./components/CommandPalette";
import type {
  ApprovalData,
  BgJobData,
  ChatMessage,
  CodeArtifact,
  ComputerStepData,
  MissionSummaryData,
  ProviderOption,
  SessionItem,
} from "./components/types";
import { MorningBriefingCard, MorningBriefingReport } from "./MorningBriefingCard";
import { SettingsPanel } from "./SettingsPanel";
import { DoctorModal } from "./DoctorModal";
import { SetupWizard } from "./SetupWizard";
import { MemoryPanel, MemoryEntryItem } from "./MemoryPanel";

export interface RemoteStatus {
  enabled: boolean;
  paired: boolean;
  paired_user_id: number | null;
  connected: boolean;
  active_pairing_code: string | null;
  pairing_code_expires_in_secs: number | null;
  last_command_time_secs: number | null;
}

export interface ChatTurnResult {
  response_text: string;
  emotion: string;
  served_backend: string;
  tts_engine: string;
  suggested_action?: string;
  memories_used?: MemoryEntryItem[];
}

export interface MessageItem extends ChatMessage {}

export interface ComputerStepItem extends ComputerStepData {}

export interface ComputerUseStatus {
  is_acting: boolean;
  current_goal: string | null;
  step_count: number;
  dry_run: boolean;
  recent_steps: ComputerStepItem[];
}

export interface BgJobItem extends BgJobData {}

export interface MissionStatusPayload {
  active: boolean;
  summary?: MissionSummaryData | null;
}

interface StoredSession {
  id: string;
  title: string;
  group: "Today" | "Earlier";
  messages: ChatMessage[];
  createdAt: number;
}

interface ConsoleViewProps {
  initialMessages?: MessageItem[];
}

const SESSIONS_STORAGE_KEY = "ruby.console.sessions.v1";
const THEME_STORAGE_KEY = "ruby.console.theme.v1";
const TTS_ENGINES = ["Edge-TTS", "ElevenLabs", "System"];

const DEFAULT_PROVIDERS: ProviderOption[] = [
  { id: "gemini-primary", name: "gemini-primary", model: "gemini-3.8-flash", isHealthy: true },
  { id: "gemini-fallback", name: "gemini-fallback", model: "gemini-3.5-flash-lite", isHealthy: true },
];

function extractCodeArtifacts(messages: ChatMessage[]): CodeArtifact[] {
  const artifacts: CodeArtifact[] = [];
  const fenceRegex = /```([a-zA-Z0-9_+-]*)\n([\s\S]*?)```/g;
  for (const msg of messages) {
    if (msg.role !== "assistant") continue;
    let match: RegExpExecArray | null;
    let idx = 0;
    while ((match = fenceRegex.exec(msg.text)) !== null) {
      idx += 1;
      const lang = match[1]?.trim() || "text";
      const code = match[2]?.replace(/\n$/, "") || "";
      if (!code) continue;
      artifacts.push({
        id: `${msg.id}-code-${idx}`,
        title: `${lang || "snippet"}-${artifacts.length + 1}`,
        language: lang,
        code,
      });
    }
  }
  return artifacts;
}

function getInitialTheme(): { light: boolean; explicit: boolean } {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "light") return { light: true, explicit: true };
    if (saved === "dark") return { light: false, explicit: true };
  } catch {
    // ignore
  }
  const prefersLight =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: light)").matches;
  return { light: prefersLight, explicit: false };
}

function loadStoredSessions(): StoredSession[] {
  try {
    const raw = window.localStorage.getItem(SESSIONS_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (s): s is StoredSession =>
        s && typeof s.id === "string" && typeof s.title === "string" && Array.isArray(s.messages)
    );
  } catch {
    return [];
  }
}

export const ConsoleView: React.FC<ConsoleViewProps> = ({ initialMessages }) => {
  // Theme state
  const [themeState, setThemeState] = useState(getInitialTheme);

  useEffect(() => {
    const root = document.documentElement;
    if (themeState.explicit) {
      root.classList.toggle("light", themeState.light);
      root.classList.toggle("dark", !themeState.light);
    } else {
      root.classList.remove("light", "dark");
    }
  }, [themeState]);

  const toggleTheme = useCallback(() => {
    setThemeState((prev) => {
      const nextLight = !prev.light;
      try {
        window.localStorage.setItem(THEME_STORAGE_KEY, nextLight ? "light" : "dark");
      } catch {
        // ignore
      }
      return { light: nextLight, explicit: true };
    });
  }, []);

  // Layout state
  const [isNarrow, setIsNarrow] = useState(() =>
    typeof window !== "undefined" ? window.innerWidth < 820 : false
  );
  const [sidebarOpen, setSidebarOpen] = useState(() =>
    typeof window !== "undefined" ? window.innerWidth >= 820 : true
  );
  const [rightPanelOpen, setRightPanelOpen] = useState(false);
  const [rightTab, setRightTab] = useState<RightPanelTab>("activity");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [selectedArtifactId, setSelectedArtifactId] = useState<string | null>(null);
  const [thinkingActivity, setThinkingActivity] = useState<string | null>(null);

  useEffect(() => {
    const onResize = () => {
      const narrow = window.innerWidth < 820;
      setIsNarrow(narrow);
      if (narrow) {
        setSidebarOpen(false);
      }
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  // Notices & Modals & Drawers
  const [notice, setNotice] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [storageHealth, setStorageHealth] = useState<
    { status: "healthy" } | { status: "degraded"; reasons: string[] } | null
  >(null);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const [isDoctorOpen, setIsDoctorOpen] = useState(false);
  const [isWizardOpen, setIsWizardOpen] = useState(false);
  const [isMemoryOpen, setIsMemoryOpen] = useState(false);
  const [isHelpOpen, setIsHelpOpen] = useState(false);
  const [activeDrawer, setActiveDrawer] = useState<
    "none" | "alarms" | "briefing" | "operator" | "mission" | "voice" | "remote"
  >("none");

  // Logs for RightPanel Logs tab
  const [logs, setLogs] = useState<string[]>([]);
  const appendLog = useCallback((line: string) => {
    const ts = new Date().toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
    setLogs((prev) => [...prev.slice(-199), `[${ts}] ${line}`]);
  }, []);

  // Sessions & Chat state
  const [storedSessions, setStoredSessions] = useState<StoredSession[]>(() =>
    initialMessages ? [] : loadStoredSessions()
  );
  const [activeSessionId, setActiveSessionId] = useState<string>(() =>
    storedSessions[0]?.id ?? `session-${Date.now()}`
  );
  const [messages, setMessages] = useState<ChatMessage[]>(() => {
    if (initialMessages) return initialMessages;
    const saved = loadStoredSessions();
    return saved[0]?.messages ?? [];
  });
  const [inputText, setInputText] = useState("");
  const [isThinking, setIsThinking] = useState(false);
  const [selectedTts, setSelectedTts] = useState("Edge-TTS");
  const [providers, setProviders] = useState<ProviderOption[]>(DEFAULT_PROVIDERS);
  const [activeProviderId, setActiveProviderId] = useState<string>("gemini-primary");
  const [currentProviderModel, setCurrentProviderModel] = useState("gemini-3.8-flash");
  const [privateChat, setPrivateChat] = useState(false);

  // Alarms & Todos & Briefing
  const [ringingAlarm, setRingingAlarm] = useState<{
    id: string;
    label: string;
    formatted_time: string;
  } | null>(null);
  const [alarmsList, setAlarmsList] = useState<
    Array<{ id: string; label: string; fire_at_utc: string; repeat_rule: string; status: string }>
  >([]);
  const [todosList, setTodosList] = useState<
    Array<{ id: string; title: string; due_date: string | null; completed: boolean }>
  >([]);
  const [newTodoTitle, setNewTodoTitle] = useState("");
  const [briefingReport, setBriefingReport] = useState<MorningBriefingReport | null>(null);
  const [briefingProgress, setBriefingProgress] = useState<string | null>(null);

  // Operator / Computer Use / Background Jobs / Mission
  const [activeOperatorTab, setActiveOperatorTab] = useState<"live" | "background">("live");
  const [cuGoal, setCuGoal] = useState("");
  const [cuDryRun, setCuDryRun] = useState(true);
  const [cuIsActing, setCuIsActing] = useState(false);
  const [cuCurrentGoal, setCuCurrentGoal] = useState<string | null>(null);
  const [cuSteps, setCuSteps] = useState<ComputerStepItem[]>([]);
  const [cuConfirmation, setCuConfirmation] = useState<{
    code: string;
    tool_name: string;
    description: string;
  } | null>(null);
  const [cuConfirmCodeInput, setCuConfirmCodeInput] = useState("");

  const [bgGoal, setBgGoal] = useState("");
  const [bgJobs, setBgJobs] = useState<BgJobItem[]>([]);
  const [selectedJobLogs, setSelectedJobLogs] = useState<{
    id: string;
    goal: string;
    lines: string[];
  } | null>(null);
  const [missionGoal, setMissionGoal] = useState("");
  const [missionWorkspace, setMissionWorkspace] = useState("D:\\projects");
  const [missionDryRun, setMissionDryRun] = useState(true);
  const [missionStatus, setMissionStatus] = useState<MissionStatusPayload | null>(null);

  // Voice Live & Remote & Awareness & Memory Proposals
  const [liveStatus, setLiveStatus] = useState<string>("idle");
  const [liveTranscript, setLiveTranscript] = useState<
    Array<{ text: string; is_final: boolean; timestamp_ms: number }>
  >([]);
  const [remoteStatus, setRemoteStatus] = useState<RemoteStatus | null>(null);
  const [awarenessOn, setAwarenessOn] = useState<boolean>(true);
  const [selPopupOpen, setSelPopupOpen] = useState<boolean>(false);
  const [selText, setSelText] = useState<string>("");
  const [selWindow, setSelWindow] = useState<string>("");
  const [selResult, setSelResult] = useState<{ output_text: string; can_replace: boolean } | null>(null);
  const [selBusy, setSelBusy] = useState<boolean>(false);
  const [pendingProposals, setPendingProposals] = useState<
    Array<{ id: string; text: string; kind: string; supersedes_text?: string | null }>
  >([]);
  const [editingProposalId, setEditingProposalId] = useState<string | null>(null);
  const [editingProposalText, setEditingProposalText] = useState<string>("");

  // Persist non-private sessions to localStorage
  useEffect(() => {
    if (privateChat || initialMessages) return;
    if (messages.length === 0) return;

    const firstUser = messages.find((m) => m.role === "user");
    const title = firstUser
      ? firstUser.text.slice(0, 42) + (firstUser.text.length > 42 ? "…" : "")
      : "New session";

    setStoredSessions((prev) => {
      const idx = prev.findIndex((s) => s.id === activeSessionId);
      const updated: StoredSession = {
        id: activeSessionId,
        title,
        group: "Today",
        messages,
        createdAt: idx >= 0 ? prev[idx].createdAt : Date.now(),
      };
      const next =
        idx >= 0 ? prev.map((s, i) => (i === idx ? updated : s)) : [updated, ...prev];
      try {
        window.localStorage.setItem(SESSIONS_STORAGE_KEY, JSON.stringify(next.slice(0, 30)));
      } catch {
        // ignore quota errors
      }
      return next.slice(0, 30);
    });
  }, [messages, activeSessionId, privateChat, initialMessages]);

  const sidebarSessions: SessionItem[] = useMemo(() => {
    const items: SessionItem[] = storedSessions.map((s) => {
      const isActive = s.id === activeSessionId;
      const hasPendingApproval = s.messages.some((m) =>
        m.approvals?.some((a) => a.state === "pending")
      );
      return {
        id: s.id,
        title: s.title,
        group: s.group,
        status: isActive && isThinking ? "running" : hasPendingApproval ? "review" : "done",
      };
    });
    if (!items.some((s) => s.id === activeSessionId)) {
      items.unshift({
        id: activeSessionId,
        title: privateChat ? "Private session" : "New session",
        group: "Today",
        status: isThinking ? "running" : "done",
      });
    }
    return items;
  }, [storedSessions, activeSessionId, isThinking, privateChat]);

  const codeArtifacts = useMemo(() => extractCodeArtifacts(messages), [messages]);

  const handleNewSession = useCallback(() => {
    const nextId = `session-${Date.now()}`;
    setActiveSessionId(nextId);
    setMessages([]);
    setInputText("");
    setErrorBanner(null);
  }, []);

  const handleSelectSession = useCallback(
    (id: string) => {
      setActiveSessionId(id);
      const found = storedSessions.find((s) => s.id === id);
      setMessages(found ? found.messages : []);
    },
    [storedSessions]
  );

  const handleTogglePrivate = useCallback(async () => {
    try {
      const next = await invoke<boolean>("toggle_private_chat_cmd");
      setPrivateChat(Boolean(next));
      setNotice(next ? "Private chat enabled (history & memory paused)" : "Private chat disabled");
      appendLog(`Private chat ${next ? "enabled" : "disabled"}`);
    } catch (err) {
      setPrivateChat((p) => !p);
      appendLog(`Private chat toggle fallback: ${String(err)}`);
    }
  }, [appendLog]);

  const handleToggleBlindMode = useCallback(async () => {
    try {
      const next = await invoke<boolean>("toggle_blind_mode_cmd");
      setNotice(next ? "Blind mode enabled" : "Blind mode disabled");
    } catch (err) {
      setErrorBanner(String(err));
    }
  }, []);

  const handleCaptureSelection = useCallback(async () => {
    try {
      const [txt, win] = await invoke<[string, string]>("capture_selected_text_cmd");
      setSelText(txt);
      setSelWindow(win);
      setSelResult(null);
      setSelPopupOpen(true);
    } catch (err) {
      setErrorBanner(`Selection capture failed: ${String(err)}`);
    }
  }, []);

  // Send chat or handle slash commands
  const sendChatText = useCallback(
    async (rawText: string) => {
      const trimmed = rawText.trim();
      if (!trimmed || isThinking) return;

      // Local slash-command intercepts
      if (trimmed === "/memory") {
        setIsMemoryOpen(true);
        return;
      }
      if (trimmed === "/doctor") {
        setIsDoctorOpen(true);
        return;
      }
      if (trimmed === "/settings") {
        setIsSettingsOpen(true);
        return;
      }
      if (trimmed === "/briefing") {
        setActiveDrawer("briefing");
        return;
      }
      if (trimmed === "/alarms") {
        setActiveDrawer("alarms");
        return;
      }
      if (trimmed === "/voice") {
        setActiveDrawer("voice");
        return;
      }
      if (trimmed === "/private") {
        await handleTogglePrivate();
        return;
      }
      if (trimmed === "/yes" && cuConfirmation) {
        try {
          await invoke("confirm_tool_execution", { code: cuConfirmation.code });
          setCuConfirmation(null);
          setCuConfirmCodeInput("");
          setNotice("Tool execution confirmed");
          appendLog(`Confirmed tool ${cuConfirmation.tool_name}`);
        } catch (err) {
          setErrorBanner(String(err));
        }
        return;
      }

      const userMsg: ChatMessage = {
        id: `user-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        role: "user",
        text: trimmed,
        timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
      };

      const qLower = trimmed.toLowerCase();
      const inferredActivity =
        qLower.includes("weather") || qLower.includes("forecast") || qLower.includes("mausam")
          ? "Checking Open-Meteo..."
          : qLower.includes("memory") || qLower.startsWith("recall ") || qLower.startsWith("remember ")
            ? "Searching memory..."
            : qLower.includes("on my screen") || qLower.includes("screenshot")
              ? "Looking at your screen..."
              : qLower.startsWith("/yes ")
                ? "Running tool..."
                : null;
      setThinkingActivity(inferredActivity);
      setMessages((prev) => [...prev, userMsg]);
      setIsThinking(true);
      setErrorBanner(null);
      appendLog(`User: ${trimmed.slice(0, 80)}`);

      try {
        const result = await invoke<ChatTurnResult>("send_chat_message", {
          message: trimmed,
          ttsEngine: selectedTts,
        });

        if (result.served_backend) {
          setCurrentProviderModel(result.served_backend);
        }

        const memoriesUsed = result.memories_used?.map((m) => ({
          id: String(m.id),
          label: m.category || "memory",
          detail: m.text,
        }));

        const assistantMsg: ChatMessage = {
          id: `assistant-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          role: "assistant",
          text: result.response_text,
          emotion: result.emotion,
          servedBackend: result.served_backend,
          ttsEngine: result.tts_engine,
          suggestedAction: result.suggested_action,
          memoriesUsed,
          timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
        };
        setMessages((prev) => [...prev, assistantMsg]);
        appendLog(`Assistant (${result.served_backend || "ruby"}): ${result.response_text.slice(0, 80)}`);
      } catch (err) {
        setErrorBanner(String(err));
        appendLog(`Chat error: ${String(err)}`);
        setMessages((prev) => [
          ...prev,
          {
            id: `err-${Date.now()}`,
            role: "assistant",
            text: `Error: ${String(err)}`,
            emotion: "Error",
            timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
          },
        ]);
      } finally {
        setIsThinking(false);
        setThinkingActivity(null);
      }
    },
    [isThinking, selectedTts, cuConfirmation, handleTogglePrivate, appendLog]
  );

  const sendChatTextRef = useRef(sendChatText);
  sendChatTextRef.current = sendChatText;

  // Initial IPC loads & event listeners
  useEffect(() => {
    invoke<boolean>("is_first_run")
      .then((first) => {
        if (first) setIsWizardOpen(true);
      })
      .catch(() => {});

    invoke<boolean>("get_private_chat_cmd")
      .then((val) => setPrivateChat(Boolean(val)))
      .catch(() => {});

    invoke<
      | Array<{ name?: string; provider_id?: string; model?: string; model_name?: string; healthy?: boolean }>
      | { providers?: Array<{ provider_id?: string; model_name?: string; enabled?: boolean }> }
    >("get_provider_chain_status")
      .then((res) => {
        const list = Array.isArray(res) ? res : res?.providers ?? [];
        if (list.length > 0) {
          const mapped: ProviderOption[] = list.map((p) => {
            const id = ("provider_id" in p && p.provider_id) || ("name" in p && p.name) || "gemini-primary";
            const model = ("model_name" in p && p.model_name) || ("model" in p && p.model) || id;
            const healthy = ("enabled" in p ? p.enabled : undefined) ?? ("healthy" in p ? p.healthy : true) ?? true;
            return { id, name: id, model, isHealthy: healthy };
          });
          setProviders(mapped);
          setActiveProviderId(mapped[0].id);
          setCurrentProviderModel(mapped[0].model);
        }
      })
      .catch(() => {});

    invoke<RemoteStatus>("get_remote_status")
      .then(setRemoteStatus)
      .catch(() => {});

    invoke<ComputerUseStatus>("get_computer_use_status")
      .then((s) => {
        setCuIsActing(s.is_acting);
        setCuCurrentGoal(s.current_goal);
        if (s.recent_steps) setCuSteps(s.recent_steps);
      })
      .catch(() => {});

    invoke<BgJobItem[]>("list_background_jobs", { limit: 10 })
      .then(setBgJobs)
      .catch(() => {});

    invoke<MissionStatusPayload>("get_mission_mode_status")
      .then(setMissionStatus)
      .catch(() => {});

    invoke<{ status: string; transcript_entries: number }>("get_voice_live_status")
      .then((res) => setLiveStatus(res.status))
      .catch(() => {});

    invoke<Array<{ id: string; label: string; fire_at_utc: string; repeat_rule: string; status: string }>>("list_alarms")
      .then(setAlarmsList)
      .catch(() => {});

    invoke<Array<{ id: string; title: string; due_date: string | null; completed: boolean }>>("list_todos_cmd")
      .then(setTodosList)
      .catch(() => {});

    invoke<Array<{ id: string; text: string; kind: string; supersedes_text?: string | null }>>("list_proposals_cmd")
      .then((p) => Array.isArray(p) && setPendingProposals(p))
      .catch(() => {});

    invoke<{ status: "healthy" } | { status: "degraded"; reasons: string[] }>("get_storage_health")
      .then((h) => h && setStorageHealth(h))
      .catch(() => {});

    const unlisteners: Array<() => void> = [];

    listen<{ status: "healthy" } | { status: "degraded"; reasons: string[] }>(
      "storage_health_changed",
      (ev) => {
        if (ev.payload) {
          setStorageHealth(ev.payload);
          if (ev.payload.status === "degraded") {
            appendLog(`Storage degraded: ${ev.payload.reasons.join("; ")}`);
          }
        }
      }
    )
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<string>("console_notice", (ev) => {
      setNotice(ev.payload);
      appendLog(`Notice: ${ev.payload}`);
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<string>("toast_notification", (ev) => {
      setNotice(ev.payload);
      appendLog(`Toast: ${ev.payload}`);
      setTimeout(() => setNotice(null), 5000);
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ message: string }>("dictation_error", (ev) => {
      if (ev.payload?.message) {
        setErrorBanner(ev.payload.message);
        appendLog(`Dictation error: ${ev.payload.message}`);
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ text: string }>("dictation_chat_message", (ev) => {
      if (ev.payload?.text) {
        sendChatTextRef.current(ev.payload.text);
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ prompt: string; suggested_action: string }>("task_suggestion", (ev) => {
      if (ev.payload?.suggested_action) {
        setMessages((prev) => [
          ...prev,
          {
            id: `suggest-${Date.now()}`,
            role: "assistant",
            text: `Suggested action for "${ev.payload.prompt}":`,
            suggestedAction: ev.payload.suggested_action,
            timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
          },
        ]);
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ code: string; tool_name: string; description: string }>(
      "tool_confirmation_requested",
      (ev) => {
        setCuConfirmation(ev.payload);
        appendLog(`Confirmation requested: ${ev.payload.tool_name}`);
      }
    )
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ id: string; status: string; output: string | null }>("background_task_event", (ev) => {
      appendLog(`Background job ${ev.payload?.id ?? ""}: ${ev.payload?.status ?? ""}`);
      invoke<BgJobItem[]>("list_background_jobs", { limit: 10 })
        .then(setBgJobs)
        .catch(() => {});
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ task_id: string; goal: string; dry_run: boolean }>("computer_use_started", (ev) => {
      setCuIsActing(true);
      setCuCurrentGoal(ev.payload.goal);
      appendLog(`Computer use started: ${ev.payload.goal}`);
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ reason: string }>("computer_use_stopped", (ev) => {
      setCuIsActing(false);
      setCuCurrentGoal(null);
      appendLog(`Computer use stopped: ${ev.payload?.reason ?? "done"}`);
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ alarm: { id: string; label: string }; formatted_time: string }>("alarm_fired", (ev) => {
      if (ev.payload?.alarm) {
        setRingingAlarm({
          id: ev.payload.alarm.id,
          label: ev.payload.alarm.label,
          formatted_time: ev.payload.formatted_time,
        });
        appendLog(`Alarm fired: ${ev.payload.alarm.label}`);
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<MorningBriefingReport>("morning_briefing_ready", (ev) => {
      if (ev.payload) {
        setBriefingReport(ev.payload);
        setBriefingProgress(null);
        setActiveDrawer("briefing");
        appendLog("Morning briefing ready");
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<{ message: string }>("briefing_progress", (ev) => {
      if (ev.payload?.message) {
        setBriefingProgress(ev.payload.message);
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    listen<Array<{ id: string; text: string; kind: string; supersedes_text?: string | null }>>(
      "memory_proposals_updated",
      (ev) => {
        if (Array.isArray(ev.payload)) {
          setPendingProposals((prev) => [...ev.payload, ...prev]);
        }
      }
    )
      .then((u) => unlisteners.push(u))
      .catch(() => {});

    return () => {
      unlisteners.forEach((u) => u());
    };
  }, [appendLog]);

  // Global keyboard shortcuts (Ctrl+B, Ctrl+J, Ctrl+K, Ctrl+N, Escape)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setSidebarOpen((v) => !v);
      } else if (mod && e.key.toLowerCase() === "j") {
        e.preventDefault();
        setRightPanelOpen((v) => !v);
      } else if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if (mod && e.key.toLowerCase() === "n") {
        e.preventDefault();
        handleNewSession();
      } else if (e.key === "Escape") {
        if (paletteOpen) setPaletteOpen(false);
        else if (activeDrawer !== "none") setActiveDrawer("none");
        else if (isHelpOpen) setIsHelpOpen(false);
        else if (isNarrow && sidebarOpen) setSidebarOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleNewSession, paletteOpen, activeDrawer, isHelpOpen, isNarrow, sidebarOpen]);

  const handleSelectProvider = useCallback(
    async (providerId: string) => {
      setActiveProviderId(providerId);
      const found = providers.find((p) => p.id === providerId);
      if (found) setCurrentProviderModel(found.model);
      const orderedKeys = [
        providerId,
        ...providers.map((p) => p.id).filter((id) => id !== providerId),
      ];
      try {
        await invoke("update_provider_chain_order", { orderedKeys });
        setNotice(`Primary provider set to ${providerId}`);
      } catch (err) {
        setErrorBanner(`Failed to reorder providers: ${String(err)}`);
      }
    },
    [providers]
  );

  const handleStop = useCallback(() => {
    invoke("cancel_speech").catch(() => {});
    setIsThinking(false);
  }, []);

  const handleApproveInMessage = useCallback((msgId: string, approvalId: string, ok: boolean) => {
    setMessages((prev) =>
      prev.map((m) =>
        m.id === msgId
          ? {
              ...m,
              approvals: m.approvals?.map((a: ApprovalData) =>
                a.id === approvalId ? { ...a, state: ok ? "allowed" : "denied" } : a
              ),
            }
          : m
      )
    );
  }, []);

  const handleRunSuggestedAction = useCallback(
    async (_prompt: string, action: string) => {
      if (action === "computer_use") {
        setActiveDrawer("operator");
      } else if (action === "briefing") {
        setActiveDrawer("briefing");
      } else {
        await sendChatText(action);
      }
    },
    [sendChatText]
  );

  const handleDismissSuggestedAction = useCallback((messageId: string) => {
    setMessages((prev) =>
      prev.map((m) => (m.id === messageId ? { ...m, suggestedAction: undefined } : m))
    );
  }, []);

  const handleStartComputerUse = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (!cuGoal.trim()) return;
    try {
      await invoke("start_computer_use_task", { goal: cuGoal.trim(), dryRun: cuDryRun });
      setCuIsActing(true);
      setCuCurrentGoal(cuGoal.trim());
      setCuGoal("");
    } catch (err) {
      setErrorBanner(`Computer Use error: ${String(err)}`);
    }
  };

  const handleStartMission = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (!missionGoal.trim()) return;
    try {
      await invoke("start_mission_mode", {
        goal: missionGoal.trim(),
        workspaceRoot: missionWorkspace.trim(),
        dryRun: missionDryRun,
      });
      setNotice(`Mission started: ${missionGoal.trim()}`);
      setMissionGoal("");
      const st = await invoke<MissionStatusPayload>("get_mission_mode_status");
      setMissionStatus(st);
    } catch (err) {
      setErrorBanner(`Mission error: ${String(err)}`);
    }
  };

  const paletteItems: PaletteItem[] = useMemo(
    () => [
      { label: "New session", group: "Session", shortcut: "Ctrl+N", run: handleNewSession },
      { label: "Toggle sidebar", group: "View", shortcut: "Ctrl+B", run: () => setSidebarOpen((v) => !v) },
      { label: "Toggle right panel", group: "View", shortcut: "Ctrl+J", run: () => setRightPanelOpen((v) => !v) },
      { label: "Toggle theme", group: "View", run: toggleTheme },
      { label: "Open Memory", group: "Tools", run: () => setIsMemoryOpen(true) },
      { label: "Run System Doctor", group: "Tools", run: () => setIsDoctorOpen(true) },
      { label: "Open Settings", group: "Tools", run: () => setIsSettingsOpen(true) },
      { label: "Morning Briefing", group: "Drawers", run: () => setActiveDrawer("briefing") },
      { label: "Alarms & Todos", group: "Drawers", run: () => setActiveDrawer("alarms") },
      { label: "Operator & Background Jobs", group: "Drawers", run: () => setActiveDrawer("operator") },
      { label: "Mission Mode", group: "Drawers", run: () => setActiveDrawer("mission") },
      { label: "Voice Live", group: "Drawers", run: () => setActiveDrawer("voice") },
      { label: "Remote Control", group: "Drawers", run: () => setActiveDrawer("remote") },
      { label: "Toggle Private Chat", group: "Privacy", run: handleTogglePrivate },
      { label: "Toggle Blind Mode", group: "Privacy", run: handleToggleBlindMode },
      { label: "Toggle Awareness", group: "Privacy", run: () => setAwarenessOn((v) => !v) },
      { label: "Capture Selected Text", group: "Tools", run: handleCaptureSelection },
      { label: "Shortcuts & Help", group: "Help", run: () => setIsHelpOpen(true) },
    ],
    [handleNewSession, toggleTheme, handleTogglePrivate, handleToggleBlindMode, handleCaptureSelection]
  );

  const activeSessionTitle =
    sidebarSessions.find((s) => s.id === activeSessionId)?.title ?? "Ruby Console";

  const composerElement = (centered: boolean) => (
    <Composer
      running={isThinking}
      onSend={sendChatText}
      onStop={handleStop}
      value={inputText}
      setValue={setInputText}
      providers={providers}
      activeProviderId={activeProviderId}
      onSelectProvider={handleSelectProvider}
      privateMode={privateChat}
      onTogglePrivate={handleTogglePrivate}
      ttsEngine={selectedTts}
      ttsEngines={TTS_ENGINES}
      onSelectTts={setSelectedTts}
      centered={centered}
    />
  );

  const closeSidebarIfNarrow = () => {
    if (isNarrow) setSidebarOpen(false);
  };

  const sidebarNode = (
    <Sidebar
      sessions={sidebarSessions}
      activeId={activeSessionId}
      onSelect={(id) => {
        handleSelectSession(id);
        closeSidebarIfNarrow();
      }}
      onNew={() => {
        handleNewSession();
        closeSidebarIfNarrow();
      }}
      providerLabel={currentProviderModel}
      light={themeState.light}
      onToggleTheme={toggleTheme}
      onOpenPalette={() => {
        setPaletteOpen(true);
        closeSidebarIfNarrow();
      }}
      onOpenMemory={() => {
        setIsMemoryOpen(true);
        closeSidebarIfNarrow();
      }}
      onOpenSettings={() => {
        setIsSettingsOpen(true);
        closeSidebarIfNarrow();
      }}
      onOpenDoctor={() => {
        setIsDoctorOpen(true);
        closeSidebarIfNarrow();
      }}
      activeDrawer={activeDrawer}
      onOpenDrawer={(d) => {
        setActiveDrawer((prev) => (prev === d ? "none" : d));
        closeSidebarIfNarrow();
      }}
      awarenessOn={awarenessOn}
      onToggleAwareness={() => {
        setAwarenessOn((v) => !v);
        closeSidebarIfNarrow();
      }}
      onCaptureSelection={() => {
        handleCaptureSelection();
        closeSidebarIfNarrow();
      }}
      onOpenHelp={() => {
        setIsHelpOpen(true);
        closeSidebarIfNarrow();
      }}
    />
  );

  return (
    <div
      data-testid="console-shell"
      className="ruby-console-root relative flex h-screen w-screen overflow-hidden bg-bg text-fg font-sans antialiased"
    >
      {sidebarOpen &&
        (isNarrow ? (
          <div
            data-testid="sidebar-overlay"
            className="fixed inset-0 z-40 flex bg-black/45 backdrop-blur-[2px]"
            onClick={() => setSidebarOpen(false)}
          >
            <div onClick={(e) => e.stopPropagation()} className="h-full">
              {sidebarNode}
            </div>
          </div>
        ) : (
          sidebarNode
        ))}

      {/* Center workspace */}
      <div className="relative flex min-w-0 flex-1 flex-col bg-bg">
        {/* Compact 48px Header matching reference */}
        <header className="flex h-12 shrink-0 items-center justify-between border-b border-line bg-bg/85 px-3 backdrop-blur-md">
          <div className="flex min-w-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setSidebarOpen((v) => !v)}
              title="Toggle sidebar (Ctrl+B)"
              aria-label="Toggle sidebar"
              className="grid size-8 place-items-center rounded-lg text-muted transition hover:bg-hover hover:text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
            >
              <Menu size={16} />
            </button>
            {messages.length > 0 && (
              <span className="truncate text-[13px] font-medium text-fg">
                {activeSessionTitle}
              </span>
            )}
          </div>

          <button
            type="button"
            onClick={() => setRightPanelOpen((v) => !v)}
            title="Toggle inspector panel (Ctrl+J)"
            aria-label="Toggle right panel"
            className={`grid size-8 place-items-center rounded-lg transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55 ${
              rightPanelOpen ? "bg-elevated text-fg" : "text-muted hover:bg-hover hover:text-fg"
            }`}
          >
            <PanelRight size={15} />
          </button>
        </header>

        {/* Status / Alert Banners */}
        {storageHealth?.status === "degraded" && (
          <div
            role="alert"
            data-testid="storage-degraded-banner"
            className="flex items-center justify-between gap-2 border-b border-del/40 bg-del/10 px-4 py-2 text-[12px] text-del"
          >
            <span className="flex items-center gap-1.5">
              <ShieldAlert size={13} className="shrink-0" />
              <span>
                <strong>Storage degraded (in-memory only):</strong>{" "}
                {storageHealth.reasons.join("; ") || "Local SQLite database could not be opened."} Changes will not persist after restart.
              </span>
            </span>
          </div>
        )}

        {notice && (
          <div
            role="status"
            className="flex items-center justify-between gap-2 border-b border-line bg-elevated px-4 py-2 text-[12px] text-fg"
          >
            <span>{notice}</span>
            <button
              type="button"
              onClick={() => setNotice(null)}
              className="text-muted hover:text-fg"
              aria-label="Dismiss notice"
            >
              <X size={13} />
            </button>
          </div>
        )}

        {errorBanner && (
          <div
            role="alert"
            className="flex items-center justify-between gap-2 border-b border-del/40 bg-del/10 px-4 py-1.5 text-[12px] text-del"
          >
            <span className="flex items-center gap-1.5">
              <ShieldAlert size={13} /> {errorBanner}
            </span>
            <button
              type="button"
              onClick={() => setErrorBanner(null)}
              className="hover:opacity-80"
              aria-label="Dismiss error"
            >
              <X size={13} />
            </button>
          </div>
        )}

        {ringingAlarm && (
          <div
            role="dialog"
            aria-modal="true"
            aria-label="Ringing Alarm"
            className="fixed inset-0 z-50 grid place-items-center bg-black/55 backdrop-blur-[3px] p-4"
          >
            <div className="float-shadow rise w-full max-w-md rounded-2xl border border-line-strong bg-elevated p-5 space-y-4">
              <div className="flex items-center gap-2.5 text-warn font-medium text-[14px]">
                <Bell size={16} />
                <span>Alarm: {ringingAlarm.label}</span>
              </div>
              <div className="font-mono text-[12.5px] text-muted">
                Scheduled time: {ringingAlarm.formatted_time}
              </div>
              <div className="flex items-center justify-end gap-2 pt-1">
                <button
                  type="button"
                  onClick={async () => {
                    await invoke("snooze_alarm_cmd", { id: ringingAlarm.id, minutes: 5 }).catch(() => {});
                    setRingingAlarm(null);
                  }}
                  className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[12px] text-fg hover:bg-hover"
                >
                  Snooze 5m
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    await invoke("snooze_alarm_cmd", { id: ringingAlarm.id, minutes: 10 }).catch(() => {});
                    setRingingAlarm(null);
                  }}
                  className="rounded-lg border border-line bg-surface px-3 py-1.5 text-[12px] text-fg hover:bg-hover"
                >
                  Snooze 10m
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    await invoke("dismiss_alarm_cmd", { id: ringingAlarm.id }).catch(() => {});
                    setRingingAlarm(null);
                  }}
                  className="rounded-lg bg-accent px-3.5 py-1.5 text-[12px] font-medium text-bg hover:opacity-90"
                >
                  Dismiss
                </button>
              </div>
            </div>
          </div>
        )}

        {cuConfirmation && (
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-warn/40 bg-warn/10 px-4 py-2 text-[12px]">
            <div className="min-w-0 flex-1">
              <span className="font-mono font-medium text-warn">Confirm {cuConfirmation.tool_name}: </span>
              <span className="text-fg">{cuConfirmation.description}</span>
            </div>
            <div className="flex items-center gap-1.5">
              <input
                type="text"
                value={cuConfirmCodeInput}
                onChange={(e) => setCuConfirmCodeInput(e.target.value)}
                placeholder={`Code (${cuConfirmation.code})`}
                className="w-28 rounded-lg border border-line bg-surface px-2 py-1 font-mono text-[11.5px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
              />
              <button
                type="button"
                onClick={async () => {
                  try {
                    await invoke("confirm_tool_execution", { code: cuConfirmCodeInput.trim() || cuConfirmation.code });
                    setCuConfirmation(null);
                    setCuConfirmCodeInput("");
                    setNotice("Tool execution confirmed");
                  } catch (err) {
                    setErrorBanner(String(err));
                  }
                }}
                className="rounded-lg bg-accent px-2.5 py-1 text-[11.5px] font-medium text-bg hover:opacity-90"
              >
                Confirm
              </button>
              <button
                type="button"
                onClick={() => setCuConfirmation(null)}
                className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-[11.5px] text-muted hover:text-fg"
              >
                Cancel
              </button>
            </div>
          </div>
        )}

        {pendingProposals.length > 0 && (
          <div className="border-b border-line bg-surface px-4 py-2 text-[12px]">
            <div className="flex items-center justify-between gap-2">
              <span className="flex items-center gap-1.5 font-medium text-fg">
                <Brain size={13} className="text-accent" />
                Memory Proposal ({pendingProposals.length})
              </span>
              <span className="font-mono text-[11px] text-muted">{pendingProposals[0].kind}</span>
            </div>
            <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2">
              {editingProposalId === pendingProposals[0].id ? (
                <input
                  type="text"
                  value={editingProposalText}
                  onChange={(e) => setEditingProposalText(e.target.value)}
                  className="min-w-0 flex-1 rounded-lg border border-line bg-bg px-2.5 py-1 text-[12px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
                />
              ) : (
                <span className="min-w-0 flex-1 text-fg">{pendingProposals[0].text}</span>
              )}
              <div className="flex items-center gap-1.5">
                {editingProposalId === pendingProposals[0].id ? (
                  <button
                    type="button"
                    onClick={async () => {
                      const p = pendingProposals[0];
                      await invoke("accept_proposal_cmd", { proposalId: p.id, editedText: editingProposalText }).catch(() => {});
                      setPendingProposals((prev) => prev.slice(1));
                      setEditingProposalId(null);
                    }}
                    className="rounded-lg bg-accent px-2.5 py-1 text-[11px] font-medium text-bg"
                  >
                    Save
                  </button>
                ) : (
                  <>
                    <button
                      type="button"
                      onClick={async () => {
                        const p = pendingProposals[0];
                        await invoke("accept_proposal_cmd", { proposalId: p.id, editedText: null }).catch(() => {});
                        setPendingProposals((prev) => prev.slice(1));
                      }}
                      className="rounded-lg bg-accent px-2.5 py-1 text-[11px] font-medium text-bg"
                    >
                      Remember
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setEditingProposalId(pendingProposals[0].id);
                        setEditingProposalText(pendingProposals[0].text);
                      }}
                      className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-[11px] text-fg hover:bg-hover"
                    >
                      Edit
                    </button>
                  </>
                )}
                <button
                  type="button"
                  onClick={async () => {
                    const p = pendingProposals[0];
                    await invoke("reject_proposal_cmd", { proposalId: p.id }).catch(() => {});
                    setPendingProposals((prev) => prev.slice(1));
                  }}
                  className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-[11px] text-muted hover:text-fg"
                >
                  Dismiss
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const p = pendingProposals[0];
                    await invoke("suppress_proposal_cmd", { proposalId: p.id, pattern: p.text }).catch(() => {});
                    setPendingProposals((prev) => prev.slice(1));
                  }}
                  className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-[11px] text-del hover:bg-hover"
                >
                  Never ask
                </button>
              </div>
            </div>
          </div>
        )}

        {/* Active Drawer Overlay */}
        {activeDrawer !== "none" && (
          <div className="border-b border-line bg-panel px-4 py-3 text-[12.5px]">
            <div className="mb-2 flex items-center justify-between">
              <span className="font-mono text-[11px] uppercase tracking-wider text-muted">
                {activeDrawer}
              </span>
              <button
                type="button"
                onClick={() => setActiveDrawer("none")}
                className="rounded-md p-1 text-muted hover:bg-hover hover:text-fg"
                aria-label="Close drawer"
              >
                <X size={14} />
              </button>
            </div>

            {activeDrawer === "briefing" && (
              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-muted">
                    {briefingProgress ?? "Morning Briefing overview"}
                  </span>
                  <button
                    type="button"
                    onClick={async () => {
                      setBriefingProgress("Refreshing briefing…");
                      try {
                        const rep = await invoke<MorningBriefingReport>("run_morning_briefing_now", {
                          forceRefresh: true,
                        });
                        setBriefingReport(rep);
                      } catch (err) {
                        setErrorBanner(String(err));
                      } finally {
                        setBriefingProgress(null);
                      }
                    }}
                    className="rounded-lg bg-accent px-3 py-1 text-[11.5px] font-medium text-bg hover:opacity-90"
                  >
                    Refresh Briefing
                  </button>
                </div>
                <MorningBriefingCard
                  report={briefingReport}
                  progressText={briefingProgress}
                  onRefresh={async () => {
                    setBriefingProgress("Refreshing briefing…");
                    try {
                      const rep = await invoke<MorningBriefingReport>("run_morning_briefing_now", {
                        forceRefresh: true,
                      });
                      setBriefingReport(rep);
                    } catch (err) {
                      setErrorBanner(String(err));
                    } finally {
                      setBriefingProgress(null);
                    }
                  }}
                  onReadAloud={() => {
                    if (briefingReport?.top_priorities?.length) {
                      sendChatText("Read my morning briefing aloud.");
                    }
                  }}
                />
              </div>
            )}

            {activeDrawer === "alarms" && (
              <div className="grid gap-4 md:grid-cols-2">
                <div className="space-y-2">
                  <div className="flex items-center justify-between">
                    <span className="font-medium text-fg">Alarms</span>
                    <button
                      type="button"
                      onClick={async () =>
                        setAlarmsList(
                          await invoke<
                            Array<{ id: string; label: string; fire_at_utc: string; repeat_rule: string; status: string }>
                          >("list_alarms").catch(() => [])
                        )
                      }
                      className="rounded-lg border border-line bg-elevated px-2 py-0.5 text-[11px] text-fg hover:bg-hover"
                    >
                      Refresh
                    </button>
                  </div>
                  {alarmsList.length === 0 ? (
                    <p className="text-[12px] text-muted">No alarms scheduled.</p>
                  ) : (
                    <ul className="space-y-1.5">
                      {alarmsList.map((a) => (
                        <li
                          key={a.id}
                          className="flex items-center justify-between rounded-lg border border-line bg-surface px-2.5 py-1.5"
                        >
                          <span className="truncate text-fg">
                            {a.label} <span className="font-mono text-[11px] text-muted">{a.fire_at_utc}</span>
                          </span>
                          <button
                            type="button"
                            onClick={async () => {
                              await invoke("cancel_alarm_cmd", { id: a.id }).catch(() => {});
                              setAlarmsList(
                                await invoke<
                                  Array<{ id: string; label: string; fire_at_utc: string; repeat_rule: string; status: string }>
                                >("list_alarms").catch(() => [])
                              );
                            }}
                            className="text-[11px] text-del hover:underline"
                          >
                            Cancel
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>

                <div className="space-y-2">
                  <span className="font-medium text-fg">Todos</span>
                  <form
                    className="flex gap-1.5"
                    onSubmit={async (e) => {
                      e.preventDefault();
                      if (!newTodoTitle.trim()) return;
                      await invoke("add_todo_cmd", { title: newTodoTitle.trim(), dueDate: null }).catch(() => {});
                      setNewTodoTitle("");
                      setTodosList(
                        await invoke<Array<{ id: string; title: string; due_date: string | null; completed: boolean }>>(
                          "list_todos_cmd"
                        ).catch(() => [])
                      );
                    }}
                  >
                    <input
                      type="text"
                      value={newTodoTitle}
                      onChange={(e) => setNewTodoTitle(e.target.value)}
                      placeholder="Add a todo…"
                      className="min-w-0 flex-1 rounded-lg border border-line bg-surface px-2.5 py-1 text-[12px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
                    />
                    <button
                      type="submit"
                      className="rounded-lg bg-accent px-2.5 py-1 text-[11.5px] font-medium text-bg"
                    >
                      Add
                    </button>
                  </form>
                  <ul className="space-y-1">
                    {todosList.map((t) => (
                      <li
                        key={t.id}
                        className="flex items-center justify-between rounded-lg border border-line bg-surface px-2.5 py-1"
                      >
                        <label className="flex items-center gap-2 text-fg">
                          <input
                            type="checkbox"
                            checked={t.completed}
                            onChange={async (e) => {
                              await invoke("toggle_todo_cmd", { id: t.id, completed: e.target.checked }).catch(() => {});
                              setTodosList(
                                await invoke<Array<{ id: string; title: string; due_date: string | null; completed: boolean }>>(
                                  "list_todos_cmd"
                                ).catch(() => [])
                              );
                            }}
                          />
                          <span className={t.completed ? "line-through text-muted" : ""}>{t.title}</span>
                        </label>
                        <button
                          type="button"
                          onClick={async () => {
                            await invoke("delete_todo_cmd", { id: t.id }).catch(() => {});
                            setTodosList(
                              await invoke<Array<{ id: string; title: string; due_date: string | null; completed: boolean }>>(
                                "list_todos_cmd"
                              ).catch(() => [])
                            );
                          }}
                          className="text-[11px] text-muted hover:text-del"
                        >
                          Delete
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
              </div>
            )}

            {activeDrawer === "operator" && (
              <div className="space-y-3">
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => setActiveOperatorTab("live")}
                    className={`rounded-lg px-2.5 py-1 text-[11.5px] ${
                      activeOperatorTab === "live"
                        ? "bg-elevated text-fg border border-line-strong"
                        : "text-muted hover:text-fg"
                    }`}
                  >
                    Computer Use
                  </button>
                  <button
                    type="button"
                    onClick={() => setActiveOperatorTab("background")}
                    className={`rounded-lg px-2.5 py-1 text-[11.5px] ${
                      activeOperatorTab === "background"
                        ? "bg-elevated text-fg border border-line-strong"
                        : "text-muted hover:text-fg"
                    }`}
                  >
                    Background Jobs ({bgJobs.length})
                  </button>
                </div>

                {activeOperatorTab === "live" ? (
                  <form onSubmit={handleStartComputerUse} className="flex flex-wrap items-center gap-2">
                    <input
                      type="text"
                      value={cuGoal}
                      onChange={(e) => setCuGoal(e.target.value)}
                      placeholder="Computer-use goal…"
                      className="min-w-0 flex-1 rounded-lg border border-line bg-surface px-2.5 py-1.5 text-[12px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
                    />
                    <label className="flex items-center gap-1.5 text-[11.5px] text-muted">
                      <input
                        type="checkbox"
                        checked={cuDryRun}
                        onChange={(e) => setCuDryRun(e.target.checked)}
                      />
                      Dry run
                    </label>
                    <button
                      type="submit"
                      className="rounded-lg bg-accent px-3 py-1.5 text-[11.5px] font-medium text-bg"
                    >
                      Start
                    </button>
                    {cuIsActing && (
                      <button
                        type="button"
                        onClick={() => invoke("stop_computer_use_task").catch(() => {})}
                        className="rounded-lg border border-del/40 bg-del/10 px-3 py-1.5 text-[11.5px] text-del"
                      >
                        Stop
                      </button>
                    )}
                  </form>
                ) : (
                  <form
                    onSubmit={async (e) => {
                      e.preventDefault();
                      if (!bgGoal.trim()) return;
                      await invoke("submit_background_job", { goal: bgGoal.trim() }).catch(() => {});
                      setBgGoal("");
                      setBgJobs(await invoke<BgJobItem[]>("list_background_jobs", { limit: 10 }).catch(() => []));
                    }}
                    className="flex items-center gap-2"
                  >
                    <input
                      type="text"
                      value={bgGoal}
                      onChange={(e) => setBgGoal(e.target.value)}
                      placeholder="Background job goal…"
                      className="min-w-0 flex-1 rounded-lg border border-line bg-surface px-2.5 py-1.5 text-[12px] text-fg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/55"
                    />
                    <button
                      type="submit"
                      className="rounded-lg bg-accent px-3 py-1.5 text-[11.5px] font-medium text-bg"
                    >
                      Submit Job
                    </button>
                  </form>
                )}
              </div>
            )}

            {activeDrawer === "mission" && (
              <form onSubmit={handleStartMission} className="flex flex-wrap items-center gap-2">
                <input
                  type="text"
                  value={missionGoal}
                  onChange={(e) => setMissionGoal(e.target.value)}
                  placeholder="Mission goal…"
                  className="min-w-0 flex-1 rounded-lg border border-line bg-surface px-2.5 py-1.5 text-[12px] text-fg"
                />
                <input
                  type="text"
                  value={missionWorkspace}
                  onChange={(e) => setMissionWorkspace(e.target.value)}
                  placeholder="Workspace root"
                  className="w-44 rounded-lg border border-line bg-surface px-2.5 py-1.5 font-mono text-[11.5px] text-fg"
                />
                <label className="flex items-center gap-1.5 text-[11.5px] text-muted">
                  <input
                    type="checkbox"
                    checked={missionDryRun}
                    onChange={(e) => setMissionDryRun(e.target.checked)}
                  />
                  Dry run
                </label>
                <button
                  type="submit"
                  className="rounded-lg bg-accent px-3 py-1.5 text-[11.5px] font-medium text-bg"
                >
                  Start Mission
                </button>
                {missionStatus?.active && (
                  <button
                    type="button"
                    onClick={() => invoke("stop_mission_mode").catch(() => {})}
                    className="rounded-lg border border-del/40 bg-del/10 px-3 py-1.5 text-[11.5px] text-del"
                  >
                    Stop Mission
                  </button>
                )}
              </form>
            )}

            {activeDrawer === "voice" && (
              <div className="space-y-2">
                <div className="flex items-center gap-2">
                  <span className="font-mono text-[11.5px] text-muted">Status: {liveStatus}</span>
                  <button
                    type="button"
                    onClick={() => invoke("start_voice_live").then(() => setLiveStatus("starting")).catch(() => {})}
                    className="rounded-lg bg-accent px-2.5 py-1 text-[11.5px] font-medium text-bg"
                  >
                    Start Live
                  </button>
                  <button
                    type="button"
                    onClick={() => invoke("stop_voice_live").then(() => setLiveStatus("idle")).catch(() => {})}
                    className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-[11.5px] text-fg"
                  >
                    Stop Live
                  </button>
                  <button
                    type="button"
                    onClick={async () =>
                      setLiveTranscript(
                        await invoke<Array<{ text: string; is_final: boolean; timestamp_ms: number }>>(
                          "get_voice_live_transcript"
                        ).catch(() => [])
                      )
                    }
                    className="rounded-lg border border-line bg-elevated px-2.5 py-1 text-[11.5px] text-fg"
                  >
                    Refresh
                  </button>
                </div>
                {liveTranscript.length > 0 && (
                  <div className="max-h-24 overflow-y-auto rounded-lg border border-line bg-surface p-2 font-mono text-[11px] text-fg">
                    {liveTranscript.map((t, i) => (
                      <div key={i}>{t.text}</div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {activeDrawer === "remote" && (
              <div className="flex items-center justify-between">
                <div className="text-[12px] text-fg">
                  {remoteStatus?.paired
                    ? `Paired (User ${remoteStatus.paired_user_id ?? ""})`
                    : remoteStatus?.active_pairing_code
                      ? `Pairing code: ${remoteStatus.active_pairing_code}`
                      : "Remote control not paired"}
                </div>
                {remoteStatus?.paired && (
                  <button
                    type="button"
                    onClick={async () =>
                      setRemoteStatus(await invoke<RemoteStatus>("disconnect_remote").catch(() => null))
                    }
                    className="rounded-lg border border-del/40 bg-del/10 px-2.5 py-1 text-[11.5px] text-del"
                  >
                    Disconnect
                  </button>
                )}
              </div>
            )}
          </div>
        )}

        {/* Chat / Home View */}
        <Chat
          messages={messages}
          running={isThinking}
          activityLabel={cuIsActing ? "Running tool..." : thinkingActivity}
          onApprove={(id, ok) => {
            const msg = messages.find((m) => m.approvals?.some((a) => a.id === id));
            if (msg) handleApproveInMessage(msg.id, id, ok);
          }}
          onRunSuggestedAction={handleRunSuggestedAction}
          onDismissSuggestedAction={handleDismissSuggestedAction}
          onPick={sendChatText}
          onInspectFile={() => {
            setRightTab("code");
            setRightPanelOpen(true);
          }}
          heroComposer={composerElement(true)}
        />

        {/* Bottom Composer in conversation mode */}
        {messages.length > 0 && (
          <div className="shrink-0 px-5 pb-4 pt-2">
            <div className="mx-auto max-w-[684px]">
              {composerElement(false)}
            </div>
          </div>
        )}
      </div>

      {/* Right Inspector Panel */}
      {rightPanelOpen && (
        <RightPanel
          tab={rightTab}
          setTab={setRightTab}
          onClose={() => setRightPanelOpen(false)}
          cuIsActing={cuIsActing}
          cuCurrentGoal={cuCurrentGoal}
          cuSteps={cuSteps}
          onCancelComputerUse={() => invoke("stop_computer_use_task").catch(() => {})}
          missionActive={Boolean(missionStatus?.active)}
          missionSummary={missionStatus?.summary ?? null}
          onCancelMission={() => invoke("stop_mission_mode").catch(() => {})}
          bgJobs={bgJobs}
          onCancelBgJob={(id) => invoke("cancel_background_job", { id }).catch(() => {})}
          onViewBgJobLogs={async (job) => {
            try {
              const lines = await invoke<string[]>("get_background_job_logs", { id: job.id });
              setSelectedJobLogs({
                id: job.id,
                goal: job.goal,
                lines: Array.isArray(lines) ? lines : [],
              });
              setRightTab("logs");
              setRightPanelOpen(true);
            } catch (err) {
              setErrorBanner(`Failed to load job logs: ${String(err)}`);
            }
          }}
          selectedJobLogs={selectedJobLogs}
          onClearJobLogs={() => setSelectedJobLogs(null)}
          artifacts={codeArtifacts}
          selectedArtifactId={selectedArtifactId}
          onSelectArtifact={setSelectedArtifactId}
          logs={logs}
          onClearLogs={() => setLogs([])}
        />
      )}

      {/* Command Palette */}
      {paletteOpen && (
        <CommandPalette items={paletteItems} onClose={() => setPaletteOpen(false)} />
      )}

      {/* Selected Text Popup */}
      {selPopupOpen && (
        <div
          role="dialog"
          aria-modal="true"
          className="fixed inset-0 z-50 grid place-items-center bg-black/55 backdrop-blur-sm p-4"
        >
          <div className="float-shadow w-full max-w-lg rounded-2xl border border-line-strong bg-elevated p-5 space-y-3">
            <div className="flex items-center justify-between">
              <span className="text-[13px] font-medium text-fg">
                Selected Text {selWindow ? `(${selWindow})` : ""}
              </span>
              <button
                type="button"
                onClick={() => setSelPopupOpen(false)}
                className="text-muted hover:text-fg"
              >
                <X size={15} />
              </button>
            </div>
            <div className="max-h-32 overflow-y-auto rounded-lg border border-line bg-surface p-2.5 text-[12px] text-fg">
              {selText}
            </div>
            <div className="flex flex-wrap gap-1.5">
              {[
                { label: "Summarize", action: "summarize" },
                { label: "Explain", action: "explain" },
                { label: "Rewrite", action: "rewrite" },
                { label: "Fix grammar", action: "fix_grammar" },
              ].map((item) => (
                <button
                  key={item.action}
                  type="button"
                  disabled={selBusy}
                  onClick={async () => {
                    setSelBusy(true);
                    try {
                      const res = await invoke<{ output_text: string; can_replace: boolean }>(
                        "run_selected_text_action_cmd",
                        { action: item.action, selectedText: selText, sourceWindow: selWindow }
                      );
                      setSelResult(res);
                    } catch (err) {
                      setErrorBanner(String(err));
                    } finally {
                      setSelBusy(false);
                    }
                  }}
                  className="rounded-lg border border-line bg-surface px-2.5 py-1 text-[11.5px] text-fg hover:bg-hover disabled:opacity-50"
                >
                  {item.label}
                </button>
              ))}
            </div>
            {selResult && (
              <div className="space-y-2 rounded-lg border border-line bg-surface p-3 text-[12px] text-fg">
                <div>{selResult.output_text}</div>
                {selResult.can_replace && (
                  <button
                    type="button"
                    onClick={async () => {
                      await invoke("replace_selected_text_cmd", { text: selResult.output_text }).catch(() => {});
                      setSelPopupOpen(false);
                    }}
                    className="rounded-lg bg-accent px-3 py-1 text-[11.5px] font-medium text-bg"
                  >
                    Replace Selection
                  </button>
                )}
              </div>
            )}
          </div>
        </div>
      )}

      {/* Help Modal */}
      {isHelpOpen && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Keyboard Shortcuts"
          className="fixed inset-0 z-50 grid place-items-center bg-black/55 backdrop-blur-sm p-4"
          onClick={() => setIsHelpOpen(false)}
        >
          <div
            data-testid="console-help-panel"
            onClick={(e) => e.stopPropagation()}
            className="float-shadow w-full max-w-md rounded-2xl border border-line-strong bg-elevated p-5 space-y-3"
          >
            <div className="flex items-center justify-between">
              <h2 className="text-[14px] font-medium text-fg">Shortcuts & Dictation</h2>
              <button
                type="button"
                onClick={() => setIsHelpOpen(false)}
                className="text-muted hover:text-fg"
              >
                <X size={15} />
              </button>
            </div>
            <div className="space-y-1.5 text-[12.5px] text-fg">
              <div className="flex justify-between"><span>Command Palette</span><kbd className="font-mono text-muted">Ctrl+K</kbd></div>
              <div className="flex justify-between"><span>Toggle Sidebar</span><kbd className="font-mono text-muted">Ctrl+B</kbd></div>
              <div className="flex justify-between"><span>Toggle Inspector Panel</span><kbd className="font-mono text-muted">Ctrl+J</kbd></div>
              <div className="flex justify-between"><span>New Session</span><kbd className="font-mono text-muted">Ctrl+N</kbd></div>
              <div className="flex justify-between"><span>Slash Commands</span><kbd className="font-mono text-muted">/memory, /doctor, /settings, /private</kbd></div>
            </div>
            <div className="border-t border-line pt-2.5 space-y-1 text-[12px] text-muted">
              <div><strong className="text-fg">External App Focused:</strong> Hold Ctrl+Win to dictate and paste into any app.</div>
              <div><strong className="text-fg">Ruby Console Focused:</strong> Hold Ctrl+Win to send dictation directly to chat.</div>
            </div>
          </div>
        </div>
      )}

      {/* Existing Modals / Panels */}
      <SettingsPanel
        isOpen={isSettingsOpen}
        onClose={() => setIsSettingsOpen(false)}
      />
      <MemoryPanel isOpen={isMemoryOpen} onClose={() => setIsMemoryOpen(false)} />
      <DoctorModal isOpen={isDoctorOpen} onClose={() => setIsDoctorOpen(false)} />
      <SetupWizard isOpen={isWizardOpen} onComplete={() => setIsWizardOpen(false)} />
    </div>
  );
};
