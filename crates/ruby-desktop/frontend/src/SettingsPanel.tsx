import React, { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";

export interface AppConfigPayload {
  allowed_roots: string[];
  computer_use_enabled: boolean;
  computer_use_dry_run: boolean;
  advanced_shell_enabled: boolean;
  allow_screenshots: boolean;
  recording_enabled: boolean;
  voice_enabled: boolean;
  voice_model: string;
  voice_session_limit_minutes: number;
  primary_model?: string;
  fallback_model?: string;
  wake_word_enabled?: boolean;
  offline_stt_enabled?: boolean;
  gemini_cli_enabled?: boolean;
  auto_rollback_on_failure?: boolean;
  computer_use_primary_model?: string;
  computer_use_fallback_model?: string;
  orb_size?: "Small" | "Medium" | "Large";
  windows_startup_enabled?: boolean;
  whisper_offline_enabled?: boolean;
  whisper_model_size?: "tiny" | "base" | "small";
  log_level?: "error" | "warn" | "info" | "debug";
  orb_performance_mode?: "balanced" | "performance";
  ask_ruby_hotkey?: string;
  speech_engine_mode?: "Auto" | "Cloud" | "Local";
  local_whisper_model?: "tiny.en" | "base.en" | "ggml-base";
  end_of_speech_silence_ms?: number;
  direct_audio_ask_ruby?: boolean;
  home_country?: string;
}

export interface ProviderDescriptor {
  provider_id: string;
  model_name: string;
  base_url?: string | null;
  is_healthy: boolean;
  supports_vision: boolean;
  supports_audio: boolean;
  is_custom: boolean;
}

export interface ProviderChainStatusPayload {
  providers: ProviderDescriptor[];
  last_served_backend: string | null;
}

export interface ProviderTestResult {
  success: boolean;
  latency_ms?: number | null;
  error?: string | null;
}

interface SaveConfigResult {
  success: boolean;
  warning?: string;
}

interface SettingsPanelProps {
  isOpen: boolean;
  onClose: () => void;
}

export const SettingsPanel: React.FC<SettingsPanelProps> = ({ isOpen, onClose }) => {
  const [config, setConfig] = useState<AppConfigPayload>({
    allowed_roots: ["D:\\projects"],
    computer_use_enabled: false,
    computer_use_dry_run: true,
    advanced_shell_enabled: false,
    allow_screenshots: false,
    recording_enabled: false,
    voice_enabled: false,
    voice_model: "gemini-3.8-live",
    voice_session_limit_minutes: 10,
    primary_model: "gemini-3.8-flash",
    fallback_model: "gemini-3.5-flash-lite",
    wake_word_enabled: false,
    offline_stt_enabled: false,
    gemini_cli_enabled: false,
    auto_rollback_on_failure: true,
  });

  const [rootsInput, setRootsInput] = useState("D:\\projects");
  const [rootWarning, setRootWarning] = useState<string | null>(null);
  const [showConfirmModal, setShowConfirmModal] = useState(false);
  const [pendingFlag, setPendingFlag] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  // Provider Chain State
  const [providers, setProviders] = useState<ProviderDescriptor[]>([]);
  const [lastServed, setLastServed] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<Record<string, string>>({});
  const [testingId, setTestingId] = useState<string | null>(null);

  // New Custom Provider Form State
  const [newProvId, setNewProvId] = useState("");
  const [newModel, setNewModel] = useState("");
  const [newBaseUrl, setNewBaseUrl] = useState("http://localhost:11434/v1");
  const [newApiKey, setNewApiKey] = useState("");
  const [newVision, setNewVision] = useState(false);
  const [newAudio, setNewAudio] = useState(false);

  // Connectors (API Skills) State
  const [apiSkills, setApiSkills] = useState<
    Array<{
      id: string;
      name: string;
      description: string;
      allowed_domain: string;
      requires_key: boolean;
      requires_location: boolean;
      enabled: boolean;
    }>
  >([]);
  const [homeCity, setHomeCity] = useState("");
  const [apiKeyInputs, setApiKeyInputs] = useState<Record<string, string>>({});
  const [apiTestStatus, setApiTestStatus] = useState<Record<string, string>>({});

  // Advanced: Orb Debug & Voice Test State (A2, A3, A6)
  const [allowRubyScreenshots, setAllowRubyScreenshots] = useState(false);
  const [orbPreviewActive, setOrbPreviewActive] = useState<string | null>(null);
  const [voiceTestLog, setVoiceTestLog] = useState<string[]>([]);
  const [voiceTestError, setVoiceTestError] = useState<string | null>(null);
  const [voiceTesting, setVoiceTesting] = useState(false);

  // Alarms & Morning Briefing State (Parts 1 & 2)
  const [wakeTimerEnabled, setWakeTimerEnabled] = useState(false);

  // Jarvis Capabilities State (Watchers, Routines, Persona & Speech)
  const [watcherCfg, setWatcherCfg] = useState({
    battery_enabled: true,
    internet_enabled: false,
    disk_enabled: false,
    tasks_enabled: false,
    health_enabled: false,
    telegram_push: false,
    quiet_hours_enabled: true,
    quiet_start: "23:00",
    quiet_end: "07:00",
    disk_threshold_gb: 10,
    battery_low_percent: 20,
    cooldown_secs: 300,
    check_interval_secs: 30,
  });
  const [routinesList, setRoutinesList] = useState<
    Array<{ id: string; name: string; trigger_phrases: string[]; steps: Array<{ action: unknown; required: boolean }>; builtin: boolean }>
  >([]);
  const [newRoutineInput, setNewRoutineInput] = useState("");
  const [routinePreview, setRoutinePreview] = useState<{
    id: string;
    name: string;
    trigger_phrases: string[];
    steps: Array<{ action: unknown; required: boolean }>;
    builtin: boolean;
  } | null>(null);
  const [personaCfg, setPersonaCfg] = useState<{
    mode: "neutral" | "butler";
    user_name: string;
    language: "english" | "hinglish" | "tamil_english";
    streaming_tts_enabled: boolean;
  }>({
    mode: "neutral",
    user_name: "Haseeb",
    language: "english",
    streaming_tts_enabled: true,
  });
  const [whisperPlan, setWhisperPlan] = useState<{
    size_mb: number;
    target_path: string;
    speed_warning: string;
    already_downloaded: boolean;
  } | null>(null);
  const [importJsonText, setImportJsonText] = useState("");
  const [importDiff, setImportDiff] = useState<Array<{ field: string; old_value: string; new_value: string }>>([]);
  const [exportedJson, setExportedJson] = useState("");
  const [memSettings, setMemSettings] = useState({
    proposals_enabled: true,
    max_proposals_per_day: 5,
    pause_for_session: false,
    summaries_enabled: true,
    summary_retention_days: 90,
    recall_token_budget: 400,
    embeddings_enabled: true,
  });
  const [memDbInfo, setMemDbInfo] = useState<{ path: string; size_bytes: number } | null>(null);
  const [briefingAccounts, setBriefingAccounts] = useState<
    Array<{ id: string; label: string; email: string; kind: string; needs_reconnect: boolean }>
  >([]);
  const [briefingPrefs, setBriefingPrefs] = useState<{
    enabled: boolean;
    schedule_hhmm: string;
    weekdays_only: boolean;
    window_hours: number;
    calendar_days: number;
    language: "English" | "Hinglish";
    telegram_push_enabled: boolean;
    enabled_categories: string[];
  }>({
    enabled: true,
    schedule_hhmm: "07:30",
    weekdays_only: false,
    window_hours: 24,
    calendar_days: 2,
    language: "English",
    telegram_push_enabled: false,
    enabled_categories: [],
  });
  const [briefingRules, setBriefingRules] = useState<
    Array<{ id: string; pattern: string; target_importance: string }>
  >([]);
  const [googleClientId, setGoogleClientId] = useState("");
  const [googleClientSecret, setGoogleClientSecret] = useState("");
  const [googleLabel, setGoogleLabel] = useState("Gmail personal");
  const [googleEmail, setGoogleEmail] = useState("");
  const [imapLabel, setImapLabel] = useState("");
  const [imapEmail, setImapEmail] = useState("");
  const [imapHost, setImapHost] = useState("imap.gmail.com");
  const [imapPort, setImapPort] = useState(993);
  const [imapPass, setImapPass] = useState("");

  useEffect(() => {
    if (isOpen) {
      loadConfig();
      loadProviderChain();
      invoke<any>("list_briefing_accounts").then((a) => Array.isArray(a) && setBriefingAccounts(a)).catch(() => {});
      invoke<any>("get_briefing_preferences").then((p) => p && setBriefingPrefs(p)).catch(() => {});
      invoke<any>("list_briefing_rules").then((r) => Array.isArray(r) && setBriefingRules(r)).catch(() => {});
      invoke<any>("get_watcher_config").then((w) => w && setWatcherCfg(w)).catch(() => {});
      invoke<any>("list_routines").then((r) => Array.isArray(r) && setRoutinesList(r)).catch(() => {});
      invoke<any>("get_persona_config").then((p) => p && setPersonaCfg(p)).catch(() => {});
      invoke<any>("get_memory_settings_cmd").then((m) => m && setMemSettings(m)).catch(() => {});
      invoke<any>("get_memory_db_info_cmd").then((d) => d && setMemDbInfo(d)).catch(() => {});
    }
    invoke<{ home_city?: string | null; skills?: any[] }>("list_api_skills_cmd")
      .then((res) => {
        if (res?.skills) setApiSkills(res.skills);
        if (res?.home_city) setHomeCity(res.home_city);
      })
      .catch(() => {});
  }, [isOpen]);

  const loadProviderChain = async () => {
    try {
      const status = await invoke<ProviderChainStatusPayload>("get_provider_chain_status");
      setProviders(status.providers);
      setLastServed(status.last_served_backend);
    } catch (e: any) {
      // Non-fatal if offline/unsupported
      console.warn("Failed to load provider chain status", e);
    }
  };

  const moveProvider = async (index: number, direction: "up" | "down") => {
    const targetIdx = direction === "up" ? index - 1 : index + 1;
    if (targetIdx < 0 || targetIdx >= providers.length) return;
    const reordered = [...providers];
    const temp = reordered[index];
    reordered[index] = reordered[targetIdx];
    reordered[targetIdx] = temp;
    setProviders(reordered);

    const orderedKeys = reordered.map((p) => `${p.provider_id}/${p.model_name}`);
    try {
      await invoke("update_provider_chain_order", { orderedKeys });
      setStatusMessage("Provider chain order updated without restart.");
      setTimeout(() => setStatusMessage(null), 2500);
    } catch (e: any) {
      setErrorMessage(`Failed to reorder providers: ${e}`);
    }
  };

  const handleTestProvider = async (providerId: string, modelName: string) => {
    const key = `${providerId}/${modelName}`;
    setTestingId(key);
    setTestResults((prev) => ({ ...prev, [key]: "Pinging..." }));
    try {
      const res = await invoke<ProviderTestResult>("test_provider", {
        providerId,
        modelName,
      });
      if (res.success && res.latency_ms !== null && res.latency_ms !== undefined) {
        setTestResults((prev) => ({ ...prev, [key]: `${res.latency_ms}ms OK` }));
      } else {
        setTestResults((prev) => ({
          ...prev,
          [key]: `Error: ${res.error || "Unknown failure"}`,
        }));
      }
    } catch (e: any) {
      setTestResults((prev) => ({ ...prev, [key]: `Failed: ${e}` }));
    } finally {
      setTestingId(null);
    }
  };

  const handleAddCustomProvider = async () => {
    if (!newProvId.trim() || !newModel.trim()) {
      setErrorMessage("Provider ID and Model name are required.");
      return;
    }
    if (!newBaseUrl.trim()) {
      setErrorMessage("Base URL is required.");
      return;
    }

    try {
      await invoke("add_custom_provider", {
        payload: {
          provider_id: newProvId.trim(),
          model_name: newModel.trim(),
          base_url: newBaseUrl.trim(),
          api_key: newApiKey.trim() || null,
          supports_vision: newVision,
          supports_audio: newAudio,
        },
      });
      setNewProvId("");
      setNewModel("");
      setNewApiKey("");
      await loadProviderChain();
      setStatusMessage("Custom provider added and active in chain.");
      setTimeout(() => setStatusMessage(null), 3000);
    } catch (e: any) {
      setErrorMessage(`Failed to add provider: ${e}`);
    }
  };

  const handleRemoveProvider = async (providerId: string, modelName: string) => {
    try {
      await invoke("remove_custom_provider", { providerId, modelName });
      await loadProviderChain();
      setStatusMessage("Provider removed from chain.");
      setTimeout(() => setStatusMessage(null), 2500);
    } catch (e: any) {
      setErrorMessage(`Failed to remove provider: ${e}`);
    }
  };

  const loadConfig = async () => {
    try {
      const loaded = await invoke<AppConfigPayload>("get_app_config");
      setConfig(loaded);
      setRootsInput(loaded.allowed_roots.join(", "));
      validateRoots(loaded.allowed_roots);
    } catch (e: any) {
      setErrorMessage(`Failed to load config: ${e}`);
    }
  };

  const validateRoots = (roots: string[]) => {
    let warn: string | null = null;
    for (const r of roots) {
      const trimmed = r.trim().toUpperCase();
      if (
        trimmed === "C:\\" ||
        trimmed === "C:/" ||
        trimmed === "D:\\" ||
        trimmed === "D:/" ||
        trimmed === "/" ||
        trimmed === "\\" ||
        trimmed === "%USERPROFILE%" ||
        trimmed === "%USERPROFILE%\\" ||
        (trimmed.length <= 3 && trimmed.endsWith(":"))
      ) {
        warn = `Root '${r.trim()}' encompasses an entire drive or user home directory. Specifying a subfolder like 'D:\\projects' is strongly recommended.`;
        break;
      }
    }
    setRootWarning(warn);
  };

  const handleRootsChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const val = e.target.value;
    setRootsInput(val);
    const split = val.split(",").map((s) => s.trim()).filter(Boolean);
    validateRoots(split);
    setConfig((prev) => ({ ...prev, allowed_roots: split }));
  };

  const handleToggleDangerous = (key: keyof AppConfigPayload, val: boolean) => {
    if (val) {
      setPendingFlag(key);
      setShowConfirmModal(true);
    } else {
      setConfig((prev) => ({ ...prev, [key]: false }));
    }
  };

  const handleConfirmDangerous = () => {
    if (pendingFlag) {
      setConfig((prev) => ({ ...prev, [pendingFlag]: true }));
    }
    setShowConfirmModal(false);
    setPendingFlag(null);
  };

  const handleSave = async (confirmedDangerous = false) => {
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const res = await invoke<SaveConfigResult>("save_app_config", {
        config,
        confirmed: confirmedDangerous,
      });
      if (res.warning) {
        setRootWarning(res.warning);
      }
      setStatusMessage("Settings successfully saved to local config.");
      setTimeout(() => setStatusMessage(null), 3000);
    } catch (e: any) {
      setErrorMessage(typeof e === "string" ? e : JSON.stringify(e));
    }
  };

  if (!isOpen) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Application Settings"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 backdrop-blur-sm p-4 font-[family-name:var(--font-sans)] text-[var(--text-primary)]"
    >
      <div className="relative w-full max-w-2xl bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-2xl shadow-xl overflow-hidden flex flex-col max-h-[90vh]">
        {/* Header */}
        <div className="bg-[var(--bg-canvas)] px-6 py-5 border-b border-[var(--border-hairline)] flex items-center justify-between">
          <div>
            <span className="inline-flex items-center gap-2 rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3.5 py-1 font-[family-name:var(--font-mono)] text-[11px] uppercase tracking-wider text-[var(--accent-safe)]">
              Config & Policy
            </span>
            <h2 className="font-[family-name:var(--font-display)] text-2xl font-bold mt-2 text-[var(--text-primary)]">
              Ruby System Settings
            </h2>
          </div>
          <button
            onClick={onClose}
            aria-label="Close Settings"
            className="rounded-full border border-[var(--border-hairline)] px-3 py-1 font-[family-name:var(--font-mono)] text-xs hover:bg-[var(--accent-safe-bg)] transition-colors"
          >
            ESC / Close
          </button>
        </div>

        {/* Content Body */}
        <div className="p-6 overflow-y-auto space-y-6 flex-1 bg-[var(--bg-surface)]">
          {/* Allowed Roots */}
          <div className="border border-[var(--border-hairline)] rounded-xl p-4 bg-[var(--bg-canvas)]">
            <label
              htmlFor="allowed-roots-input"
              className="block font-[family-name:var(--font-mono)] text-xs uppercase tracking-wider font-semibold text-[var(--text-primary)] mb-1"
            >
              Allowed Roots (Comma separated paths)
            </label>
            <p className="text-xs text-[var(--text-muted)] mb-3">
              Mode B and MCP file operations are strictly jailed to these filesystem paths.
            </p>
            <input
              id="allowed-roots-input"
              type="text"
              value={rootsInput}
              onChange={handleRootsChange}
              className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-3 py-2 text-sm font-[family-name:var(--font-mono)] text-[var(--text-primary)] focus:outline-none focus:border-[var(--accent-safe)]"
              placeholder="D:\projects, C:\Users\Name\projects"
            />
            {rootWarning && (
              <div
                role="alert"
                className="mt-3 rounded-lg border border-[var(--accent-warn)] bg-[var(--accent-warn-bg)] p-3 text-xs text-[var(--accent-warn)]"
              >
                <strong>Security Advisory:</strong> {rootWarning}
              </div>
            )}
          </div>

          {/* Dangerous Security Flags */}
          <div className="border border-[var(--border-hairline)] rounded-xl p-4 space-y-4">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-wider font-semibold text-[var(--text-primary)]">
              Safety Gating & Dangerous Features (Default OFF)
            </h3>

            {/* Computer Use */}
            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Mode A Computer Use Operator
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Enables OS UI automation and synthetic mouse/keyboard actions.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Enable Computer Use"
                checked={config.computer_use_enabled}
                onChange={(e) => handleToggleDangerous("computer_use_enabled", e.target.checked)}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* Advanced Shell */}
            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Advanced Shell Execution
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Enables local command runner backend in background tasks.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Enable Advanced Shell"
                checked={config.advanced_shell_enabled}
                onChange={(e) => handleToggleDangerous("advanced_shell_enabled", e.target.checked)}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* Remote Screenshots */}
            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Remote Telegram Screenshots
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Allows sending full desktop screen captures over Telegram bot chat.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Allow Remote Screenshots"
                checked={config.allow_screenshots}
                onChange={(e) => handleToggleDangerous("allow_screenshots", e.target.checked)}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* Screen Recording */}
            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Screen Recording (FFmpeg)
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Captures video segments with automatic denylist protection.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Enable Screen Recording"
                checked={config.recording_enabled}
                onChange={(e) => handleToggleDangerous("recording_enabled", e.target.checked)}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* Wake Word Detection */}
            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Wake Word Detection (ONNX)
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Optional continuous hotword listening. Disabled by default.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Enable Wake Word"
                checked={config.wake_word_enabled ?? false}
                onChange={(e) => handleToggleDangerous("wake_word_enabled", e.target.checked)}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* Offline STT Fallback */}
            <div className="flex items-center justify-between py-2">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Offline STT Fallback (Whisper)
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Local fallback on quota/429. Requires explicit model download & checksum verification.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Enable Offline STT"
                checked={config.offline_stt_enabled ?? false}
                onChange={(e) => handleToggleDangerous("offline_stt_enabled", e.target.checked)}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* Gemini CLI Execution Runner */}
            <div className="flex items-center justify-between py-2 border-t border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Gemini CLI Execution Runner
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Allows mission mode to execute via headless Gemini CLI instead of Antigravity CLI. Disabled by default.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Enable Gemini CLI"
                checked={config.gemini_cli_enabled ?? false}
                onChange={(e) => handleToggleDangerous("gemini_cli_enabled", e.target.checked)}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>
          </div>

          {/* Mission Settings */}
          <div className="border border-[var(--border-hairline)] rounded-xl p-4 bg-[var(--bg-canvas)] space-y-3">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-wider font-semibold text-[var(--text-primary)]">
              Mission Settings
            </h3>
            <div className="flex items-center justify-between py-1">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Auto-rollback on failure
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Automatically roll back the git worktree to the pre-step checkpoint snapshot if a mission step fails. Defaults to true.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Auto-rollback on failure"
                checked={config.auto_rollback_on_failure ?? true}
                onChange={(e) =>
                  setConfig((p) => ({
                    ...p,
                    auto_rollback_on_failure: e.target.checked,
                  }))
                }
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>
          </div>

          {/* Voice Live Settings */}
          <div className="border border-[var(--border-hairline)] rounded-xl p-4 bg-[var(--bg-canvas)] space-y-3">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-wider font-semibold text-[var(--text-primary)]">
              Voice Live Configuration
            </h3>
            <div className="grid grid-cols-2 gap-4">
              <div>
                <label
                  htmlFor="voice-model-select"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Live Model
                </label>
                <select
                  id="voice-model-select"
                  value={config.voice_model}
                  onChange={(e) => setConfig((p) => ({ ...p, voice_model: e.target.value }))}
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                >
                  <option value="gemini-3.8-live">gemini-3.8-live (Standard)</option>
                  <option value="gemini-3.8-flash">gemini-3.8-flash</option>
                  <option value="gemini-3.5-flash-lite">gemini-3.5-flash-lite</option>
                </select>
              </div>
              <div>
                <label
                  htmlFor="voice-session-limit"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Session Cap (Minutes)
                </label>
                <input
                  id="voice-session-limit"
                  type="number"
                  min="1"
                  max="60"
                  value={config.voice_session_limit_minutes}
                  onChange={(e) =>
                    setConfig((p) => ({
                      ...p,
                      voice_session_limit_minutes: parseInt(e.target.value) || 10,
                    }))
                  }
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                />
              </div>
            </div>

            {/* Speech Engine, Ask Ruby Hotkey & Benchmark */}
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3 pt-2 border-t border-[var(--border-hairline)]">
              <div>
                <label
                  htmlFor="speech-engine-mode"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Speech Engine
                </label>
                <select
                  id="speech-engine-mode"
                  value={config.speech_engine_mode ?? "Auto"}
                  onChange={(e) =>
                    setConfig((p) => ({
                      ...p,
                      speech_engine_mode: e.target.value as "Auto" | "Cloud" | "Local",
                    }))
                  }
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                >
                  <option value="Auto">Auto (Cloud + Local fallback)</option>
                  <option value="Cloud">Cloud only</option>
                  <option value="Local">Local Whisper only</option>
                </select>
              </div>
              <div>
                <label
                  htmlFor="local-whisper-model"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Local Whisper Model
                </label>
                <select
                  id="local-whisper-model"
                  value={config.local_whisper_model ?? "tiny.en"}
                  onChange={(e) =>
                    setConfig((p) => ({
                      ...p,
                      local_whisper_model: e.target.value as "tiny.en" | "base.en" | "ggml-base",
                    }))
                  }
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                >
                  <option value="tiny.en">tiny.en (Fastest English)</option>
                  <option value="base.en">base.en (Balanced English)</option>
                  <option value="ggml-base">ggml-base q5_1 (Multilingual Hinglish/Tamil)</option>
                </select>
              </div>
              <div>
                <label
                  htmlFor="ask-ruby-hotkey"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Ask Ruby Hotkey (Hold-to-Talk)
                </label>
                <input
                  id="ask-ruby-hotkey"
                  type="text"
                  value={config.ask_ruby_hotkey ?? "Ctrl+Shift+Space"}
                  onChange={(e) => setConfig((p) => ({ ...p, ask_ruby_hotkey: e.target.value }))}
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                />
              </div>
              <div>
                <label
                  htmlFor="end-of-speech-silence"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  End-of-Speech Silence (ms)
                </label>
                <input
                  id="end-of-speech-silence"
                  type="number"
                  min={250}
                  max={3000}
                  value={config.end_of_speech_silence_ms ?? 500}
                  onChange={(e) =>
                    setConfig((p) => ({
                      ...p,
                      end_of_speech_silence_ms: parseInt(e.target.value) || 500,
                    }))
                  }
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                />
              </div>
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
              <label className="inline-flex items-center gap-2 text-xs text-[var(--text-primary)]">
                <input
                  type="checkbox"
                  checked={config.direct_audio_ask_ruby ?? true}
                  onChange={(e) =>
                    setConfig((p) => ({ ...p, direct_audio_ask_ruby: e.target.checked }))
                  }
                />
                Send audio directly to the model (faster) for Ask Ruby
              </label>
              <button
                type="button"
                onClick={async () => {
                  try {
                    setStatusMessage("Running speech benchmark (5s & 10s sample WAVs)...");
                    await invoke("benchmark_speech_engines_cmd");
                    setStatusMessage("Speech benchmark complete -> docs/evidence/stt_bench.json");
                  } catch (err) {
                    setErrorMessage(String(err));
                  }
                }}
                className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1 font-[family-name:var(--font-mono)] text-[10px]"
              >
                Benchmark speech engines
              </button>
            </div>
          </div>

          {/* Model Provider Chain & Fallback Order */}
          <div className="border border-[var(--border-hairline)] rounded-xl p-4 space-y-4 bg-[var(--bg-surface)]">
            <div className="flex items-center justify-between flex-wrap gap-2">
              <div>
                <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-wider font-semibold text-[var(--text-primary)]">
                  Any-Model Provider Chain & Fallback Order
                </h3>
                <p className="text-xs text-[var(--text-muted)] mt-0.5">
                  Failover occurs top-to-bottom. Non-vision models receive text observations.
                </p>
              </div>
              <span
                data-testid="last-served-backend-label"
                className="inline-flex items-center gap-2 rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3.5 py-1 font-[family-name:var(--font-mono)] text-[11px] uppercase tracking-wider text-[var(--accent-safe)]"
              >
                Current Backend: {lastServed || "gemini-primary/gemini-3.8-flash"}
              </span>
            </div>

            {/* Primary & Fallback Model Names */}
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3 pb-2 border-b border-[#E5E0D5]">
              <div>
                <label
                  htmlFor="primary-model-input"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Primary Model
                </label>
                <input
                  id="primary-model-input"
                  type="text"
                  value={config.primary_model ?? "gemini-3.8-flash"}
                  onChange={(e) => setConfig((p) => ({ ...p, primary_model: e.target.value }))}
                  placeholder="gemini-3.8-flash"
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2.5 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                />
              </div>
              <div>
                <label
                  htmlFor="fallback-model-input"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Fallback Model
                </label>
                <input
                  id="fallback-model-input"
                  type="text"
                  value={config.fallback_model ?? "gemini-3.5-flash-lite"}
                  onChange={(e) => setConfig((p) => ({ ...p, fallback_model: e.target.value }))}
                  placeholder="gemini-3.5-flash-lite"
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2.5 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                />
              </div>
            </div>

            {/* Providers List */}
            <div className="space-y-2">
              {providers.map((p, idx) => {
                const key = `${p.provider_id}/${p.model_name}`;
                return (
                  <div
                    key={key}
                    className="flex items-center justify-between p-3 border border-[var(--border-hairline)] rounded-lg bg-[var(--bg-canvas)] text-xs font-[family-name:var(--font-mono)]"
                  >
                    <div className="flex items-center gap-3">
                      <span className="font-bold text-[var(--text-primary)] w-5 text-center">
                        {idx + 1}.
                      </span>
                      <div>
                        <div className="font-semibold text-[var(--text-primary)]">
                          {p.provider_id}{" "}
                          <span className="font-normal text-[var(--text-muted)]">({p.model_name})</span>
                        </div>
                        {p.base_url && (
                          <div className="text-[10px] text-[var(--text-muted)]">{p.base_url}</div>
                        )}
                      </div>
                      <div className="flex gap-1 ml-2">
                        {p.supports_vision ? (
                          <span className="px-1.5 py-0.5 rounded border border-[var(--border-hairline)] bg-[var(--bg-surface)] text-[9px] text-[var(--accent-safe)]">
                            VISION
                          </span>
                        ) : (
                          <span className="px-1.5 py-0.5 rounded border border-[var(--border-hairline)] bg-[var(--bg-surface)] text-[9px] text-[var(--text-muted)]">
                            TEXT-ONLY
                          </span>
                        )}
                        {p.supports_audio && (
                          <span className="px-1.5 py-0.5 rounded border border-[var(--border-hairline)] bg-[var(--bg-surface)] text-[9px] text-[var(--accent-safe)]">
                            AUDIO
                          </span>
                        )}
                        {p.is_healthy ? (
                          <span className="px-1.5 py-0.5 rounded border border-[var(--accent-safe)] bg-[var(--accent-safe-bg)] text-[9px] text-[var(--accent-safe)]">
                            HEALTHY
                          </span>
                        ) : (
                          <span className="px-1.5 py-0.5 rounded border border-[var(--accent-warn)] bg-[var(--accent-warn-bg)] text-[9px] text-[var(--accent-warn)]">
                            COOLDOWN
                          </span>
                        )}
                      </div>
                    </div>

                    <div className="flex items-center gap-2">
                      {testResults[key] && (
                        <span className="text-[10px] text-[var(--accent-safe)] font-semibold">
                          {testResults[key]}
                        </span>
                      )}
                      <button
                        onClick={() => handleTestProvider(p.provider_id, p.model_name)}
                        disabled={testingId === key}
                        className="rounded border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-2 py-1 text-[10px] hover:bg-stone-50"
                      >
                        {testingId === key ? "Testing..." : "Test"}
                      </button>
                      <button
                        onClick={() => moveProvider(idx, "up")}
                        disabled={idx === 0}
                        aria-label={`Move ${p.provider_id} up`}
                        className="rounded border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-2 py-1 text-[10px] disabled:opacity-30 hover:bg-stone-50"
                      >
                        ↑
                      </button>
                      <button
                        onClick={() => moveProvider(idx, "down")}
                        disabled={idx === providers.length - 1}
                        aria-label={`Move ${p.provider_id} down`}
                        className="rounded border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-2 py-1 text-[10px] disabled:opacity-30 hover:bg-stone-50"
                      >
                        ↓
                      </button>
                      {p.is_custom && (
                        <button
                          onClick={() => handleRemoveProvider(p.provider_id, p.model_name)}
                          aria-label={`Remove ${p.provider_id}`}
                          className="rounded border border-[var(--accent-risk)] bg-[var(--accent-risk-bg)] text-[var(--accent-risk)] px-2 py-1 text-[10px] hover:bg-red-100"
                        >
                          Remove
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>

            {/* Add Custom Provider Form */}
            <div className="border border-[var(--border-hairline)] rounded-lg p-3 bg-[var(--bg-canvas)] space-y-3">
              <h4 className="font-[family-name:var(--font-mono)] text-[11px] uppercase tracking-wider font-semibold text-[var(--text-primary)]">
                Add Custom Provider (OpenAI Compatible)
              </h4>
              <div className="grid grid-cols-2 gap-2 text-xs">
                <input
                  type="text"
                  placeholder="Provider ID (e.g. ollama-local)"
                  value={newProvId}
                  onChange={(e) => setNewProvId(e.target.value)}
                  className="bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded px-2.5 py-1.5 font-[family-name:var(--font-mono)] text-xs"
                />
                <input
                  type="text"
                  placeholder="Model Name (e.g. llama3, mistral)"
                  value={newModel}
                  onChange={(e) => setNewModel(e.target.value)}
                  className="bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded px-2.5 py-1.5 font-[family-name:var(--font-mono)] text-xs"
                />
                <input
                  type="text"
                  placeholder="Base URL (e.g. http://localhost:11434/v1)"
                  value={newBaseUrl}
                  onChange={(e) => setNewBaseUrl(e.target.value)}
                  className="bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded px-2.5 py-1.5 font-[family-name:var(--font-mono)] text-xs"
                />
                <input
                  type="password"
                  placeholder="API Key (saved to Windows keyring)"
                  value={newApiKey}
                  onChange={(e) => setNewApiKey(e.target.value)}
                  className="bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded px-2.5 py-1.5 font-[family-name:var(--font-mono)] text-xs"
                />
              </div>
              <div className="flex items-center justify-between pt-1">
                <div className="flex items-center gap-4 text-xs font-[family-name:var(--font-mono)]">
                  <label className="flex items-center gap-1.5">
                    <input
                      type="checkbox"
                      checked={newVision}
                      onChange={(e) => setNewVision(e.target.checked)}
                      className="accent-[var(--bg-ink)]"
                    />
                    Supports Vision
                  </label>
                  <label className="flex items-center gap-1.5">
                    <input
                      type="checkbox"
                      checked={newAudio}
                      onChange={(e) => setNewAudio(e.target.checked)}
                      className="accent-[var(--bg-ink)]"
                    />
                    Supports Audio
                  </label>
                </div>
                <button
                  type="button"
                  onClick={handleAddCustomProvider}
                  className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-4 py-1.5 text-xs font-medium hover:bg-black transition-colors"
                >
                  Add to Chain
                </button>
              </div>
            </div>
          </div>

          {/* Advanced: Orb Window, Debug Screenshot, Orb Preview & Test Voice (A2, A3, A6) */}
          <div className="space-y-4 pt-2 border-t border-[var(--border-hairline)]">
            <h3 className="font-[family-name:var(--font-mono)] text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Advanced — Orb &amp; Voice Diagnostics
            </h3>

            {/* A2: Debug Screenshot Toggle */}
            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Allow screenshots of Ruby (debug)
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  Clears WDA_EXCLUDEFROMCAPTURE on the orb window live so you can screenshot it. Default OFF.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Allow screenshots of Ruby (debug)"
                checked={allowRubyScreenshots}
                onChange={async (e) => {
                  const allow = e.target.checked;
                  setAllowRubyScreenshots(allow);
                  try {
                    await invoke("set_allow_screenshots", { allow });
                    setStatusMessage(`Orb capture exclusion ${allow ? "cleared (screenshottable)" : "restored"}.`);
                  } catch (err: any) {
                    setErrorMessage(`Failed to toggle orb screenshot affinity: ${err}`);
                  }
                }}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* A3: Orb Size S / M / L */}
            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">Orb Size</span>
                <p className="text-xs text-[var(--text-muted)]">
                  Logical diameter (DPI-scaled): S = 56px, M = 72px (default), L = 104px.
                </p>
              </div>
              <div className="flex gap-1.5">
                {(["Small", "Medium", "Large"] as const).map((preset) => {
                  const active = (config.orb_size || "Medium") === preset;
                  const label = preset === "Small" ? "S (56)" : preset === "Medium" ? "M (72)" : "L (104)";
                  return (
                    <button
                      key={preset}
                      type="button"
                      onClick={async () => {
                        setConfig((prev) => ({ ...prev, orb_size: preset }));
                        try {
                          await invoke("set_orb_size", { preset });
                        } catch (err: any) {
                          setErrorMessage(`Failed to resize orb: ${err}`);
                        }
                      }}
                      className={`rounded-full px-3 py-1 text-xs font-[family-name:var(--font-mono)] border ${
                        active
                          ? "bg-[var(--bg-ink)] text-[var(--text-on-ink)] border-[var(--bg-ink)]"
                          : "bg-[var(--bg-surface)] text-[var(--text-primary)] border-[var(--border-hairline)]"
                      }`}
                    >
                      {label}
                    </button>
                  );
                })}
              </div>
            </div>

            {/* A6: Orb Preview (force state/emotion for 5s, no AI call) */}
            <div className="space-y-2 py-2 border-b border-[var(--border-subtle)]">
              <div className="flex items-center justify-between">
                <div>
                  <span className="text-sm font-semibold text-[var(--text-primary)]">
                    Orb Preview (5s live override, no AI call)
                  </span>
                  <p className="text-xs text-[var(--text-muted)]">
                    Force each operational state or emotion on the floating orb for 5 seconds.
                  </p>
                </div>
                {orbPreviewActive && (
                  <span className="font-[family-name:var(--font-mono)] text-[11px] uppercase px-2.5 py-0.5 rounded-full border border-[var(--border-hairline)] bg-[var(--accent-safe-bg)] text-[var(--accent-safe)]">
                    Previewing: {orbPreviewActive}
                  </span>
                )}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {(["Idle", "Listening", "Transcribing", "Thinking", "Speaking", "Acting", "Error"] as const).map(
                  (op) => (
                    <button
                      key={op}
                      type="button"
                      onClick={async () => {
                        setOrbPreviewActive(op);
                        try {
                          await invoke("force_orb_preview_state", { operational: op, emotion: "Neutral" });
                        } catch (err: any) {
                          setErrorMessage(`Preview failed: ${err}`);
                        } finally {
                          setOrbPreviewActive(null);
                        }
                      }}
                      className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-[family-name:var(--font-mono)] text-[var(--text-primary)] hover:bg-[var(--bg-canvas)]"
                    >
                      {op}
                    </button>
                  )
                )}
              </div>
              <div className="flex flex-wrap gap-1.5">
                {(["Neutral", "Happy", "Excited", "Sad", "Empathetic", "Curious", "Surprised"] as const).map(
                  (emo) => (
                    <button
                      key={emo}
                      type="button"
                      onClick={async () => {
                        setOrbPreviewActive(emo);
                        try {
                          await invoke("force_orb_preview_state", { operational: "Idle", emotion: emo });
                        } catch (err: any) {
                          setErrorMessage(`Emotion preview failed: ${err}`);
                        } finally {
                          setOrbPreviewActive(null);
                        }
                      }}
                      className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-canvas)] px-2.5 py-1 text-[11px] font-[family-name:var(--font-mono)] text-[var(--text-muted)] hover:text-[var(--text-primary)]"
                    >
                      {emo}
                    </button>
                  )
                )}
                <button
                  type="button"
                  onClick={async () => {
                    setOrbPreviewActive("Speaking (no audio)");
                    try {
                      await invoke("force_orb_preview_state", { operational: "Speaking", emotion: "Neutral" });
                    } catch (err: any) {
                      setErrorMessage(`Speaking animation test failed: ${err}`);
                    } finally {
                      setOrbPreviewActive(null);
                    }
                  }}
                  className="rounded-full border border-[var(--accent-safe)] bg-[var(--accent-safe-bg)] px-3 py-1 text-[11px] font-[family-name:var(--font-mono)] font-semibold text-[var(--accent-safe)]"
                >
                  Test Speaking Animation (No Audio)
                </button>
              </div>
            </div>

            {/* A6: Test Voice */}
            <div className="space-y-2 py-2">
              <div className="flex items-center justify-between">
                <div>
                  <span className="text-sm font-semibold text-[var(--text-primary)]">Test Voice (Real TTS Path)</span>
                  <p className="text-xs text-[var(--text-muted)]">
                    Default chain: Edge-TTS → Gemini-TTS → Windows Speech. Logs every stage and any error.
                  </p>
                </div>
                <button
                  type="button"
                  disabled={voiceTesting}
                  onClick={async () => {
                    setVoiceTesting(true);
                    setVoiceTestError(null);
                    setVoiceTestLog(["Starting TTS pipeline test..."]);
                    try {
                      const res = await invoke<{ engine: string; bytes_synthesized: number; steps: string[] }>(
                        "test_voice_pipeline"
                      );
                      setVoiceTestLog(res.steps || ["Completed"]);
                    } catch (err: any) {
                      setVoiceTestError(String(err));
                    } finally {
                      setVoiceTesting(false);
                    }
                  }}
                  className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)] disabled:opacity-50"
                >
                  {voiceTesting ? "Testing..." : "Test voice"}
                </button>
              </div>
              {voiceTestLog.length > 0 && (
                <div className="rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-canvas)] p-2.5 font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-primary)] space-y-0.5">
                  {voiceTestLog.map((line, i) => (
                    <div key={i}>• {line}</div>
                  ))}
                </div>
              )}
              {voiceTestError && (
                <div className="rounded-lg border border-[var(--accent-risk)] bg-[var(--accent-risk-bg)] p-2.5 font-[family-name:var(--font-mono)] text-[11px] text-[var(--accent-risk)]">
                  TTS Error: {voiceTestError}
                </div>
              )}
            </div>
          </div>

          {/* Alarms & Morning Briefing (Parts 1 & 2) */}
          <div className="space-y-4 pt-2 border-t border-[var(--border-hairline)]">
            <h3 className="font-[family-name:var(--font-mono)] text-xs font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              Alarms &amp; Morning Briefing
            </h3>

            {/* Test Alarm in 10s & Wake Timer */}
            <div className="flex flex-wrap items-center justify-between gap-2 py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">Alarms &amp; Power Disclosure</span>
                <p className="text-xs text-[var(--text-muted)]">
                  Alarms will NOT fire while the laptop is asleep or shut down unless a Windows wake timer is configured.
                </p>
              </div>
              <button
                type="button"
                onClick={async () => {
                  try {
                    const msg = await invoke<string>("test_alarm_10s");
                    setStatusMessage(msg);
                  } catch (err: any) {
                    setErrorMessage(String(err));
                  }
                }}
                className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)]"
              >
                Test alarm in 10 seconds
              </button>
            </div>

            <div className="flex items-center justify-between py-2 border-b border-[var(--border-subtle)]">
              <div>
                <span className="text-sm font-semibold text-[var(--text-primary)]">
                  Windows Task Scheduler Wake Timer (Optional)
                </span>
                <p className="text-xs text-[var(--text-muted)]">
                  OFF by default. Attempts to register a Windows scheduled wake task for your morning briefing time.
                </p>
              </div>
              <input
                type="checkbox"
                aria-label="Windows Task Scheduler Wake Timer"
                checked={wakeTimerEnabled}
                onChange={async (e) => {
                  const en = e.target.checked;
                  setWakeTimerEnabled(en);
                  try {
                    const msg = await invoke<string>("configure_wake_timer_cmd", {
                      enabled: en,
                      hhmm: briefingPrefs.schedule_hhmm,
                    });
                    setStatusMessage(msg);
                  } catch (err: any) {
                    setErrorMessage(String(err));
                  }
                }}
                className="w-4 h-4 accent-[var(--bg-ink)]"
              />
            </div>

            {/* Morning Briefing Schedule & Preferences */}
            <div className="space-y-2 py-2 border-b border-[var(--border-subtle)]">
              <div className="flex flex-wrap gap-3 items-center">
                <label className="text-xs font-[family-name:var(--font-mono)]">
                  Time:{" "}
                  <input
                    type="time"
                    value={briefingPrefs.schedule_hhmm}
                    onChange={(e) => setBriefingPrefs((p) => ({ ...p, schedule_hhmm: e.target.value }))}
                    className="border border-[var(--border-hairline)] rounded px-2 py-0.5 bg-[var(--bg-canvas)]"
                  />
                </label>
                <label className="text-xs font-[family-name:var(--font-mono)]">
                  Window (h):{" "}
                  <input
                    type="number"
                    min={1}
                    max={168}
                    value={briefingPrefs.window_hours}
                    onChange={(e) =>
                      setBriefingPrefs((p) => ({ ...p, window_hours: Number(e.target.value) || 24 }))
                    }
                    className="border border-[var(--border-hairline)] rounded px-2 py-0.5 w-16 bg-[var(--bg-canvas)]"
                  />
                </label>
                <label className="text-xs font-[family-name:var(--font-mono)]">
                  Language:{" "}
                  <select
                    value={briefingPrefs.language}
                    onChange={(e) =>
                      setBriefingPrefs((p) => ({
                        ...p,
                        language: e.target.value as "English" | "Hinglish",
                      }))
                    }
                    className="border border-[var(--border-hairline)] rounded px-2 py-0.5 bg-[var(--bg-surface)]"
                  >
                    <option value="English">English</option>
                    <option value="Hinglish">Hinglish</option>
                  </select>
                </label>
                <label className="text-xs font-[family-name:var(--font-mono)] flex items-center gap-1">
                  <input
                    type="checkbox"
                    checked={briefingPrefs.weekdays_only}
                    onChange={(e) =>
                      setBriefingPrefs((p) => ({ ...p, weekdays_only: e.target.checked }))
                    }
                  />
                  Weekdays only
                </label>
                <label className="text-xs font-[family-name:var(--font-mono)] flex items-center gap-1">
                  <input
                    type="checkbox"
                    checked={briefingPrefs.telegram_push_enabled}
                    onChange={(e) =>
                      setBriefingPrefs((p) => ({ ...p, telegram_push_enabled: e.target.checked }))
                    }
                  />
                  Telegram push
                </label>
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    await invoke("save_briefing_preferences", { prefs: briefingPrefs });
                    setStatusMessage("Morning briefing preferences saved.");
                  }}
                  className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1 text-xs font-[family-name:var(--font-mono)]"
                >
                  Save Briefing Schedule
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await invoke("run_morning_briefing_now", { forceRefresh: true });
                      setStatusMessage("Morning briefing generated. Open Briefing tab in console.");
                    } catch (err: any) {
                      setErrorMessage(String(err));
                    }
                  }}
                  className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-3 py-1 text-xs font-[family-name:var(--font-mono)]"
                >
                  Run briefing now
                </button>
                <button
                  type="button"
                  onClick={() => invoke("test_briefing_notification")}
                  className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1 text-xs font-[family-name:var(--font-mono)]"
                >
                  Test notification
                </button>
              </div>
            </div>

            {/* Connected Accounts (Google OAuth + Generic IMAP) */}
            <div className="space-y-2 py-2 border-b border-[var(--border-subtle)]">
              <span className="text-sm font-semibold text-[var(--text-primary)]">
                Connected Mailboxes &amp; Calendars ({briefingAccounts.length})
              </span>
              <p className="text-xs text-[var(--text-muted)]">
                Read-only scopes (gmail.readonly, calendar.readonly, tasks.readonly). Tokens stay in Windows Credential Manager.
                Note: if your Google Cloud OAuth app is left in &ldquo;Testing&rdquo; status, refresh tokens expire after ~7 days — publish your personal OAuth app to &ldquo;In production&rdquo; so tokens persist.
              </p>
              {briefingAccounts.map((acc) => (
                <div key={acc.id} className="flex justify-between items-center text-xs font-[family-name:var(--font-mono)] bg-[var(--bg-canvas)] px-3 py-1.5 rounded border border-[var(--border-hairline)]">
                  <span>
                    {acc.label} ({acc.email}) [{acc.kind}] {acc.needs_reconnect ? "— Re-connect Gmail!" : ""}
                  </span>
                  <button
                    type="button"
                    onClick={async () => {
                      const updated = await invoke<any>("disconnect_briefing_account", { accountId: acc.id });
                      setBriefingAccounts(updated);
                    }}
                    className="text-[var(--accent-risk)] underline"
                  >
                    Disconnect
                  </button>
                </div>
              ))}
              <div className="grid grid-cols-2 gap-2 pt-1">
                <input value={googleLabel} onChange={(e) => setGoogleLabel(e.target.value)} placeholder="Account label (e.g. Gmail personal)" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs" />
                <input value={googleEmail} onChange={(e) => setGoogleEmail(e.target.value)} placeholder="Email address" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs" />
                <input value={googleClientId} onChange={(e) => setGoogleClientId(e.target.value)} placeholder="Google OAuth Client ID" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs font-[family-name:var(--font-mono)]" />
                <input type="password" value={googleClientSecret} onChange={(e) => setGoogleClientSecret(e.target.value)} placeholder="Client Secret (if required)" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs font-[family-name:var(--font-mono)]" />
              </div>
              <button
                type="button"
                onClick={async () => {
                  try {
                    const acc = await invoke<any>("connect_google_account", {
                      clientId: googleClientId,
                      clientSecret: googleClientSecret || null,
                      label: googleLabel,
                      email: googleEmail,
                    });
                    setBriefingAccounts((prev) => [...prev, acc]);
                    setStatusMessage(`Connected ${acc.label}`);
                  } catch (err: any) {
                    setErrorMessage(`Google OAuth failed: ${err}`);
                  }
                }}
                className="rounded-full border border-[var(--bg-ink)] bg-[var(--bg-surface)] px-3 py-1 text-xs font-[family-name:var(--font-mono)]"
              >
                Connect Google (Browser PKCE)
              </button>

              <div className="grid grid-cols-3 gap-2 pt-2">
                <input value={imapLabel} onChange={(e) => setImapLabel(e.target.value)} placeholder="IMAP label (College)" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs" />
                <input value={imapEmail} onChange={(e) => setImapEmail(e.target.value)} placeholder="IMAP user/email" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs" />
                <input value={imapHost} onChange={(e) => setImapHost(e.target.value)} placeholder="IMAP host" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs font-[family-name:var(--font-mono)]" />
                <input type="number" value={imapPort} onChange={(e) => setImapPort(Number(e.target.value) || 993)} placeholder="993" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs font-[family-name:var(--font-mono)]" />
                <input type="password" value={imapPass} onChange={(e) => setImapPass(e.target.value)} placeholder="App password" className="border border-[var(--border-hairline)] rounded px-2 py-1 text-xs font-[family-name:var(--font-mono)]" />
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const acc = await invoke<any>("add_imap_account", {
                        label: imapLabel || "IMAP",
                        email: imapEmail,
                        host: imapHost,
                        port: imapPort,
                        appPassword: imapPass,
                      });
                      setBriefingAccounts((prev) => [...prev, acc]);
                      setImapPass("");
                      setStatusMessage(`Added IMAP account ${acc.label}`);
                    } catch (err: any) {
                      setErrorMessage(String(err));
                    }
                  }}
                  className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1 text-xs font-[family-name:var(--font-mono)]"
                >
                  Add IMAP
                </button>
              </div>
            </div>

            {/* Learned Rules & Privacy Disclosure */}
            <div className="space-y-1.5">
              <span className="text-xs font-[family-name:var(--font-mono)] font-semibold text-[var(--text-muted)]">
                Learned Importance Rules ({briefingRules.length})
              </span>
              {briefingRules.map((r) => (
                <div key={r.id} className="flex justify-between text-xs font-[family-name:var(--font-mono)] bg-[var(--bg-canvas)] px-2 py-1 rounded">
                  <span>&ldquo;{r.pattern}&rdquo; → {r.target_importance}</span>
                  <button
                    type="button"
                    onClick={async () => {
                      await invoke("delete_briefing_rule_cmd", { id: r.id });
                      setBriefingRules((prev) => prev.filter((x) => x.id !== r.id));
                    }}
                    className="text-[var(--accent-risk)]"
                  >
                    Delete
                  </button>
                </div>
              ))}
              <p className="text-[11px] text-[var(--text-muted)] bg-[var(--bg-canvas)] p-2 rounded border border-[var(--border-hairline)]">
                <strong>Privacy Disclosure:</strong> Only email sender, subject, and HTML-stripped body (truncated to 1500 chars) are sent to your active provider chain ({lastServed || "configured provider"}) for read-only classification. OTP codes and email bodies are never logged.
              </p>
            </div>
          </div>

          {/* Jarvis: Proactive Watchers (2.1) */}
          <section className="space-y-3 border-t border-[var(--border-hairline)] pt-4">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-widest text-[var(--text-primary)] font-semibold">
              Proactive Watchers (Heartbeat)
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              Runs cheap local checks on the shared scheduler and notifies only when state changes.
              Quiet hours ({watcherCfg.quiet_start}–{watcherCfg.quiet_end}) suppress all watcher alerts except alarms.
            </p>
            <div className="grid grid-cols-2 gap-2 text-xs">
              {(
                [
                  ["battery_enabled", "Battery low / full / unplugged"],
                  ["internet_enabled", "Internet lost / restored"],
                  ["disk_enabled", "Disk free space below threshold"],
                  ["tasks_enabled", "Long-running task / mission finished"],
                  ["health_enabled", "Ruby own health (providers / Gmail)"],
                  ["telegram_push", "Push watcher alerts to Telegram"],
                  ["quiet_hours_enabled", "Enforce quiet hours (23:00–07:00)"],
                ] as const
              ).map(([key, label]) => (
                <label key={key} className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(watcherCfg[key])}
                    onChange={(e) =>
                      setWatcherCfg((prev) => ({ ...prev, [key]: e.target.checked }))
                    }
                  />
                  <span>{label}</span>
                </label>
              ))}
            </div>
            <button
              type="button"
              onClick={async () => {
                try {
                  await invoke("save_watcher_config", { config: watcherCfg });
                  setStatusMessage("Watcher settings saved.");
                } catch (err) {
                  setErrorMessage(String(err));
                }
              }}
              className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)] hover:bg-stone-50"
            >
              Save Watcher Settings
            </button>
          </section>

          {/* Jarvis: Routines (2.2) */}
          <section className="space-y-3 border-t border-[var(--border-hairline)] pt-4">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-widest text-[var(--text-primary)] font-semibold">
              Routines
            </h3>
            <p className="text-xs text-[var(--text-muted)]">
              One-phrase chains of existing policy-checked actions (e.g. &ldquo;study mode: open VS Code, mute volume, start 25 min timer&rdquo;).
            </p>
            <div className="flex gap-2">
              <input
                value={newRoutineInput}
                onChange={(e) => setNewRoutineInput(e.target.value)}
                placeholder="study mode: open VS Code, mute volume, start 25 min timer"
                className="flex-1 border border-[var(--border-hairline)] rounded-lg px-3 py-1.5 text-xs font-[family-name:var(--font-mono)] bg-[var(--bg-surface)]"
              />
              <button
                type="button"
                onClick={async () => {
                  try {
                    const prev = await invoke<typeof routinePreview>("parse_routine_preview", {
                      definition: newRoutineInput,
                    });
                    setRoutinePreview(prev);
                    setErrorMessage(null);
                  } catch (err) {
                    setErrorMessage(String(err));
                  }
                }}
                className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)]"
              >
                Preview Steps
              </button>
            </div>
            {routinePreview && (
              <div className="p-3 rounded-lg border border-[var(--border-hairline)] bg-[var(--bg-canvas)] text-xs space-y-2">
                <div className="font-[family-name:var(--font-mono)] font-semibold">
                  Preview: {routinePreview.name} ({routinePreview.steps.length} steps)
                </div>
                <ul className="list-disc pl-4 font-[family-name:var(--font-mono)] text-[11px]">
                  {routinePreview.steps.map((s, idx) => (
                    <li key={idx}>{JSON.stringify(s.action)}</li>
                  ))}
                </ul>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await invoke("save_routine", { routine: routinePreview });
                      const list = await invoke<typeof routinesList>("list_routines");
                      setRoutinesList(list);
                      setRoutinePreview(null);
                      setNewRoutineInput("");
                      setStatusMessage("Routine saved.");
                    } catch (err) {
                      setErrorMessage(String(err));
                    }
                  }}
                  className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-4 py-1 text-xs font-[family-name:var(--font-mono)]"
                >
                  Save Routine
                </button>
              </div>
            )}
            {routinesList.length > 0 && (
              <div className="space-y-1">
                {routinesList.map((r) => (
                  <div
                    key={r.id}
                    className="flex items-center justify-between border border-[var(--border-hairline)] rounded-lg px-3 py-1.5 text-xs bg-[var(--bg-surface)]"
                  >
                    <span>
                      <strong>{r.name}</strong> ({r.steps.length} steps{r.builtin ? ", built-in" : ""})
                    </span>
                    <div className="flex gap-2">
                      <button
                        type="button"
                        onClick={() => invoke("run_routine_cmd", { nameOrId: r.id })}
                        className="rounded-full border border-[var(--border-hairline)] px-3 py-0.5 text-[11px] font-[family-name:var(--font-mono)]"
                      >
                        Run
                      </button>
                      {!r.builtin && (
                        <button
                          type="button"
                          onClick={async () => {
                            await invoke("delete_routine", { id: r.id });
                            setRoutinesList(await invoke("list_routines"));
                          }}
                          className="rounded-full border border-[var(--accent-risk)] text-[var(--accent-risk)] px-3 py-0.5 text-[11px] font-[family-name:var(--font-mono)]"
                        >
                          Delete
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>

          {/* Jarvis: Persona, Language & Streaming Speech (2.6) */}
          <section className="space-y-3 border-t border-[var(--border-hairline)] pt-4">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-widest text-[var(--text-primary)] font-semibold">
              Persona &amp; Streaming Speech
            </h3>
            <div className="grid grid-cols-2 gap-3 text-xs">
              <div>
                <label className="block font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-muted)] mb-1">Persona</label>
                <select
                  value={personaCfg.mode}
                  onChange={(e) =>
                    setPersonaCfg((p) => ({ ...p, mode: e.target.value as "neutral" | "butler" }))
                  }
                  className="w-full border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                >
                  <option value="neutral">Neutral (default)</option>
                  <option value="butler">Butler (short &amp; dry)</option>
                </select>
              </div>
              <div>
                <label className="block font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-muted)] mb-1">Address User As</label>
                <input
                  value={personaCfg.user_name}
                  onChange={(e) => setPersonaCfg((p) => ({ ...p, user_name: e.target.value }))}
                  className="w-full border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                />
              </div>
              <div>
                <label className="block font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-muted)] mb-1">Reply Language</label>
                <select
                  value={personaCfg.language}
                  onChange={(e) =>
                    setPersonaCfg((p) => ({
                      ...p,
                      language: e.target.value as "english" | "hinglish" | "tamil_english",
                    }))
                  }
                  className="w-full border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                >
                  <option value="english">English</option>
                  <option value="hinglish">Hinglish</option>
                  <option value="tamil_english">Tamil-English</option>
                </select>
              </div>
              <label className="flex items-center gap-2 cursor-pointer mt-4">
                <input
                  type="checkbox"
                  checked={personaCfg.streaming_tts_enabled}
                  onChange={(e) =>
                    setPersonaCfg((p) => ({ ...p, streaming_tts_enabled: e.target.checked }))
                  }
                />
                <span>Stream TTS sentence-by-sentence (starts fast)</span>
              </label>
            </div>
            <button
              type="button"
              onClick={async () => {
                try {
                  await invoke("save_persona_config", { persona: personaCfg });
                  setStatusMessage("Persona & speech settings saved.");
                } catch (err) {
                  setErrorMessage(String(err));
                }
              }}
              className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)] hover:bg-stone-50"
            >
              Save Persona &amp; Speech
            </button>
          </section>

          {/* Offline Whisper, Startup, Logging, Orb Performance & Settings Backup (A5, A6, B2, B4, C2) */}
          <section className="space-y-3 border-t border-[var(--border-hairline)] pt-4">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-widest text-[var(--text-primary)] font-semibold">
              System, Offline STT &amp; Reliability
            </h3>
            <div className="grid grid-cols-2 gap-3 text-xs">
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(config.windows_startup_enabled)}
                  onChange={async (e) => {
                    try {
                      const actual = await invoke<boolean>("set_windows_startup_cmd", {
                        enable: e.target.checked,
                      });
                      setConfig((c) => ({ ...c, windows_startup_enabled: actual }));
                      setStatusMessage(`Windows Startup ${actual ? "enabled" : "disabled"} (verified).`);
                    } catch (err) {
                      setErrorMessage(String(err));
                    }
                  }}
                />
                <span>Start Ruby with Windows (default OFF)</span>
              </label>

              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={Boolean(config.whisper_offline_enabled)}
                  onChange={(e) =>
                    setConfig((c) => ({ ...c, whisper_offline_enabled: e.target.checked }))
                  }
                />
                <span>Offline Whisper Fallback (default OFF)</span>
              </label>

              <div>
                <label className="block font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-muted)] mb-1">
                  Whisper Model Size (CPU-only)
                </label>
                <div className="flex gap-2">
                  <select
                    value={config.whisper_model_size ?? "tiny"}
                    onChange={(e) =>
                      setConfig((c) => ({
                        ...c,
                        whisper_model_size: e.target.value as "tiny" | "base" | "small",
                      }))
                    }
                    className="border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                  >
                    <option value="tiny">tiny (~75 MB)</option>
                    <option value="base">base (~142 MB)</option>
                    <option value="small">small (~466 MB)</option>
                  </select>
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        const plan = await invoke<typeof whisperPlan>("prepare_whisper_download_cmd", {
                          size: config.whisper_model_size ?? "tiny",
                        });
                        setWhisperPlan(plan);
                      } catch (err) {
                        setErrorMessage(String(err));
                      }
                    }}
                    className="rounded-full border border-[var(--border-hairline)] px-3 py-1 text-[11px] font-[family-name:var(--font-mono)]"
                  >
                    Check Model
                  </button>
                </div>
              </div>

              <div>
                <label className="block font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-muted)] mb-1">
                  Log Level &amp; Orb Performance
                </label>
                <div className="flex gap-2">
                  <select
                    value={config.log_level ?? "info"}
                    onChange={(e) =>
                      setConfig((c) => ({
                        ...c,
                        log_level: e.target.value as "error" | "warn" | "info" | "debug",
                      }))
                    }
                    className="border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                  >
                    <option value="error">ERROR</option>
                    <option value="warn">WARN</option>
                    <option value="info">INFO</option>
                    <option value="debug">DEBUG</option>
                  </select>
                  <select
                    value={config.orb_performance_mode ?? "balanced"}
                    onChange={(e) =>
                      setConfig((c) => ({
                        ...c,
                        orb_performance_mode: e.target.value as "balanced" | "performance",
                      }))
                    }
                    className="border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                  >
                    <option value="balanced">Orb: Balanced (12/30 fps)</option>
                    <option value="performance">Orb: Performance (8/24 fps)</option>
                  </select>
                </div>
              </div>
            </div>

            {whisperPlan && (
              <div className="p-2.5 rounded-lg border border-[var(--accent-warn)] bg-[var(--accent-warn-bg)] text-[11px] font-[family-name:var(--font-mono)] text-[var(--accent-warn)]">
                <div>Size: {whisperPlan.size_mb} MB | Path: {whisperPlan.target_path}</div>
                <div>{whisperPlan.speed_warning}</div>
              </div>
            )}

            <div className="space-y-2 pt-2">
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const json = await invoke<string>("export_settings_json");
                      setExportedJson(json);
                      setStatusMessage("Exported settings JSON (secrets excluded).");
                    } catch (err) {
                      setErrorMessage(String(err));
                    }
                  }}
                  className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-4 py-1 text-xs font-[family-name:var(--font-mono)]"
                >
                  Export Settings JSON
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const diffs = await invoke<typeof importDiff>("preview_settings_import", {
                        rawJson: importJsonText,
                      });
                      setImportDiff(diffs);
                      setErrorMessage(null);
                    } catch (err) {
                      setErrorMessage(String(err));
                    }
                  }}
                  className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-4 py-1 text-xs font-[family-name:var(--font-mono)]"
                >
                  Preview Import Diff
                </button>
                {importDiff.length > 0 && (
                  <button
                    type="button"
                    onClick={async () => {
                      try {
                        await invoke("apply_settings_import", { rawJson: importJsonText });
                        setImportDiff([]);
                        setStatusMessage("Imported settings applied.");
                      } catch (err) {
                        setErrorMessage(String(err));
                      }
                    }}
                    className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-4 py-1 text-xs font-[family-name:var(--font-mono)]"
                  >
                    Apply Import ({importDiff.length} changes)
                  </button>
                )}
              </div>
              {exportedJson && (
                <textarea
                  readOnly
                  value={exportedJson}
                  rows={3}
                  className="w-full border border-[var(--border-hairline)] rounded p-2 text-[10px] font-[family-name:var(--font-mono)] bg-[var(--bg-canvas)]"
                />
              )}
              <textarea
                value={importJsonText}
                onChange={(e) => setImportJsonText(e.target.value)}
                placeholder="Paste settings JSON to preview diff & import (secrets are rejected)..."
                rows={2}
                className="w-full border border-[var(--border-hairline)] rounded p-2 text-[10px] font-[family-name:var(--font-mono)] bg-[var(--bg-surface)]"
              />
              {importDiff.length > 0 && (
                <div className="p-2 rounded border border-[var(--border-hairline)] bg-[var(--bg-canvas)] text-[11px] font-[family-name:var(--font-mono)]">
                  {importDiff.map((d, i) => (
                    <div key={i}>
                      {d.field}: {d.old_value} -&gt; {d.new_value}
                    </div>
                  ))}
                </div>
              )}
            </div>
          </section>

          {/* Memory & Conversation Summaries (B4, C2, D1, F4) */}
          <section className="space-y-3 border-t border-[var(--border-hairline)] pt-4">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-widest text-[var(--text-primary)] font-semibold">
              Memory &amp; Conversation Summaries
            </h3>
            <div className="grid grid-cols-2 gap-3 text-xs">
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={memSettings.proposals_enabled}
                  onChange={(e) => setMemSettings((m) => ({ ...m, proposals_enabled: e.target.checked }))}
                />
                <span>Memory Proposals (default ON)</span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={memSettings.pause_for_session}
                  onChange={(e) => setMemSettings((m) => ({ ...m, pause_for_session: e.target.checked }))}
                />
                <span>Pause proposals for this conversation</span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={memSettings.summaries_enabled}
                  onChange={(e) => setMemSettings((m) => ({ ...m, summaries_enabled: e.target.checked }))}
                />
                <span>Auto-summarize sessions (default ON)</span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={memSettings.embeddings_enabled}
                  onChange={(e) => setMemSettings((m) => ({ ...m, embeddings_enabled: e.target.checked }))}
                />
                <span>Meaning recall embeddings (Gemini + fallback)</span>
              </label>
              <div>
                <label className="block font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-muted)] mb-1">Max proposals / day</label>
                <input
                  type="number"
                  value={memSettings.max_proposals_per_day}
                  onChange={(e) => setMemSettings((m) => ({ ...m, max_proposals_per_day: Number(e.target.value) || 5 }))}
                  className="w-full border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                />
              </div>
              <div>
                <label className="block font-[family-name:var(--font-mono)] text-[11px] text-[var(--text-muted)] mb-1">Summary retention (days)</label>
                <input
                  type="number"
                  value={memSettings.summary_retention_days}
                  onChange={(e) => setMemSettings((m) => ({ ...m, summary_retention_days: Number(e.target.value) || 90 }))}
                  className="w-full border border-[var(--border-hairline)] rounded px-2 py-1 bg-[var(--bg-surface)]"
                />
              </div>
            </div>
            {memDbInfo && (
              <div className="flex items-center justify-between p-2 rounded border border-[var(--border-hairline)] bg-[var(--bg-canvas)] text-[11px] font-[family-name:var(--font-mono)]">
                <span>DB: {memDbInfo.path} ({(memDbInfo.size_bytes / 1024).toFixed(1)} KB)</span>
                <button
                  type="button"
                  onClick={() => invoke("open_memory_folder_cmd")}
                  className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-0.5 text-[11px]"
                >
                  Open folder
                </button>
              </div>
            )}
            <button
              type="button"
              onClick={async () => {
                try {
                  await invoke("save_memory_settings_cmd", { settings: memSettings });
                  setStatusMessage("Memory settings saved.");
                } catch (err) {
                  setErrorMessage(String(err));
                }
              }}
              className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)] hover:bg-stone-50"
            >
              Save Memory Settings
            </button>
          </section>

          {/* Connectors (API Skills) */}
          <section className="space-y-3 border-t border-[var(--border-hairline)] pt-5">
            <h3 className="font-[family-name:var(--font-mono)] text-xs uppercase tracking-wider font-semibold text-[var(--text-primary)]">
              Connectors (API Skills)
            </h3>
            <div className="flex flex-wrap items-end gap-2">
              <div className="flex-1 min-w-[200px]">
                <label
                  htmlFor="connectors-home-city"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Home City (Weather &amp; Sunrise)
                </label>
                <input
                  id="connectors-home-city"
                  type="text"
                  value={homeCity}
                  onChange={(e) => setHomeCity(e.target.value)}
                  placeholder="e.g. Chennai"
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2.5 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                />
              </div>
              <button
                type="button"
                onClick={async () => {
                  try {
                    const saved = await invoke<string>("set_home_city_cmd", { city: homeCity });
                    setHomeCity(saved);
                    setStatusMessage(`Home city saved: ${saved}`);
                  } catch (err) {
                    setErrorMessage(String(err));
                  }
                }}
                className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)]"
              >
                Save Home City
              </button>
              <div className="w-28">
                <label
                  htmlFor="connectors-home-country"
                  className="block font-[family-name:var(--font-mono)] text-[10px] uppercase text-[var(--text-muted)] mb-1"
                >
                  Home Country
                </label>
                <input
                  id="connectors-home-country"
                  type="text"
                  maxLength={2}
                  value={config.home_country ?? "IN"}
                  onChange={(e) =>
                    setConfig((p) => ({ ...p, home_country: e.target.value.toUpperCase() }))
                  }
                  className="w-full bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded-lg px-2 py-1.5 text-xs font-[family-name:var(--font-mono)]"
                />
              </div>
              <button
                type="button"
                onClick={async () => {
                  try {
                    const saved = await invoke<string>("set_home_country_cmd", {
                      country: config.home_country ?? "IN",
                    });
                    setConfig((p) => ({ ...p, home_country: saved }));
                    setStatusMessage(`Home country saved: ${saved}`);
                  } catch (err) {
                    setErrorMessage(String(err));
                  }
                }}
                className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1.5 text-xs font-[family-name:var(--font-mono)]"
              >
                Save Country
              </button>
            </div>
            <div className="space-y-2">
              {apiSkills.map((sk) => (
                <div
                  key={sk.id}
                  className="flex flex-col gap-2 p-3 border border-[var(--border-hairline)] rounded-lg bg-[var(--bg-canvas)] text-xs"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div>
                      <span className="font-semibold text-[var(--text-primary)]">{sk.name}</span>
                      <span className="ml-2 font-[family-name:var(--font-mono)] text-[10px] text-[var(--text-muted)]">
                        {sk.allowed_domain}
                      </span>
                      <p className="text-[11px] text-[var(--text-muted)] mt-0.5">{sk.description}</p>
                    </div>
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            const res = await invoke<{
                              ok: boolean;
                              latency_ms: number;
                              summary?: string;
                              error?: string;
                            }>("test_api_skill_cmd", { id: sk.id });
                            setApiTestStatus((prev) => ({
                              ...prev,
                              [sk.id]: res.ok
                                ? `OK (${res.latency_ms}ms)`
                                : `ERR (${res.latency_ms}ms): ${res.error}`,
                            }));
                          } catch (err) {
                            setApiTestStatus((prev) => ({ ...prev, [sk.id]: String(err) }));
                          }
                        }}
                        className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1 font-[family-name:var(--font-mono)] text-[10px]"
                      >
                        Test
                      </button>
                      <input
                        type="checkbox"
                        aria-label={`Toggle ${sk.name}`}
                        checked={sk.enabled}
                        onChange={async (e) => {
                          const next = e.target.checked;
                          try {
                            await invoke("toggle_api_skill_cmd", { id: sk.id, enabled: next });
                            setApiSkills((prev) =>
                              prev.map((item) =>
                                item.id === sk.id ? { ...item, enabled: next } : item
                              )
                            );
                          } catch (err) {
                            setErrorMessage(String(err));
                          }
                        }}
                      />
                    </div>
                  </div>
                  {sk.requires_key && (
                    <div className="flex items-center gap-2">
                      <input
                        type="password"
                        value={apiKeyInputs[sk.id] || ""}
                        onChange={(e) =>
                          setApiKeyInputs((p) => ({ ...p, [sk.id]: e.target.value }))
                        }
                        placeholder="API Key (stored in Windows Credential Manager)"
                        className="flex-1 bg-[var(--bg-surface)] border border-[var(--border-hairline)] rounded px-2 py-1 text-[11px] font-[family-name:var(--font-mono)]"
                      />
                      <button
                        type="button"
                        onClick={async () => {
                          try {
                            await invoke("set_api_skill_key_cmd", {
                              id: sk.id,
                              key: apiKeyInputs[sk.id] || "",
                            });
                            setStatusMessage(`Saved API key for ${sk.name}`);
                          } catch (err) {
                            setErrorMessage(String(err));
                          }
                        }}
                        className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-3 py-1 font-[family-name:var(--font-mono)] text-[10px]"
                      >
                        Save Key
                      </button>
                    </div>
                  )}
                  {apiTestStatus[sk.id] && (
                    <div className="font-[family-name:var(--font-mono)] text-[10px] text-[var(--text-muted)]">
                      {apiTestStatus[sk.id]}
                    </div>
                  )}
                </div>
              ))}
            </div>
          </section>

          {/* Notifications */}
          {statusMessage && (
            <div
              role="status"
              className="p-3 rounded-lg border border-[var(--accent-safe)] bg-[var(--accent-safe-bg)] text-xs font-[family-name:var(--font-mono)] text-[var(--accent-safe)]"
            >
              {statusMessage}
            </div>
          )}
          {errorMessage && (
            <div
              role="alert"
              className="p-3 rounded-lg border border-[var(--accent-risk)] bg-[var(--accent-risk-bg)] text-xs font-[family-name:var(--font-mono)] text-[var(--accent-risk)]"
            >
              {errorMessage}
            </div>
          )}
        </div>

        {/* Footer Actions */}
        <div className="bg-[var(--bg-canvas)] px-6 py-4 border-t border-[var(--border-hairline)] flex justify-end gap-3">
          <button
            onClick={onClose}
            className="rounded-full border border-[var(--border-hairline)] bg-[var(--bg-surface)] px-5 py-2 text-xs font-medium text-[var(--text-primary)] hover:bg-stone-50"
          >
            Cancel
          </button>
          <button
            onClick={() => handleSave(false)}
            className="rounded-full bg-[var(--bg-ink)] text-[var(--text-on-ink)] px-6 py-2 text-xs font-medium hover:bg-black transition-colors"
          >
            Save Configuration
          </button>
        </div>
      </div>

      {/* Explicit Confirmation Dialog for Dangerous Flags */}
      {showConfirmModal && (
        <div
          role="alertdialog"
          aria-labelledby="confirm-dangerous-title"
          className="fixed inset-0 z-60 flex items-center justify-center bg-black/50 p-4"
        >
          <div className="bg-[var(--bg-surface)] border border-[var(--accent-risk)] rounded-2xl p-6 max-w-md w-full shadow-2xl">
            <span className="inline-flex items-center gap-2 rounded-full border border-[var(--accent-risk)] bg-[var(--accent-risk-bg)] px-3.5 py-1 font-[family-name:var(--font-mono)] text-[11px] uppercase tracking-wider text-[var(--accent-risk)]">
              Safety Warning
            </span>
            <h4 id="confirm-dangerous-title" className="font-[family-name:var(--font-display)] text-xl font-bold mt-2 text-[var(--text-primary)]">
              Enable Dangerous Feature?
            </h4>
            <p className="text-xs text-[var(--text-muted)] mt-2 leading-relaxed">
              You are turning on <strong>{pendingFlag}</strong>. This grants Ruby autonomy or remote exposure.
              Per safety policy, all dangerous features should remain disabled unless strictly necessary.
            </p>
            <div className="mt-6 flex justify-end gap-3">
              <button
                onClick={() => {
                  setShowConfirmModal(false);
                  setPendingFlag(null);
                }}
                className="rounded-full border border-[var(--border-hairline)] px-4 py-1.5 text-xs font-[family-name:var(--font-mono)]"
              >
                Cancel
              </button>
              <button
                onClick={handleConfirmDangerous}
                className="rounded-full bg-[var(--accent-risk)] text-[var(--text-on-accent)] px-5 py-1.5 text-xs font-[family-name:var(--font-mono)] font-bold"
              >
                Confirm & Enable
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
