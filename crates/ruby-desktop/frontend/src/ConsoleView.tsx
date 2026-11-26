import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import "./theme.css";
import { ConsoleMarkdown } from "./ConsoleMarkdown";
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

export interface MessageItem {
  id: string;
  role: "user" | "assistant";
  text: string;
  emotion?: string;
  servedBackend?: string;
  ttsEngine?: string;
  suggestedAction?: string;
  memoriesUsed?: MemoryEntryItem[];
  timestamp: string;
}

export interface ComputerStepItem {
  step: number;
  timestamp: string;
  action_type: string;
  coordinates: [number, number] | null;
  target_window_title: string;
  status: string;
}

export interface ComputerUseStatus {
  is_acting: boolean;
  current_goal: string | null;
  step_count: number;
  dry_run: boolean;
  recent_steps: ComputerStepItem[];
}

export interface BgJobItem {
  id: string;
  goal: string;
  status: string;
  created_at: string;
  output: string | null;
}

export interface MissionStatusPayload {
  active: boolean;
  summary?: {
    mission_id: string;
    goal: string;
    total_steps: number;
    elapsed_seconds: number;
    final_status: string;
    skipped_destructive_count: number;
  } | null;
}

interface ConsoleViewProps {
  initialMessages?: MessageItem[];
}

const MAX_TEXTAREA_LINES = 6;

export const ConsoleView: React.FC<ConsoleViewProps> = ({ initialMessages }) => {
  // Notices & Modals
  const [notice, setNotice] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [isSettingsOpen, setIsSettingsOpen] = useState(false);
  const [isDoctorOpen, setIsDoctorOpen] = useState(false);
  const [isWizardOpen, setIsWizardOpen] = useState(false);
  const [isHelpOpen, setIsHelpOpen] = useState(false);
  const [activeDrawer, setActiveDrawer] = useState<
    "none" | "alarms" | "briefing" | "operator" | "mission" | "voice" | "remote"
  >("none");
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

  // Chat state
  const [messages, setMessages] = useState<MessageItem[]>(
    initialMessages ?? [
      {
        id: "welcome-1",
        role: "assistant",
        text: "Good day. I am Ruby, your desktop companion. Type a request below, or hold **Ctrl+Win** to dictate (pastes into focused apps, or sends straight to chat when this console is focused).",
        emotion: "Neutral",
        servedBackend: "gemini-3.8-flash",
        ttsEngine: "Edge-TTS",
        timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
      },
    ]
  );
  const [inputText, setInputText] = useState("");
  const [isThinking, setIsThinking] = useState(false);
  const [selectedTts, setSelectedTts] = useState("Edge-TTS");
  const [currentProviderModel, setCurrentProviderModel] = useState("gemini-primary/gemini-3.8-flash");
  const [pendingSuggestion, setPendingSuggestion] = useState<{
    prompt: string;
    action: string;
  } | null>(null);

  // Scroll state
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const [isUserScrolledUp, setIsUserScrolledUp] = useState(false);
  const prevScrollHeightRef = useRef<number>(0);
  const prevFirstIdRef = useRef<string | null>(messages[0]?.id ?? null);

  // Operator (Computer Use + Background)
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
  const [selectedJobLogs, setSelectedJobLogs] = useState<{ id: string; logs: string[] } | null>(null);

  // Mission Mode
  const [missionGoal, setMissionGoal] = useState("");
  const [missionWorkspace, setMissionWorkspace] = useState("D:\\projects");
  const [missionDryRun, setMissionDryRun] = useState(true);
  const [missionStatus, setMissionStatus] = useState<MissionStatusPayload | null>(null);

  // Voice Live & Remote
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
  const [isMemoryOpen, setIsMemoryOpen] = useState<boolean>(false);
  const [privateChat, setPrivateChat] = useState<boolean>(false);
  const [pendingProposals, setPendingProposals] = useState<
    Array<{ id: string; text: string; kind: string; supersedes_text?: string | null }>
  >([]);
  const [editingProposalId, setEditingProposalId] = useState<string | null>(null);
  const [editingProposalText, setEditingProposalText] = useState<string>("");

  // ── Scroll Management ─────────────────────────────────────────────────────
  const handleScroll = useCallback(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    const distFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    setIsUserScrolledUp(distFromBottom > 24);
  }, []);

  useLayoutEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;

    const currentFirstId = messages[0]?.id ?? null;
    const prependedAboveFold =
      prevFirstIdRef.current !== null &&
      currentFirstId !== null &&
      currentFirstId !== prevFirstIdRef.current &&
      prevScrollHeightRef.current > 0;

    if (prependedAboveFold) {
      // Preserve reading position when messages arrive above the fold
      const delta = el.scrollHeight - prevScrollHeightRef.current;
      if (delta > 0) {
        el.scrollTop += delta;
      }
    } else if (!isUserScrolledUp) {
      // Stick to bottom while streaming/new messages arrive unless user scrolled up
      el.scrollTop = el.scrollHeight;
    }

    prevScrollHeightRef.current = el.scrollHeight;
    prevFirstIdRef.current = currentFirstId;
  }, [messages, isThinking, isUserScrolledUp]);

  const jumpToLatest = () => {
    const el = scrollContainerRef.current;
    if (!el) return;
    el.scrollTop = el.scrollHeight;
    setIsUserScrolledUp(false);
  };

  // Auto-grow textarea up to 6 lines
  useEffect(() => {
    const ta = textareaRef.current;
    if (!ta) return;
    ta.style.height = "auto";
    const lineHeight = 20;
    const maxHeight = lineHeight * MAX_TEXTAREA_LINES + 16;
    ta.style.height = `${Math.min(ta.scrollHeight, maxHeight)}px`;
    ta.style.overflowY = ta.scrollHeight > maxHeight ? "auto" : "hidden";
  }, [inputText]);

  // ── IPC & Listeners ───────────────────────────────────────────────────────
  const sendChatText = useCallback(
    async (text: string) => {
      const trimmed = text.trim();
      if (!trimmed || isThinking) return;

      const userMsg: MessageItem = {
        id: `user-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        role: "user",
        text: trimmed,
        timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
      };

      setMessages((prev) => [...prev, userMsg]);
      setIsThinking(true);
      setErrorBanner(null);

      try {
        const result = await invoke<ChatTurnResult>("send_chat_message", {
          message: trimmed,
          ttsEngine: selectedTts,
        });

        if (result.served_backend) {
          setCurrentProviderModel(result.served_backend);
        }
        if (result.suggested_action) {
          setPendingSuggestion({ prompt: trimmed, action: result.suggested_action });
        }

        const assistantMsg: MessageItem = {
          id: `assistant-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          role: "assistant",
          text: result.response_text,
          emotion: result.emotion,
          servedBackend: result.served_backend,
          ttsEngine: result.tts_engine,
          suggestedAction: result.suggested_action,
          memoriesUsed: result.memories_used,
          timestamp: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
        };
        setMessages((prev) => [...prev, assistantMsg]);
      } catch (err) {
        setErrorBanner(String(err));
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
      }
    },
    [isThinking, selectedTts]
  );

  useEffect(() => {
    invoke<boolean>("is_first_run")
      .then((first) => {
        if (first) setIsWizardOpen(true);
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

    const unlisteners: Array<() => void> = [];

    listen<string>("console_notice", (ev) => setNotice(ev.payload)).then((u) => unlisteners.push(u)).catch(() => {});
    listen<string>("toast_notification", (ev) => {
      setNotice(ev.payload);
      setTimeout(() => setNotice(null), 5000);
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<{ message: string }>("dictation_error", (ev) => {
      if (ev.payload?.message) setErrorBanner(ev.payload.message);
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<{ text: string }>("dictation_chat_message", (ev) => {
      if (ev.payload?.text) {
        sendChatText(ev.payload.text);
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<{ prompt: string; suggested_action: string }>("task_suggestion", (ev) => {
      if (ev.payload?.suggested_action) {
        setPendingSuggestion({
          prompt: ev.payload.prompt,
          action: ev.payload.suggested_action,
        });
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<{ code: string; tool_name: string; description: string }>(
      "tool_confirmation_requested",
      (ev) => setCuConfirmation(ev.payload)
    )
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<{ id: string; status: string; output: string | null }>("background_task_event", () => {
      invoke<BgJobItem[]>("list_background_jobs", { limit: 10 })
        .then(setBgJobs)
        .catch(() => {});
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<{ task_id: string; goal: string; dry_run: boolean }>("computer_use_started", (ev) => {
      setCuIsActing(true);
      setCuCurrentGoal(ev.payload.goal);
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<{ reason: string }>("computer_use_stopped", () => {
      setCuIsActing(false);
      setCuCurrentGoal(null);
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
      }
    })
      .then((u) => unlisteners.push(u))
      .catch(() => {});
    listen<MorningBriefingReport>("morning_briefing_ready", (ev) => {
      if (ev.payload) {
        setBriefingReport(ev.payload);
        setBriefingProgress(null);
        setActiveDrawer("briefing");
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

    invoke<Array<{ id: string; label: string; fire_at_utc: string; repeat_rule: string; status: string }>>("list_alarms")
      .then(setAlarmsList)
      .catch(() => {});
    invoke<Array<{ id: string; title: string; due_date: string | null; completed: boolean }>>("list_todos_cmd")
      .then(setTodosList)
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
    invoke<Array<{ id: string; text: string; kind: string; supersedes_text?: string | null }>>("list_proposals_cmd")
      .then((p) => Array.isArray(p) && setPendingProposals(p))
      .catch(() => {});

    return () => {
      unlisteners.forEach((u) => u());
    };
  }, [sendChatText]);

  const handleComposerKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      const text = inputText;
      setInputText("");
      sendChatText(text);
    }
  };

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

  return (
    <div
      data-testid="console-shell"
      style={{
        height: "100vh",
        minWidth: 320,
        minHeight: 240,
        display: "flex",
        flexDirection: "column",
        overflow: "hidden",
        backgroundColor: "var(--bg-canvas)",
        color: "var(--text-primary)",
        fontFamily: "var(--font-sans)",
      }}
    >
      {/* ── Fixed Header ──────────────────────────────────────────────────── */}
      <header
        data-testid="console-header"
        style={{
          flexShrink: 0,
          display: "flex",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "0.5rem",
          padding: "0.625rem 1rem",
          backgroundColor: "var(--bg-surface)",
          borderBottom: "1px solid var(--border-hairline)",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: "0.75rem", flexWrap: "wrap" }}>
          <h1
            style={{
              fontFamily: "var(--font-display)",
              fontSize: "1.35rem",
              fontWeight: 400,
              margin: 0,
              lineHeight: 1,
            }}
          >
            Ruby Editorial Console
          </h1>
          <span
            data-testid="provider-badge"
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--accent-safe-bg)",
              color: "var(--accent-safe)",
              padding: "0.125rem 0.625rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              fontWeight: 600,
            }}
          >
            {currentProviderModel}
          </span>
          <select
            aria-label="TTS Engine"
            value={selectedTts}
            onChange={(e) => setSelectedTts(e.target.value)}
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--bg-surface)",
              padding: "0.125rem 0.5rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              color: "var(--text-primary)",
            }}
          >
            <option value="Edge-TTS">Edge-TTS</option>
            <option value="Gemini-TTS">Gemini-TTS</option>
            <option value="WindowsSpeech">Windows Speech</option>
            <option value="none">Silent</option>
          </select>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: "0.375rem", flexWrap: "wrap" }}>
          {(["alarms", "briefing", "operator", "mission", "voice", "remote"] as const).map((tab) => {
            const active = activeDrawer === tab;
            return (
              <button
                key={tab}
                type="button"
                onClick={() => setActiveDrawer(active ? "none" : tab)}
                style={{
                  borderRadius: "9999px",
                  border: "1px solid var(--border-hairline)",
                  backgroundColor: active  ? "var(--bg-ink)" : "var(--bg-surface)",
                  color: active  ? "var(--text-on-ink)" : "var(--text-primary)",
                  padding: "0.25rem 0.625rem",
                  fontFamily: "var(--font-mono)",
                  fontSize: "11px",
                  textTransform: "uppercase",
                  cursor: "pointer",
                }}
              >
                {tab}
              </button>
            );
          })}
          <button
            type="button"
            onClick={() => setIsHelpOpen((v) => !v)}
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--border-hairline)",
              backgroundColor: isHelpOpen  ? "var(--bg-ink)" : "var(--bg-surface)",
              color: isHelpOpen  ? "var(--text-on-ink)" : "var(--text-primary)",
              padding: "0.25rem 0.625rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            Help
          </button>
          <button
            type="button"
            onClick={() => setIsDoctorOpen(true)}
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--bg-surface)",
              color: "var(--text-primary)",
              padding: "0.25rem 0.625rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            Doctor
          </button>
          <button
            type="button"
            onClick={async () => {
              try {
                const next = await invoke<boolean>("toggle_blind_mode_cmd");
                setAwarenessOn(next);
              } catch (e) {
                setErrorBanner(String(e));
              }
            }}
            data-testid="awareness-toggle"
            style={{
              borderRadius: "9999px",
              border: `1px solid ${awarenessOn ? "var(--accent-safe)" : "var(--accent-risk)"}`,
              backgroundColor: awarenessOn ? "var(--accent-safe-bg)" : "var(--accent-risk-bg)",
              color: awarenessOn ? "var(--accent-safe)" : "var(--accent-risk)",
              padding: "0.25rem 0.625rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            {awarenessOn ? "Awareness ON" : "Awareness OFF (Blind)"}
          </button>
          <button
            type="button"
            onClick={async () => {
              setSelPopupOpen(true);
              setSelResult(null);
              try {
                const [txt, win] = await invoke<[string, string]>("capture_selected_text_cmd");
                setSelText(txt);
                setSelWindow(win);
              } catch (e) {
                setSelText("");
                setSelWindow("");
                setErrorBanner(String(e));
              }
            }}
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--bg-surface)",
              color: "var(--text-primary)",
              padding: "0.25rem 0.625rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            Selection
          </button>
          <button
            type="button"
            onClick={async () => {
              try {
                const next = await invoke<boolean>("toggle_private_chat_cmd");
                setPrivateChat(next);
              } catch {
                setPrivateChat((p) => !p);
              }
            }}
            data-testid="private-chat-toggle"
            style={{
              borderRadius: "9999px",
              border: `1px solid ${privateChat ? "var(--accent-warn)" : "var(--border-hairline)"}`,
              backgroundColor: privateChat ? "var(--accent-warn-bg)" : "var(--bg-surface)",
              color: privateChat ? "var(--accent-warn)" : "var(--text-primary)",
              padding: "0.25rem 0.625rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            {privateChat ? "Private chat ON" : "Private chat OFF"}
          </button>
          <button
            type="button"
            onClick={() => setIsMemoryOpen(true)}
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--bg-surface)",
              color: "var(--text-primary)",
              padding: "0.25rem 0.625rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            Memory
          </button>
          <button
            type="button"
            onClick={() => setIsSettingsOpen(true)}
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--bg-ink)",
              backgroundColor: "var(--bg-ink)",
              color: "var(--text-on-ink)",
              padding: "0.25rem 0.75rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            Settings
          </button>
        </div>
      </header>

      {/* ── Notices & Error Banners (non-scrolling) ───────────────────────── */}
      {notice && (
        <div
          role="status"
          style={{
            flexShrink: 0,
            padding: "0.375rem 1rem",
            backgroundColor: "var(--accent-safe-bg)",
            borderBottom: "1px solid var(--border-hairline)",
            fontFamily: "var(--font-mono)",
            fontSize: "11px",
            color: "var(--accent-safe)",
            display: "flex",
            justifyContent: "space-between",
          }}
        >
          <span>{notice}</span>
          <button type="button" onClick={() => setNotice(null)} style={{ background: "none", border: "none", cursor: "pointer" }}>
            ×
          </button>
        </div>
      )}
      {errorBanner && (
        <div
          role="alert"
          data-testid="console-error-banner"
          style={{
            flexShrink: 0,
            padding: "0.375rem 1rem",
            backgroundColor: "var(--accent-risk-bg)",
            borderBottom: "1px solid var(--border-hairline)",
            fontFamily: "var(--font-mono)",
            fontSize: "11px",
            color: "var(--accent-risk)",
            display: "flex",
            justifyContent: "space-between",
          }}
        >
          <span>{errorBanner}</span>
          <button type="button" onClick={() => setErrorBanner(null)} style={{ background: "none", border: "none", cursor: "pointer" }}>
            ×
          </button>
        </div>
      )}

      {/* ── Active Ringing Alarm Banner (Dismiss / Snooze 5m / 10m) ───────── */}
      {ringingAlarm && (
        <div
          role="alertdialog"
          data-testid="alarm-ringing-banner"
          style={{
            flexShrink: 0,
            padding: "0.625rem 1rem",
            backgroundColor: "var(--accent-warn-bg)",
            borderBottom: "1px solid var(--accent-warn)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: "0.75rem",
            flexWrap: "wrap",
          }}
        >
          <span style={{ fontFamily: "var(--font-mono)", fontSize: "12px", fontWeight: 600, color: "var(--accent-warn)" }}>
            ALARM RINGING: {ringingAlarm.label} ({ringingAlarm.formatted_time})
          </span>
          <div style={{ display: "flex", gap: "0.375rem" }}>
            <button
              type="button"
              onClick={async () => {
                await invoke("snooze_alarm_cmd", { id: ringingAlarm.id, minutes: 5 }).catch(() => {});
                setRingingAlarm(null);
              }}
              style={{ borderRadius: "9999px", border: "1px solid var(--accent-warn)", backgroundColor: "var(--bg-surface)", color: "var(--accent-warn)", padding: "0.25rem 0.65rem", fontFamily: "var(--font-mono)", fontSize: "11px", cursor: "pointer" }}
            >
              Snooze 5m
            </button>
            <button
              type="button"
              onClick={async () => {
                await invoke("snooze_alarm_cmd", { id: ringingAlarm.id, minutes: 10 }).catch(() => {});
                setRingingAlarm(null);
              }}
              style={{ borderRadius: "9999px", border: "1px solid var(--accent-warn)", backgroundColor: "var(--bg-surface)", color: "var(--accent-warn)", padding: "0.25rem 0.65rem", fontFamily: "var(--font-mono)", fontSize: "11px", cursor: "pointer" }}
            >
              Snooze 10m
            </button>
            <button
              type="button"
              onClick={async () => {
                await invoke("dismiss_alarm_cmd", { id: ringingAlarm.id }).catch(() => {});
                setRingingAlarm(null);
              }}
              style={{ borderRadius: "9999px", border: "none", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", padding: "0.25rem 0.75rem", fontFamily: "var(--font-mono)", fontSize: "11px", cursor: "pointer" }}
            >
              Dismiss
            </button>
          </div>
        </div>
      )}

      {/* ── Optional Help Card (B3 Dictation Modes Documentation) ─────────── */}
      {isHelpOpen && (
        <section
          data-testid="console-help-panel"
          style={{
            flexShrink: 0,
            padding: "0.75rem 1rem",
            backgroundColor: "var(--bg-surface)",
            borderBottom: "1px solid var(--border-hairline)",
            fontSize: "12px",
          }}
        >
          <strong style={{ fontFamily: "var(--font-mono)", textTransform: "uppercase", fontSize: "11px" }}>
            Dictation Modes (Ctrl+Win)
          </strong>
          <ul style={{ margin: "0.35rem 0 0", paddingLeft: "1.25rem", color: "var(--text-muted)" }}>
            <li>
              <strong>External App Focused:</strong> Holding <code>Ctrl+Win</code> transcribes speech only and pastes/types it directly into the focused app (Notepad, browser, IDE).
            </li>
            <li>
              <strong>Ruby Console Focused:</strong> Holding <code>Ctrl+Win</code> while this console is active sends your spoken transcript straight to Ruby chat and speaks the reply.
            </li>
            <li>
              <strong>Cancel / Kill Switch:</strong> Press <code>Esc</code> to cancel dictation, or hold <code>Esc</code> for 1.2s for the global kill switch.
            </li>
          </ul>
        </section>
      )}

      {/* ── Optional Side/Top Drawer (Operator / Mission / Voice / Remote) ── */}
      {activeDrawer !== "none" && (
        <section
          data-testid="console-drawer"
          style={{
            flexShrink: 0,
            maxHeight: "48vh",
            overflowY: "auto",
            padding: "0.75rem 1rem",
            backgroundColor: "var(--bg-surface)",
            borderBottom: "1px solid var(--border-hairline)",
          }}
        >
          {activeDrawer === "briefing" && (
            <MorningBriefingCard
              report={briefingReport}
              progressText={briefingProgress}
              onRefresh={async () => {
                setBriefingProgress("Checking inboxes & calendars...");
                const rep = await invoke<MorningBriefingReport>("run_morning_briefing_now", { forceRefresh: true });
                setBriefingReport(rep);
                setBriefingProgress(null);
              }}
              onReadAloud={() => {
                sendChatText("read my briefing");
              }}
            />
          )}

          {activeDrawer === "alarms" && (
            <div style={{ display: "flex", flexDirection: "column", gap: "0.75rem" }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <strong style={{ fontFamily: "var(--font-mono)", fontSize: "11px", textTransform: "uppercase" }}>
                  Alarms &amp; Reminders ({alarmsList.length})
                </strong>
                <button
                  type="button"
                  onClick={async () => setAlarmsList(await invoke("list_alarms"))}
                  style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.15rem 0.6rem", fontSize: "11px", fontFamily: "var(--font-mono)" }}
                >
                  Refresh
                </button>
              </div>
              {alarmsList.length === 0 ? (
                <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>No active alarms. Try &ldquo;set an alarm for 4 pm&rdquo;.</span>
              ) : (
                alarmsList.map((a) => (
                  <div key={a.id} style={{ display: "flex", justifyContent: "space-between", fontSize: "12px", borderTop: "1px solid var(--border-hairline)", paddingTop: "0.25rem" }}>
                    <span>
                      <strong>{a.label}</strong> — {new Date(a.fire_at_utc).toLocaleString()} ({a.repeat_rule}, {a.status})
                    </span>
                    <button
                      type="button"
                      onClick={async () => {
                        await invoke("cancel_alarm_cmd", { id: a.id });
                        setAlarmsList(await invoke("list_alarms"));
                      }}
                      style={{ borderRadius: "9999px", border: "1px solid var(--accent-risk)", color: "var(--accent-risk)", backgroundColor: "var(--bg-surface)", padding: "0.1rem 0.5rem", fontSize: "10px" }}
                    >
                      Cancel
                    </button>
                  </div>
                ))
              )}

              <div style={{ borderTop: "1px solid var(--border-hairline)", paddingTop: "0.5rem" }}>
                <strong style={{ fontFamily: "var(--font-mono)", fontSize: "11px", textTransform: "uppercase" }}>
                  Ruby To-Dos ({todosList.length})
                </strong>
                <form
                  onSubmit={async (e) => {
                    e.preventDefault();
                    if (!newTodoTitle.trim()) return;
                    await invoke("add_todo_cmd", { title: newTodoTitle.trim(), dueDate: null });
                    setNewTodoTitle("");
                    setTodosList(await invoke("list_todos_cmd"));
                  }}
                  style={{ display: "flex", gap: "0.5rem", marginTop: "0.35rem" }}
                >
                  <input
                    value={newTodoTitle}
                    onChange={(e) => setNewTodoTitle(e.target.value)}
                    placeholder="Add a local to-do..."
                    style={{ flex: 1, border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.3rem 0.6rem", fontSize: "12px" }}
                  />
                  <button type="submit" style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", border: "none", padding: "0.3rem 0.75rem", fontSize: "11px" }}>
                    Add
                  </button>
                </form>
                {todosList.map((t) => (
                  <div key={t.id} style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontSize: "12px", marginTop: "0.25rem" }}>
                    <label style={{ display: "flex", alignItems: "center", gap: "0.35rem", textDecoration: t.completed ? "line-through" : "none" }}>
                      <input
                        type="checkbox"
                        checked={t.completed}
                        onChange={async (e) => {
                          await invoke("toggle_todo_cmd", { id: t.id, completed: e.target.checked });
                          setTodosList(await invoke("list_todos_cmd"));
                        }}
                      />
                      {t.title}
                    </label>
                    <button
                      type="button"
                      onClick={async () => {
                        await invoke("delete_todo_cmd", { id: t.id });
                        setTodosList(await invoke("list_todos_cmd"));
                      }}
                      style={{ background: "none", border: "none", color: "var(--accent-risk)", cursor: "pointer", fontSize: "11px" }}
                    >
                      Delete
                    </button>
                  </div>
                ))}
              </div>
            </div>
          )}

          {activeDrawer === "operator" && (
            <div style={{ display: "flex", flexDirection: "column", gap: "0.5rem" }}>
              <div style={{ display: "flex", gap: "0.5rem" }}>
                <button
                  type="button"
                  onClick={() => setActiveOperatorTab("live")}
                  style={{
                    borderRadius: "9999px",
                    border: "1px solid var(--border-hairline)",
                    padding: "0.2rem 0.6rem",
                    fontSize: "11px",
                    fontFamily: "var(--font-mono)",
                    backgroundColor: activeOperatorTab === "live"  ? "var(--bg-ink)" : "var(--bg-canvas)",
                    color: activeOperatorTab === "live"  ? "var(--text-on-ink)" : "var(--text-primary)",
                  }}
                >
                  Mode A: Live Computer Use
                </button>
                <button
                  type="button"
                  onClick={() => setActiveOperatorTab("background")}
                  style={{
                    borderRadius: "9999px",
                    border: "1px solid var(--border-hairline)",
                    padding: "0.2rem 0.6rem",
                    fontSize: "11px",
                    fontFamily: "var(--font-mono)",
                    backgroundColor: activeOperatorTab === "background"  ? "var(--bg-ink)" : "var(--bg-canvas)",
                    color: activeOperatorTab === "background"  ? "var(--text-on-ink)" : "var(--text-primary)",
                  }}
                >
                  Mode B: Background Jobs
                </button>
              </div>
              {activeOperatorTab === "live" ? (
                <form onSubmit={handleStartComputerUse} style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap", alignItems: "center" }}>
                  <input
                    value={cuGoal}
                    onChange={(e) => setCuGoal(e.target.value)}
                    placeholder="Computer Use goal..."
                    style={{ flex: 1, minWidth: 160, border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.35rem 0.6rem", fontSize: "12px" }}
                  />
                  <label style={{ fontSize: "11px", fontFamily: "var(--font-mono)", display: "flex", alignItems: "center", gap: "0.25rem" }}>
                    <input type="checkbox" checked={cuDryRun} onChange={(e) => setCuDryRun(e.target.checked)} />
                    Dry run
                  </label>
                  <button type="submit" style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", border: "none", padding: "0.35rem 0.75rem", fontSize: "11px" }}>
                    Start
                  </button>
                  {cuIsActing && (
                    <button
                      type="button"
                      onClick={() => invoke("stop_computer_use_task")}
                      style={{ borderRadius: "9999px", backgroundColor: "var(--accent-risk)", color: "var(--text-on-accent)", border: "none", padding: "0.35rem 0.75rem", fontSize: "11px" }}
                    >
                      Stop ({cuCurrentGoal})
                    </button>
                  )}
                  {cuSteps.length > 0 && (
                    <div style={{ width: "100%", fontFamily: "var(--font-mono)", fontSize: "11px", color: "var(--text-muted)" }}>
                      {cuSteps.slice(-5).map((s) => (
                        <div key={s.step}>
                          #{s.step} [{s.action_type}] {s.target_window_title} — {s.status}
                        </div>
                      ))}
                    </div>
                  )}
                </form>
              ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: "0.5rem" }}>
                  <form
                    onSubmit={async (e) => {
                      e.preventDefault();
                      if (!bgGoal.trim()) return;
                      await invoke("submit_background_job", { goal: bgGoal.trim() });
                      setBgGoal("");
                      setBgJobs(await invoke<BgJobItem[]>("list_background_jobs", { limit: 10 }));
                    }}
                    style={{ display: "flex", gap: "0.5rem" }}
                  >
                    <input
                      value={bgGoal}
                      onChange={(e) => setBgGoal(e.target.value)}
                      placeholder="Background task goal..."
                      style={{ flex: 1, border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.35rem 0.6rem", fontSize: "12px" }}
                    />
                    <button type="submit" style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", border: "none", padding: "0.35rem 0.75rem", fontSize: "11px" }}>
                      Queue Job
                    </button>
                  </form>
                  {bgJobs.map((j) => (
                    <div key={j.id} style={{ display: "flex", justifyContent: "space-between", fontSize: "11px", fontFamily: "var(--font-mono)", borderTop: "1px solid var(--border-hairline)", paddingTop: "0.25rem" }}>
                      <span>[{j.status}] {j.goal}</span>
                      <div style={{ display: "flex", gap: "0.35rem" }}>
                        <button type="button" onClick={async () => setSelectedJobLogs({ id: j.id, logs: await invoke<string[]>("get_background_job_logs", { id: j.id }) })}>Logs</button>
                        <button type="button" onClick={() => invoke("cancel_background_job", { id: j.id })}>Cancel</button>
                      </div>
                    </div>
                  ))}
                  {selectedJobLogs && (
                    <pre style={{ fontSize: "11px", backgroundColor: "var(--bg-canvas)", padding: "0.5rem", borderRadius: "0.5rem", overflowX: "auto" }}>
                      {selectedJobLogs.logs.join("\n")}
                    </pre>
                  )}
                </div>
              )}
            </div>
          )}

          {activeDrawer === "mission" && (
            <form onSubmit={handleStartMission} style={{ display: "flex", flexDirection: "column", gap: "0.5rem" }}>
              <div style={{ display: "flex", gap: "0.5rem", flexWrap: "wrap", alignItems: "center" }}>
                <input
                  value={missionGoal}
                  onChange={(e) => setMissionGoal(e.target.value)}
                  placeholder="Mission goal (supervised coding loop)..."
                  style={{ flex: 1, minWidth: 160, border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.35rem 0.6rem", fontSize: "12px" }}
                />
                <input
                  value={missionWorkspace}
                  onChange={(e) => setMissionWorkspace(e.target.value)}
                  placeholder="Workspace root"
                  style={{ width: 160, border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.35rem 0.6rem", fontSize: "12px", fontFamily: "var(--font-mono)" }}
                />
                <label style={{ fontSize: "11px", fontFamily: "var(--font-mono)" }}>
                  <input type="checkbox" checked={missionDryRun} onChange={(e) => setMissionDryRun(e.target.checked)} /> Dry run
                </label>
                <button type="submit" style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", border: "none", padding: "0.35rem 0.75rem", fontSize: "11px" }}>
                  Start Mission
                </button>
                <button type="button" onClick={() => invoke("stop_mission_mode")} style={{ borderRadius: "9999px", border: "1px solid var(--accent-risk)", color: "var(--accent-risk)", backgroundColor: "var(--bg-surface)", padding: "0.35rem 0.75rem", fontSize: "11px" }}>
                  Stop
                </button>
              </div>
              {missionStatus?.summary && (
                <div style={{ fontFamily: "var(--font-mono)", fontSize: "11px", color: "var(--text-muted)" }}>
                  Mission {missionStatus.summary.mission_id}: {missionStatus.summary.final_status} ({missionStatus.summary.total_steps} steps, {missionStatus.summary.elapsed_seconds}s)
                </div>
              )}
            </form>
          )}

          {activeDrawer === "voice" && (
            <div style={{ display: "flex", flexDirection: "column", gap: "0.5rem" }}>
              <div style={{ display: "flex", gap: "0.5rem", alignItems: "center" }}>
                <span style={{ fontFamily: "var(--font-mono)", fontSize: "11px" }}>Status: {liveStatus}</span>
                <button type="button" onClick={() => invoke("start_voice_live").then(() => setLiveStatus("starting"))} style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", padding: "0.25rem 0.6rem", fontSize: "11px" }}>Start Live</button>
                <button type="button" onClick={() => invoke("stop_voice_live").then(() => setLiveStatus("idle"))} style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", padding: "0.25rem 0.6rem", fontSize: "11px" }}>Stop Live</button>
                <button type="button" onClick={async () => setLiveTranscript(await invoke("get_voice_live_transcript"))} style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", padding: "0.25rem 0.6rem", fontSize: "11px" }}>Refresh</button>
              </div>
              {liveTranscript.map((t, idx) => (
                <div key={idx} style={{ fontSize: "12px", color: "var(--text-muted)" }}>{t.text}</div>
              ))}
            </div>
          )}

          {activeDrawer === "remote" && (
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", fontFamily: "var(--font-mono)", fontSize: "11px" }}>
              <span>
                Telegram Remote: {remoteStatus?.enabled ? (remoteStatus.paired ? `Paired (${remoteStatus.paired_user_id})` : "Enabled, Unpaired") : "Disabled"}
              </span>
              {remoteStatus?.paired && (
                <button
                  type="button"
                  onClick={async () => setRemoteStatus(await invoke<RemoteStatus>("disconnect_remote"))}
                  style={{ borderRadius: "9999px", border: "1px solid var(--accent-risk)", color: "var(--accent-risk)", backgroundColor: "var(--bg-surface)", padding: "0.25rem 0.6rem" }}
                >
                  Disconnect
                </button>
              )}
            </div>
          )}
        </section>
      )}

      {/* ── Scrollable Message Area (flex: 1, min-height: 0) ──────────────── */}
      <main
        style={{
          flex: 1,
          minHeight: 0,
          position: "relative",
          display: "flex",
          flexDirection: "column",
        }}
      >
        <div
          ref={scrollContainerRef}
          onScroll={handleScroll}
          data-testid="message-scroll-area"
          style={{
            flex: 1,
            minHeight: 0,
            overflowY: "auto",
            padding: "1rem",
            display: "flex",
            flexDirection: "column",
            gap: "0.75rem",
          }}
        >
          {messages.map((msg) => (
            <article
              key={msg.id}
              data-testid={`message-${msg.role}`}
              style={{
                alignSelf: msg.role === "user" ? "flex-end" : "flex-start",
                maxWidth: "85%",
                backgroundColor: msg.role === "user"  ? "var(--bg-ink)" : "var(--bg-surface)",
                color: msg.role === "user"  ? "var(--text-on-ink)" : "var(--text-primary)",
                border: "1px solid var(--border-hairline)",
                borderRadius: "1rem",
                padding: "0.75rem 1rem",
              }}
            >
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  gap: "1rem",
                  marginBottom: "0.25rem",
                  fontFamily: "var(--font-mono)",
                  fontSize: "10px",
                  textTransform: "uppercase",
                  color: msg.role === "user"  ? "var(--border-hairline)" : "var(--text-muted)",
                }}
              >
                <span>{msg.role === "user" ? "You" : `Ruby${msg.emotion ? ` · ${msg.emotion}` : ""}`}</span>
                <span>{msg.timestamp}</span>
              </div>
              <ConsoleMarkdown content={msg.text} />
              {msg.role === "assistant" && msg.memoriesUsed && msg.memoriesUsed.length > 0 && (
                <details data-testid="memories-used-disclosure" style={{ marginTop: "0.5rem", borderTop: "1px solid var(--border-subtle)", paddingTop: "0.35rem", fontSize: "11px", color: "var(--text-muted)" }}>
                  <summary style={{ cursor: "pointer", fontFamily: "var(--font-mono)", fontSize: "10px" }}>
                    Memories used ({msg.memoriesUsed.length})
                  </summary>
                  <ul style={{ margin: "0.35rem 0 0 1rem", padding: 0 }}>
                    {msg.memoriesUsed.map((mem) => (
                      <li key={mem.id} style={{ display: "flex", justifyContent: "space-between", gap: "0.5rem", marginBottom: "0.2rem" }}>
                        <span>{mem.text}</span>
                        <span style={{ display: "flex", gap: "0.3rem" }}>
                          <button type="button" onClick={() => setIsMemoryOpen(true)} style={{ fontSize: "10px", textDecoration: "underline", background: "none", border: "none", cursor: "pointer" }}>Open</button>
                        </span>
                      </li>
                    ))}
                  </ul>
                </details>
              )}
            </article>
          ))}

          {/* Static Memory Proposal Card (B2) */}
          {pendingProposals.length > 0 && (
            <div data-testid="memory-proposal-card" style={{ alignSelf: "flex-start", maxWidth: "85%", backgroundColor: "var(--bg-surface)", border: "1px solid var(--border-hairline)", borderRadius: "0.875rem", padding: "0.65rem 0.9rem", fontSize: "12px" }}>
              <div style={{ fontFamily: "var(--font-mono)", fontSize: "10px", textTransform: "uppercase", color: "var(--text-muted)" }}>
                {pendingProposals[0].supersedes_text ? "Memory Update Proposal" : "Memory Proposal"}
              </div>
              {pendingProposals[0].supersedes_text && (
                <div style={{ fontSize: "11px", color: "var(--accent-warn)", marginTop: "0.2rem" }}>
                  Replaces: &ldquo;{pendingProposals[0].supersedes_text}&rdquo;
                </div>
              )}
              {editingProposalId === pendingProposals[0].id ? (
                <div style={{ display: "flex", gap: "0.4rem", marginTop: "0.35rem" }}>
                  <input value={editingProposalText} onChange={(e) => setEditingProposalText(e.target.value)} style={{ flex: 1, border: "1px solid var(--border-hairline)", borderRadius: "0.4rem", padding: "0.2rem 0.4rem", fontSize: "12px" }} />
                  <button
                    type="button"
                    onClick={async () => {
                      const p = pendingProposals[0];
                      await invoke("accept_proposal_cmd", { proposalId: p.id, editedText: editingProposalText });
                      setEditingProposalId(null);
                      setPendingProposals((prev) => prev.slice(1));
                    }}
                    style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", padding: "0.2rem 0.6rem", fontSize: "11px" }}
                  >
                    Save
                  </button>
                </div>
              ) : (
                <div style={{ marginTop: "0.25rem", color: "var(--text-primary)" }}>
                  Remember: <strong>{pendingProposals[0].text}</strong>?
                </div>
              )}
              <div style={{ display: "flex", gap: "0.35rem", marginTop: "0.45rem" }}>
                <button
                  type="button"
                  onClick={async () => {
                    const p = pendingProposals[0];
                    await invoke("accept_proposal_cmd", { proposalId: p.id, editedText: null });
                    setPendingProposals((prev) => prev.slice(1));
                  }}
                  style={{ borderRadius: "9999px", backgroundColor: "var(--accent-safe)", color: "var(--text-on-accent)", padding: "0.2rem 0.65rem", fontSize: "11px" }}
                >
                  Save
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setEditingProposalId(pendingProposals[0].id);
                    setEditingProposalText(pendingProposals[0].text);
                  }}
                  style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.2rem 0.65rem", fontSize: "11px" }}
                >
                  Edit
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const p = pendingProposals[0];
                    await invoke("reject_proposal_cmd", { proposalId: p.id });
                    setPendingProposals((prev) => prev.slice(1));
                  }}
                  style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.2rem 0.65rem", fontSize: "11px" }}
                >
                  No
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const p = pendingProposals[0];
                    await invoke("suppress_proposal_cmd", { proposalId: p.id, pattern: p.text });
                    setPendingProposals((prev) => prev.slice(1));
                  }}
                  style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.2rem 0.65rem", fontSize: "11px" }}
                >
                  Never ask about this
                </button>
              </div>
            </div>
          )}

          {isThinking && (
            <div
              data-testid="thinking-status"
              style={{
                alignSelf: "flex-start",
                borderRadius: "9999px",
                border: "1px solid var(--border-hairline)",
                backgroundColor: "var(--bg-surface)",
                padding: "0.35rem 0.875rem",
                fontFamily: "var(--font-mono)",
                fontSize: "11px",
                color: "var(--text-muted)",
              }}
            >
              Ruby is thinking...
            </div>
          )}
        </div>

        {isUserScrolledUp && (
          <button
            type="button"
            data-testid="jump-to-latest"
            onClick={jumpToLatest}
            style={{
              position: "absolute",
              bottom: "0.75rem",
              right: "1.25rem",
              borderRadius: "9999px",
              border: "1px solid var(--bg-ink)",
              backgroundColor: "var(--bg-surface)",
              color: "var(--text-primary)",
              padding: "0.35rem 0.875rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              fontWeight: 600,
              cursor: "pointer",
            }}
          >
            Jump to latest ↓
          </button>
        )}
      </main>

      {/* ── Fixed Composer Footer ─────────────────────────────────────────── */}
      <footer
        data-testid="console-composer"
        style={{
          flexShrink: 0,
          backgroundColor: "var(--bg-surface)",
          borderTop: "1px solid var(--border-hairline)",
          padding: "0.75rem 1rem",
          display: "flex",
          flexDirection: "column",
          gap: "0.5rem",
        }}
      >
        {pendingSuggestion && (
          <div
            data-testid="suggestion-chip-bar"
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: "0.5rem",
              padding: "0.375rem 0.75rem",
              borderRadius: "0.75rem",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--accent-warn-bg)",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              color: "var(--accent-warn)",
            }}
          >
            <span>Suggested action: {pendingSuggestion.action}</span>
            <div style={{ display: "flex", gap: "0.35rem" }}>
              <button
                type="button"
                onClick={() => {
                  if (pendingSuggestion.action === "computer_use") {
                    setCuGoal(pendingSuggestion.prompt);
                    setActiveDrawer("operator");
                    setActiveOperatorTab("live");
                  } else if (pendingSuggestion.action === "mission") {
                    setMissionGoal(pendingSuggestion.prompt);
                    setActiveDrawer("mission");
                  } else {
                    setBgGoal(pendingSuggestion.prompt);
                    setActiveDrawer("operator");
                    setActiveOperatorTab("background");
                  }
                  setPendingSuggestion(null);
                }}
                style={{
                  borderRadius: "9999px",
                  border: "1px solid var(--accent-warn)",
                  backgroundColor: "var(--bg-surface)",
                  color: "var(--accent-warn)",
                  padding: "0.125rem 0.625rem",
                  cursor: "pointer",
                }}
              >
                Open in {pendingSuggestion.action}
              </button>
              <button
                type="button"
                onClick={() => setPendingSuggestion(null)}
                style={{ background: "none", border: "none", cursor: "pointer" }}
              >
                Dismiss
              </button>
            </div>
          </div>
        )}

        <div style={{ display: "flex", gap: "0.5rem", alignItems: "flex-end" }}>
          <textarea
            ref={textareaRef}
            data-testid="chat-input"
            aria-label="Message Ruby"
            rows={1}
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            onKeyDown={handleComposerKeyDown}
            placeholder="Ask Ruby anything... (Enter to send, Shift+Enter for newline, Ctrl+Win to dictate)"
            style={{
              flex: 1,
              resize: "none",
              borderRadius: "1rem",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--bg-canvas)",
              padding: "0.5rem 0.875rem",
              fontFamily: "var(--font-sans)",
              fontSize: "14px",
              lineHeight: "20px",
              color: "var(--text-primary)",
              outline: "none",
            }}
          />
          <button
            type="button"
            data-testid="send-button"
            disabled={!inputText.trim() || isThinking}
            onClick={() => {
              const text = inputText;
              setInputText("");
              sendChatText(text);
            }}
            style={{
              borderRadius: "9999px",
              border: "none",
              backgroundColor: "var(--bg-ink)",
              color: "var(--text-on-ink)",
              padding: "0.5rem 1.25rem",
              fontFamily: "var(--font-sans)",
              fontSize: "13px",
              fontWeight: 500,
              cursor: "pointer",
              opacity: !inputText.trim() || isThinking ? 0.5 : 1,
            }}
          >
            Send
          </button>
          <button
            type="button"
            onClick={() => invoke("cancel_speech").catch(() => {})}
            style={{
              borderRadius: "9999px",
              border: "1px solid var(--border-hairline)",
              backgroundColor: "var(--bg-surface)",
              color: "var(--text-primary)",
              padding: "0.5rem 0.875rem",
              fontFamily: "var(--font-mono)",
              fontSize: "11px",
              cursor: "pointer",
            }}
          >
            Stop Speech
          </button>
        </div>
      </footer>

      {/* ── Tool Confirmation Modal ───────────────────────────────────────── */}
      {cuConfirmation && (
        <div
          role="alertdialog"
          style={{
            position: "fixed",
            inset: 0,
            backgroundColor: "rgba(0,0,0,0.45)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            zIndex: 50,
          }}
        >
          <div
            style={{
              backgroundColor: "var(--bg-surface)",
              border: "1px solid var(--accent-risk)",
              borderRadius: "1rem",
              padding: "1.25rem",
              maxWidth: 420,
              width: "90%",
            }}
          >
            <h3 style={{ fontFamily: "var(--font-display)", margin: 0 }}>
              Confirm Tool Execution: {cuConfirmation.tool_name}
            </h3>
            <p style={{ fontSize: "12px", color: "var(--text-muted)" }}>{cuConfirmation.description}</p>
            <input
              value={cuConfirmCodeInput}
              onChange={(e) => setCuConfirmCodeInput(e.target.value)}
              placeholder={`Enter code (${cuConfirmation.code})`}
              style={{ width: "100%", border: "1px solid var(--border-hairline)", borderRadius: "0.5rem", padding: "0.4rem", fontFamily: "var(--font-mono)", fontSize: "12px" }}
            />
            <div style={{ display: "flex", justifyContent: "flex-end", gap: "0.5rem", marginTop: "0.75rem" }}>
              <button type="button" onClick={() => setCuConfirmation(null)}>Cancel</button>
              <button
                type="button"
                onClick={async () => {
                  await invoke("confirm_tool_execution", { code: cuConfirmCodeInput.trim() });
                  setCuConfirmation(null);
                  setCuConfirmCodeInput("");
                }}
              >
                Confirm
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ── Selected-Text Action Popup (2.3) ─────────────────────────────── */}
      {selPopupOpen && (
        <div
          role="dialog"
          aria-label="Selected Text Actions"
          style={{
            position: "fixed",
            bottom: "5rem",
            right: "1.5rem",
            width: "26rem",
            maxWidth: "92vw",
            backgroundColor: "var(--bg-surface)",
            border: "1px solid var(--border-hairline)",
            borderRadius: "1rem",
            padding: "1rem",
            zIndex: 50,
          }}
        >
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "0.5rem" }}>
            <span style={{ fontFamily: "var(--font-mono)", fontSize: "10px", textTransform: "uppercase", color: "var(--text-muted)" }}>
              Selected Text ({selWindow || "Active Window"})
            </span>
            <button type="button" onClick={() => setSelPopupOpen(false)} style={{ background: "none", border: "none", cursor: "pointer", fontSize: "13px" }}>
              Dismiss
            </button>
          </div>
          <div style={{ fontSize: "11px", color: "var(--text-muted)", backgroundColor: "var(--bg-canvas)", padding: "0.4rem 0.6rem", borderRadius: "0.5rem", maxHeight: "4.5rem", overflowY: "auto", marginBottom: "0.5rem" }}>
            {selText || "(No text captured)"}
          </div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "0.35rem", marginBottom: "0.6rem" }}>
            {(
              [
                ["rewrite", "Rewrite"],
                ["fix_grammar", "Fix grammar"],
                ["translate", "Translate"],
                ["explain", "Explain"],
                ["summarize", "Summarize"],
                ["reply_draft", "Reply draft"],
              ] as const
            ).map(([act, label]) => (
              <button
                key={act}
                type="button"
                disabled={selBusy || !selText}
                onClick={async () => {
                  setSelBusy(true);
                  try {
                    const res = await invoke<{ output_text: string; can_replace: boolean }>("run_selected_text_action_cmd", {
                      action: act,
                      selectedText: selText,
                      sourceWindow: selWindow,
                    });
                    setSelResult(res);
                  } catch (e) {
                    setErrorBanner(String(e));
                  } finally {
                    setSelBusy(false);
                  }
                }}
                style={{
                  borderRadius: "9999px",
                  border: "1px solid var(--border-hairline)",
                  backgroundColor: "var(--bg-surface)",
                  padding: "0.2rem 0.55rem",
                  fontSize: "11px",
                  fontFamily: "var(--font-mono)",
                  cursor: "pointer",
                }}
              >
                {label}
              </button>
            ))}
          </div>
          {selResult && (
            <div style={{ borderTop: "1px solid var(--border-hairline)", paddingTop: "0.5rem" }}>
              <div style={{ fontSize: "12px", color: "var(--text-primary)", whiteSpace: "pre-wrap", maxHeight: "8rem", overflowY: "auto", marginBottom: "0.5rem" }}>
                {selResult.output_text}
              </div>
              <div style={{ display: "flex", justifyContent: "flex-end", gap: "0.4rem" }}>
                {selResult.can_replace && (
                  <button
                    type="button"
                    onClick={async () => {
                      await invoke("replace_selected_text_cmd", { text: selResult.output_text });
                      setSelPopupOpen(false);
                    }}
                    style={{ borderRadius: "9999px", backgroundColor: "var(--bg-ink)", color: "var(--text-on-ink)", padding: "0.25rem 0.7rem", fontSize: "11px" }}
                  >
                    Replace
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => {
                    navigator.clipboard?.writeText(selResult.output_text);
                    setNotice("Copied to clipboard");
                  }}
                  style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.25rem 0.7rem", fontSize: "11px" }}
                >
                  Copy
                </button>
                <button
                  type="button"
                  onClick={() => setSelPopupOpen(false)}
                  style={{ borderRadius: "9999px", border: "1px solid var(--border-hairline)", backgroundColor: "var(--bg-surface)", padding: "0.25rem 0.7rem", fontSize: "11px" }}
                >
                  Dismiss
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {/* ── Settings / Memory / Doctor / Setup Wizard ───────────────────── */}
      <MemoryPanel isOpen={isMemoryOpen} onClose={() => setIsMemoryOpen(false)} />
      <SettingsPanel isOpen={isSettingsOpen} onClose={() => setIsSettingsOpen(false)} />
      <DoctorModal isOpen={isDoctorOpen} onClose={() => setIsDoctorOpen(false)} />
      <SetupWizard isOpen={isWizardOpen} onComplete={() => setIsWizardOpen(false)} />
    </div>
  );
};
