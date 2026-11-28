//! Ruby Desktop Tauri 2.0 Application Shell.
//! Coordinates the transparent floating Liquid Orb window,
//! the Editorial Control Console, typed IPC, and Win32 window properties.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, Window};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMNCRENDERINGPOLICY,
        DWMNCRP_DISABLED, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
    },
    UI::Controls::MARGINS,
    UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowDisplayAffinity, SetWindowLongW, GWL_EXSTYLE,
        WINDOW_DISPLAY_AFFINITY, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW,
    },
};

use ruby_core::chat::ChatSession;
use ruby_core::tts::{
    EdgeTtsEngine, GeminiTtsEngine, TtsFallbackChain, TtsPlaybackController, WindowsSpeechEngine,
};
use ruby_core::OrbVisualState;
use ruby_dictation::SystemDictationEngine;
use ruby_gemini::ChatClient;
use ruby_platform::{HotKeyAction, KeyboardHookHandle, WindowsDesktopController};
use ruby_remote::{ChannelAdapter, TelegramAdapter};
use ruby_voice::CpalAudioCapture;

pub mod commands;

pub struct AppState {
    pub orb_sm: Arc<Mutex<ruby_core::OrbStateMachine>>,
    pub seq_counter: Arc<AtomicU64>,
    pub click_through: AtomicBool,
    pub remote_adapter: Arc<TelegramAdapter>,
    pub provider_chain: Arc<ruby_core::provider_chain::ProviderChain>,
    pub chat_client: Arc<dyn ChatClient>,
    pub chat_session: Arc<tokio::sync::Mutex<ChatSession>>,
    pub tts_chain: Arc<TtsFallbackChain>,
    pub tts_playback: Arc<TtsPlaybackController>,
    pub tool_manager: Arc<ruby_mcp::PolicyGatedToolManager>,
    pub memory_store: Arc<dyn ruby_memory::MemoryStore>,
    pub sqlite_store: Arc<ruby_memory::SqliteMemoryStore>,
    pub alarm_scheduler: Arc<ruby_core::alarms::SharedScheduler>,
    pub briefing_accounts: Arc<Mutex<Vec<ruby_core::briefing::ConnectedAccountConfig>>>,
    pub briefing_prefs: Arc<Mutex<ruby_core::briefing::BriefingPreferences>>,
    pub last_briefing_report: Arc<Mutex<Option<ruby_core::briefing::MorningBriefingReport>>>,
    pub computer_use_kill_switch: Arc<ruby_actions::computer_use::KillSwitchToken>,
    pub computer_use_audit: Arc<Mutex<Vec<ruby_actions::computer_use::StepRecord>>>,
    pub computer_use_active_goal: Arc<Mutex<Option<String>>>,
    pub voice_live_manager: Arc<ruby_core::voice_live::VoiceLiveManager>,
    pub bg_supervisor: Arc<ruby_core::tasks::BackgroundTaskSupervisor>,
    pub logger: Arc<ruby_core::RedactedJsonLogger>,
    pub metrics: Arc<ruby_core::MetricsCollector>,
    pub mission_active_summary: Arc<Mutex<Option<ruby_core::mission::MissionSummary>>>,
    pub mission_kill_switch: Arc<AtomicBool>,
    pub task_router: Arc<ruby_core::TaskRouter>,
    pub watcher_engine: Arc<ruby_core::watchers::WatcherEngine>,
    pub awareness_guard: ruby_core::screen_awareness::ScreenAwarenessGuard,
    pub persona_config: Arc<Mutex<ruby_core::persona::PersonaConfig>>,
    pub tts_cancel_token: Arc<AtomicBool>,
    pub quiet_mode: Arc<AtomicBool>,
    pub pending_system_confirmations: Arc<Mutex<std::collections::HashMap<String, String>>>,
    pub private_chat: Arc<AtomicBool>,
    pub last_memory_id: Arc<Mutex<Option<i64>>>,
    pub memory_settings: Arc<Mutex<ruby_core::memory_manager::MemorySettings>>,
    pub pending_memory_deletes: Arc<Mutex<std::collections::HashMap<String, Vec<i64>>>>,
    pub api_skill_executor: Arc<ruby_core::api_skills::ApiSkillExecutor>,
    pub disabled_api_skills: Arc<Mutex<std::collections::HashSet<String>>>,
    pub last_failed_skill: Arc<Mutex<Option<(ruby_core::api_skills::RoutedSkillCall, String)>>>,
    pub provider_chat_client: Arc<ruby_core::provider_chain::ProviderChainChatClient>,
    pub read_every_reply_aloud: Arc<AtomicBool>,
    pub chat_thinking_level: Arc<Mutex<String>>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct SequencedOrbEvent {
    pub seq: u64,
    pub state: OrbVisualState,
}

pub fn emit_orb_state(app: &tauri::AppHandle, seq_counter: &AtomicU64, state: OrbVisualState) {
    let seq = seq_counter.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = app.emit("orb_state_changed", &SequencedOrbEvent { seq, state });
}

/// Corner preference constant: DWMWCP_DONOTROUND = 1
const DWMWCP_DONOTROUND: u32 = 1;

/// Configures the orb window for full per-pixel transparency, no frame, no border, no shadow,
/// no rounded corners, excluded from Alt+Tab and taskbar, non-activating.
///
/// Root cause of white box (A1):
///   - WebView2 background defaults to opaque white. Tauri `transparent: true` sets the
///     WebView2Controller background via ICoreWebView2Controller::put_DefaultBackgroundColor
///     but only if the window is composited. DWMNCRP_DISABLED alone is insufficient.
///   - DWMWA_WINDOW_CORNER_PREFERENCE must be set to DWMWCP_DONOTROUND so Windows 11
///     does not clip the transparent region with rounded borders.
///   - DwmExtendFrameIntoClientArea with all margins = -1 enables per-pixel alpha blending.
///
/// UNVERIFIED-ON-DEVICE: visual result requires a live Windows session with DWM active.
pub fn configure_orb_window_win32(window: &Window) {
    if let Ok(hwnd_val) = window.hwnd() {
        let hwnd = HWND(hwnd_val.0 as *mut _);
        unsafe {
            // 1. Window style: TOOLWINDOW (no Alt+Tab) | NOACTIVATE | LAYERED; clear APPWINDOW
            let current_ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let target_ex = (current_ex & !(WS_EX_APPWINDOW.0 as i32))
                | (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0) as i32;
            SetWindowLongW(hwnd, GWL_EXSTYLE, target_ex);

            // 2. Exclude from screen captures (WDA_EXCLUDEFROMCAPTURE = 0x11)
            //    Default: ON. Settings toggle calls set_window_display_affinity_live().
            let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(0x11));

            // 3. Disable DWM non-client rendering (removes all shadow/border chrome)
            let disable_nc: DWMNCRENDERINGPOLICY = DWMNCRP_DISABLED;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                &disable_nc as *const _ as *const _,
                std::mem::size_of::<DWMNCRENDERINGPOLICY>() as u32,
            );

            // 4. Disable rounded corners (Windows 11) - prevents clipping of transparent area
            let no_round: u32 = DWMWCP_DONOTROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &no_round as *const _ as *const _,
                std::mem::size_of::<u32>() as u32,
            );

            // 5. Extend DWM frame into client area (all margins = -1) for per-pixel alpha.
            //    This is the critical fix: without it WebView2 compositing doesn't blend alpha.
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }

        tracing::info!(
            transparent = true,
            decorations = false,
            shadow = false,
            skip_taskbar = true,
            dwm_nc_disabled = true,
            dwm_corner_donotround = true,
            dwm_frame_extended = true,
            wda_exclude_from_capture = true,
            "orb_window_win32_configured"
        );
    }
}

/// Updates the window display affinity live (for the debug screenshot toggle).
/// affinity=0 → normal (screenshottable); affinity=0x11 → excluded from capture.
pub fn set_window_display_affinity_live(window: &Window, allow_screenshots: bool) {
    if let Ok(hwnd_val) = window.hwnd() {
        let hwnd = HWND(hwnd_val.0 as *mut _);
        let affinity: u32 = if allow_screenshots { 0x00 } else { 0x11 };
        unsafe {
            let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(affinity));
        }
        tracing::info!(allow_screenshots, "orb_capture_affinity_updated");
    }
}

/// Snap corner enum for drag+snap logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SnapCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Work-area bounds for a monitor (logical pixels, DPI-independent on Windows).
#[derive(Debug, Clone, Copy)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Computes which corner is nearest to `(orb_x, orb_y)` within `work_area`,
/// then returns the final orb position (top-left of the window) with `margin` pixels inset.
/// Pure function: no Win32 calls, fully unit-testable.
pub fn snap_corner_position(
    orb_x: i32,
    orb_y: i32,
    orb_w: i32,
    orb_h: i32,
    work: WorkArea,
    margin: i32,
) -> (SnapCorner, i32, i32) {
    let orb_cx = orb_x + orb_w / 2;
    let orb_cy = orb_y + orb_h / 2;

    let work_cx = (work.left + work.right) / 2;
    let work_cy = (work.top + work.bottom) / 2;

    let corner = match (orb_cx < work_cx, orb_cy < work_cy) {
        (true, true) => SnapCorner::TopLeft,
        (false, true) => SnapCorner::TopRight,
        (true, false) => SnapCorner::BottomLeft,
        (false, false) => SnapCorner::BottomRight,
    };

    let (snap_x, snap_y) = match corner {
        SnapCorner::TopLeft => (work.left + margin, work.top + margin),
        SnapCorner::TopRight => (work.right - orb_w - margin, work.top + margin),
        SnapCorner::BottomLeft => (work.left + margin, work.bottom - orb_h - margin),
        SnapCorner::BottomRight => (work.right - orb_w - margin, work.bottom - orb_h - margin),
    };

    (corner, snap_x, snap_y)
}

/// Returns true if the current Windows foreground window is Ruby's own console window (B3).
pub fn is_foreground_ruby_console(console_hwnd: &std::sync::atomic::AtomicIsize) -> bool {
    let target = console_hwnd.load(Ordering::SeqCst);
    if target == 0 {
        return false;
    }
    #[cfg(windows)]
    unsafe {
        let fg = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        (fg.0 as isize) == target
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Finishes dictation and either routes the transcript to Ruby's console chat (B3)
/// when Ruby's console is focused, or pastes/types it into the active external app.
/// Any failure is logged and emitted visibly to both orb and console (B4).
async fn handle_dictation_finish(
    dictation_engine: &SystemDictationEngine,
    app_handle: &tauri::AppHandle,
    console_hwnd: &std::sync::atomic::AtomicIsize,
) {
    let target_proc = ruby_platform::elevation_check::get_foreground_process_name();
    let in_ruby_console = is_foreground_ruby_console(console_hwnd);
    let paste_into_target = !in_ruby_console;

    match dictation_engine
        .finish_and_route(target_proc.clone(), paste_into_target)
        .await
    {
        Ok((_budget, transcript)) => {
            if in_ruby_console && !transcript.trim().is_empty() {
                tracing::info!(len = transcript.len(), "dictation_routed_to_console_chat");
                let _ = app_handle.emit(
                    "dictation_chat_message",
                    serde_json::json!({ "text": transcript }),
                );
            }
            let backend_raw = dictation_engine
                .last_served_backend()
                .unwrap_or_else(|| "gemini primary".to_string());
            let dest_app = if paste_into_target {
                target_proc.as_deref()
            } else {
                None
            };
            let (route_notice, backend_label) =
                ruby_dictation::format_dictation_route_notice(dest_app, &backend_raw);
            let full_notice = format!("{route_notice} ({backend_label})");
            let _ = app_handle.emit("console_notice", &full_notice);
            let _ = app_handle.emit("toast_notification", &full_notice);
        }
        Err(ruby_dictation::DictationError::Insertion(ref s))
            if s.contains("ElevatedTargetBlocked") =>
        {
            let msg = "Target window is elevated (Administrator). Run Ruby as Administrator to dictate into elevated prompts.";
            tracing::warn!("dictation_elevated_target_blocked");
            let _ = app_handle.emit("dictation_error", serde_json::json!({ "message": msg }));
            let _ = app_handle.emit("console_notice", msg);
            let _ = app_handle.emit("toast_notification", msg);
        }
        Err(e) => {
            let msg = format!("Dictation error: {e}");
            tracing::error!(error = %e, "dictation_pipeline_failed");
            let _ = app_handle.emit("dictation_error", serde_json::json!({ "message": msg }));
            let _ = app_handle.emit("console_notice", &msg);
            let _ = app_handle.emit("toast_notification", &msg);
        }
    }
}

pub fn focus_existing_console_window() -> bool {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
        };
        let title: Vec<u16> = OsStr::new("Ruby Console")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            if let Ok(hwnd) = FindWindowW(None, PCWSTR(title.as_ptr())) {
                if !hwnd.0.is_null() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                    return true;
                }
            }
        }
    }
    false
}

pub fn run() {
    // B5: Single instance guard — focus existing console instead of starting a second orb/hook
    use ruby_platform::SingleInstanceGuard;
    let _single_instance = match ruby_platform::NamedSingleInstance::try_acquire(
        "Global\\RubyAssistantSingleInstance",
    ) {
        Ok(guard) if guard.is_first_instance() => Some(guard),
        Ok(_) => {
            let _ = focus_existing_console_window();
            tracing::info!("ruby_second_instance_focused_existing_console_and_exited");
            return;
        }
        Err(_) => None,
    };

    let is_diagnostic = std::env::args().any(|a| a == "--diagnostic");
    if is_diagnostic {
        println!("============================================================");
        println!("RUBY ASSISTANT - M1 WISPR FLOW DICTATION DIAGNOSTIC MODE");
        println!("============================================================");
        println!("* Low-Level Keyboard Hook: Ctrl+Win hold-to-talk (>=250ms)");
        println!("* Double-Tap: Hands-free toggle (<350ms interval)");
        println!("* Start Menu Suppression: VK_NONAME (0xFC) SendInput active");
        println!("* Cancel: Esc | Abort: Any 3rd key | Kill Switch: Ctrl+Alt+Shift+R");
        println!("* Audio: cpal 16kHz mono -> Energy VAD -> gemini-3.8-flash (thinkingLevel: low)");
        println!("* Insertion: SendInput Unicode (<64 chars) / Clipboard paste (>=64 chars)");
        println!("============================================================");
    }

    let unified_confirmations = Arc::new(ruby_policy::UnifiedConfirmationManager::new());
    let remote_confirmation_mgr =
        ruby_remote::ConfirmationManager::from_unified(Arc::clone(&unified_confirmations));

    let bot_token = ruby_remote::get_telegram_bot_token().unwrap_or_default();
    let remote_adapter = Arc::new(TelegramAdapter::with_confirmation_manager(
        bot_token,
        remote_confirmation_mgr,
    ));

    let startup_cfg = commands::get_app_config().unwrap_or_default();
    let gemini_key_for_chain = ruby_gemini::get_api_key_for_slot(ruby_gemini::KeySlot::Dictation)
        .or_else(ruby_gemini::get_dictation_api_key)
        .or_else(|| std::env::var("GEMINI_API_KEY").ok());
    let provider_chain = ruby_core::provider_chain::build_provider_chain(
        gemini_key_for_chain,
        std::env::var("GEMINI_SECONDARY_API_KEY").ok(),
        Some(startup_cfg.primary_model.clone()),
        Some(startup_cfg.fallback_model.clone()),
        None,
        std::env::var("FREELLMAPI_API_KEY").ok(),
        None,
    );
    let provider_chat_client = Arc::new(ruby_core::provider_chain::ProviderChainChatClient::new(
        Arc::clone(&provider_chain),
    ));
    provider_chat_client.set_thinking_level(&startup_cfg.chat_thinking_level);
    let chat_client: Arc<dyn ChatClient> = provider_chat_client.clone();
    let startup_t0 = std::time::Instant::now();
    let paths = ruby_config::RubyPaths::resolve();
    let trusted_roots = vec![paths.workspace_dir.clone()];
    let is_trusted = ruby_config::is_folder_trusted(&paths.workspace_dir, &trusted_roots);
    let system_prompt = ruby_config::build_system_prompt(Some(&paths.workspace_dir), is_trusted);
    let chat_session = Arc::new(tokio::sync::Mutex::new(ChatSession::with_system_prompt(
        system_prompt,
    )));
    let tts_chain = Arc::new(TtsFallbackChain::new(vec![
        Arc::new(EdgeTtsEngine::default()),
        Arc::new(GeminiTtsEngine),
        Arc::new(WindowsSpeechEngine),
    ]));
    let tts_playback = Arc::new(TtsPlaybackController::new());

    let orb_sm_ref = Arc::new(Mutex::new(ruby_core::OrbStateMachine::new()));
    let seq_counter_ref = Arc::new(AtomicU64::new(1));

    let tool_policy = Arc::new(
        ruby_policy::DefaultToolSecurityPolicy::with_allowed_domains(vec![
            "github.com".into(),
            "*.github.com".into(),
            "crates.io".into(),
            "docs.rs".into(),
        ]),
    );
    let sidecar_config = ruby_mcp::McpRegistry::default_playwright_config();
    let sidecar = Arc::new(ruby_mcp::PlaywrightSidecarManager::new(sidecar_config));
    let tool_manager = Arc::new(ruby_mcp::PolicyGatedToolManager::with_confirmations(
        tool_policy,
        sidecar,
        Arc::clone(&unified_confirmations),
    ));

    let db_path = ruby_memory::get_default_db_path();
    let sqlite_store: Arc<ruby_memory::SqliteMemoryStore> =
        match ruby_memory::SqliteMemoryStore::open(&db_path) {
            Ok(s) => Arc::new(s),
            Err(_) => Arc::new(ruby_memory::SqliteMemoryStore::open_in_memory().unwrap()),
        };
    let memory_store: Arc<dyn ruby_memory::MemoryStore> =
        Arc::clone(&sqlite_store) as Arc<dyn ruby_memory::MemoryStore>;

    let tz_offset = ruby_core::alarms::local_timezone_offset_secs();
    let alarm_scheduler = Arc::new(ruby_core::alarms::SharedScheduler::new(
        Arc::clone(&sqlite_store),
        Arc::new(ruby_core::alarms::SystemClock),
        tz_offset,
    ));
    remote_adapter.set_alarm_scheduler(Arc::clone(&alarm_scheduler));
    remote_adapter.set_doctor_provider(Arc::new(|| {
        let cfg = commands::get_app_config().unwrap_or_default();
        let gemini_key = if ruby_memory::get_secret("GEMINI_API_KEY").is_some() {
            ruby_core::doctor::KeyHealthState::Valid
        } else {
            ruby_core::doctor::KeyHealthState::Missing
        };
        let inputs = ruby_core::doctor::JarvisDoctorInputs {
            microphone_present: true,
            speaker_present: true,
            tts_engine_name: "EdgeTTS / GeminiTTS / WindowsSpeech".into(),
            provider_keys: vec![ruby_core::doctor::ProviderKeyDiagnostic {
                provider_name: "Gemini".into(),
                state: gemini_key,
            }],
            gemini_cli_enabled: cfg.gemini_cli_enabled,
            agy_path: None,
            ffmpeg_found: false,
            disk_free_gb: ruby_platform::os_traits::disk_free_gb("C:\\"),
            scheduler_running: true,
            active_alarms_count: 0,
            gmail_token_state: "check_desktop".into(),
            telegram_connected: ruby_remote::get_telegram_bot_token().is_some(),
        };
        ruby_core::RubyDoctor::run_jarvis_diagnostics(&inputs).to_telegram_summary()
    }));

    {
        let sched_hook = Arc::clone(&alarm_scheduler);
        ruby_actions::register_reminder_scheduler(Arc::new(move |seconds, message| {
            let fire_at = chrono::Utc::now() + chrono::Duration::seconds(seconds as i64);
            let (_rec, msg) =
                sched_hook.schedule_alarm(message, fire_at, ruby_memory::AlarmRepeatRule::Once)?;
            Ok(msg)
        }));
    }

    let briefing_accounts_list = commands::load_briefing_accounts_from_disk();
    let briefing_prefs_val = commands::load_briefing_prefs_from_disk();
    {
        let mut s_cfg = ruby_core::alarms::BriefingScheduleConfig {
            enabled: briefing_prefs_val.enabled,
            weekdays_only: briefing_prefs_val.weekdays_only,
            ..Default::default()
        };
        let parts: Vec<&str> = briefing_prefs_val.schedule_hhmm.split(':').collect();
        if parts.len() == 2 {
            if let (Ok(h), Ok(m)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
                s_cfg.hour = h;
                s_cfg.minute = m;
            }
        }
        alarm_scheduler.set_briefing_schedule(s_cfg);
    }

    let computer_use_kill_switch = Arc::new(ruby_actions::computer_use::KillSwitchToken::new());
    let computer_use_audit = Arc::new(Mutex::new(Vec::new()));
    let computer_use_active_goal = Arc::new(Mutex::new(None));

    let api_skill_executor = Arc::new(
        ruby_core::api_skills::ApiSkillExecutor::new(
            ruby_core::api_skills::ApiSkillRegistry::load_default(),
            Arc::new(ruby_core::api_skills::ReqwestApiTransport),
        )
        .with_home_city_store(ruby_core::api_skills::HomeCityStore::default_store())
        .with_home_country_store(ruby_core::api_skills::HomeCountryStore::default_store()),
    );

    // M5: Voice Live manager wired with real RodioAudioOutput and RealToolDispatcher.
    let voice_live_manager = Arc::new(ruby_core::voice_live::VoiceLiveManager::new(
        Arc::new(ruby_core::voice_live::RodioAudioOutput::new(24_000)),
        Arc::new(ruby_core::voice_live::RealToolDispatcher::new(
            Some(Arc::clone(&tool_manager)),
            Some(Arc::clone(&api_skill_executor)),
        )),
        None, // orb callback wired after app handle available
    ));

    let ruby_paths = ruby_config::RubyPaths::resolve();
    let jobs_db_path = ruby_paths.jobs_db_path.clone();
    let job_store = Arc::new(
        ruby_core::tasks::SqliteJobStore::new(&jobs_db_path)
            .unwrap_or_else(|_| ruby_core::tasks::SqliteJobStore::new_in_memory().unwrap()),
    );
    let tool_backend = Arc::new(ruby_core::tasks::LocalToolBackend::new(
        ruby_paths.workspace_dir.clone(),
        false,
    ));
    let bg_supervisor = Arc::new(ruby_core::tasks::BackgroundTaskSupervisor::new(
        job_store,
        tool_backend,
        300,
    ));
    remote_adapter.set_background_supervisor(Arc::clone(&bg_supervisor));

    let log_dir = ruby_paths
        .workspace_dir
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("logs");
    let logger = Arc::new(ruby_core::RedactedJsonLogger::new(log_dir));
    let metrics = Arc::new(ruby_core::MetricsCollector::new());
    remote_adapter.set_metrics_collector(Arc::clone(&metrics));

    #[cfg(windows)]
    {
        let screen_executor = Arc::new(
            ruby_actions::computer_use::WindowsComputerUseExecutor::new(false),
        );
        let security_inspector =
            Arc::new(ruby_actions::computer_use::WindowsPlatformSecurityInspector);
        let cu_cfg = ruby_config::ComputerUseConfig::load();
        let capturer = Arc::new(ruby_remote::DefaultRemoteScreenCapturer::new(
            screen_executor,
            security_inspector,
            cu_cfg.denylist,
        ));
        remote_adapter.set_screen_capturer(capturer);
    }

    let task_router = Arc::new(ruby_core::TaskRouter::new(Some(Arc::clone(
        &provider_chain,
    ))));

    let watcher_cfg = commands::load_watcher_config_from_disk();
    let watcher_engine = Arc::new(ruby_core::watchers::WatcherEngine::new(
        Arc::new(ruby_platform::os_traits::SystemOsClock),
        watcher_cfg,
    ));
    let awareness_guard = ruby_core::screen_awareness::ScreenAwarenessGuard::new(true);
    let startup_app_cfg = commands::get_app_config().unwrap_or_default();
    let persona_cfg = ruby_core::persona::PersonaConfig {
        mode: if startup_app_cfg.persona_mode == "butler" {
            ruby_core::persona::PersonaMode::Butler
        } else {
            ruby_core::persona::PersonaMode::Neutral
        },
        user_name: startup_app_cfg.persona_user_name.clone(),
        language: match startup_app_cfg.reply_language.as_str() {
            "hinglish" => ruby_core::persona::ReplyLanguage::Hinglish,
            "tamil_english" => ruby_core::persona::ReplyLanguage::TamilEnglish,
            _ => ruby_core::persona::ReplyLanguage::English,
        },
        streaming_tts_enabled: startup_app_cfg.streaming_tts_enabled,
    };

    let builder = tauri::Builder::default().manage(AppState {
        orb_sm: Arc::clone(&orb_sm_ref),
        seq_counter: Arc::clone(&seq_counter_ref),
        click_through: AtomicBool::new(false),
        remote_adapter: Arc::clone(&remote_adapter),
        provider_chain: Arc::clone(&provider_chain),
        chat_client,
        chat_session,
        tts_chain,
        tts_playback,
        tool_manager,
        memory_store,
        sqlite_store: Arc::clone(&sqlite_store),
        alarm_scheduler: Arc::clone(&alarm_scheduler),
        briefing_accounts: Arc::new(Mutex::new(briefing_accounts_list)),
        briefing_prefs: Arc::new(Mutex::new(briefing_prefs_val)),
        last_briefing_report: Arc::new(Mutex::new(None)),
        computer_use_kill_switch: Arc::clone(&computer_use_kill_switch),
        computer_use_audit,
        computer_use_active_goal: Arc::clone(&computer_use_active_goal),
        voice_live_manager: Arc::clone(&voice_live_manager),
        bg_supervisor: Arc::clone(&bg_supervisor),
        logger: Arc::clone(&logger),
        metrics: Arc::clone(&metrics),
        mission_active_summary: Arc::new(Mutex::new(None)),
        mission_kill_switch: Arc::new(AtomicBool::new(false)),
        task_router,
        watcher_engine: Arc::clone(&watcher_engine),
        awareness_guard: awareness_guard.clone(),
        persona_config: Arc::new(Mutex::new(persona_cfg)),
        tts_cancel_token: Arc::new(AtomicBool::new(false)),
        quiet_mode: Arc::new(AtomicBool::new(false)),
        pending_system_confirmations: Arc::new(Mutex::new(std::collections::HashMap::new())),
        private_chat: Arc::new(AtomicBool::new(false)),
        last_memory_id: Arc::new(Mutex::new(None)),
        memory_settings: Arc::new(Mutex::new(commands::load_memory_settings_from_disk())),
        pending_memory_deletes: Arc::new(Mutex::new(std::collections::HashMap::new())),
        api_skill_executor: Arc::clone(&api_skill_executor),
        disabled_api_skills: Arc::new(Mutex::new(std::collections::HashSet::new())),
        last_failed_skill: Arc::new(Mutex::new(None)),
        provider_chat_client,
        read_every_reply_aloud: Arc::new(AtomicBool::new(startup_app_cfg.read_every_reply_aloud)),
        chat_thinking_level: Arc::new(Mutex::new(startup_app_cfg.chat_thinking_level.clone())),
    });

    #[cfg(feature = "test-capture")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        commands::get_orb_state,
        commands::set_orb_state,
        commands::toggle_orb_click_through,
        commands::get_remote_status,
        commands::disconnect_remote,
        commands::send_chat_message,
        commands::cancel_speech,
        commands::save_orb_snapshot,
        commands::execute_tool,
        commands::confirm_tool_execution,
        commands::add_memory,
        commands::search_memories,
        commands::delete_memory,
        commands::wipe_all_memories,
        commands::start_computer_use_task,
        commands::stop_computer_use_task,
        commands::get_computer_use_status,
        commands::start_mission_mode,
        commands::stop_mission_mode,
        commands::get_mission_mode_status,
        commands::start_voice_live,
        commands::stop_voice_live,
        commands::get_voice_live_status,
        commands::get_voice_live_transcript,
        commands::push_voice_live_audio,
        commands::submit_background_job,
        commands::list_background_jobs,
        commands::get_background_job,
        commands::cancel_background_job,
        commands::get_background_job_logs,
        commands::run_doctor,
        commands::get_app_config,
        commands::save_app_config,
        commands::get_secrets_status,
        commands::is_first_run,
        commands::get_recent_logs,
        commands::get_system_metrics,
        commands::delete_recordings,
        commands::get_provider_chain_status,
        commands::update_provider_chain_order,
        commands::set_provider_enabled,
        commands::add_custom_provider,
        commands::remove_custom_provider,
        commands::test_provider,
        commands::set_allow_screenshots,
        commands::set_orb_size,
        commands::move_orb_window,
        commands::finish_orb_drag,
        commands::toggle_console_window,
        commands::force_orb_preview_state,
        commands::test_voice_pipeline,
        commands::list_alarms,
        commands::schedule_alarm_cmd,
        commands::dismiss_alarm_cmd,
        commands::snooze_alarm_cmd,
        commands::cancel_alarm_cmd,
        commands::test_alarm_10s,
        commands::configure_wake_timer_cmd,
        commands::list_todos_cmd,
        commands::add_todo_cmd,
        commands::toggle_todo_cmd,
        commands::delete_todo_cmd,
        commands::list_briefing_accounts,
        commands::connect_google_account,
        commands::add_imap_account,
        commands::disconnect_briefing_account,
        commands::get_briefing_preferences,
        commands::save_briefing_preferences,
        commands::list_briefing_rules,
        commands::add_briefing_rule_cmd,
        commands::delete_briefing_rule_cmd,
        commands::run_morning_briefing_now,
        commands::test_briefing_notification,
        commands::get_watcher_config,
        commands::save_watcher_config,
        commands::list_routines,
        commands::parse_routine_preview,
        commands::save_routine,
        commands::delete_routine,
        commands::run_routine_cmd,
        commands::get_awareness_state,
        commands::toggle_blind_mode_cmd,
        commands::capture_selected_text_cmd,
        commands::run_selected_text_action_cmd,
        commands::replace_selected_text_cmd,
        commands::execute_system_control_cmd,
        commands::get_persona_config,
        commands::save_persona_config,
        commands::set_windows_startup_cmd,
        commands::get_windows_startup_cmd,
        commands::export_settings_json,
        commands::preview_settings_import,
        commands::apply_settings_import,
        commands::prepare_whisper_download_cmd,
        commands::run_jarvis_doctor_cmd,
        commands::list_memories_cmd,
        commands::search_memories_meaning_cmd,
        commands::add_memory_full_cmd,
        commands::update_memory_cmd,
        commands::pin_memory_cmd,
        commands::get_memory_history_cmd,
        commands::bulk_delete_memories_cmd,
        commands::list_proposals_cmd,
        commands::accept_proposal_cmd,
        commands::reject_proposal_cmd,
        commands::suppress_proposal_cmd,
        commands::get_memory_stats_cmd,
        commands::export_memories_json_cmd,
        commands::preview_memories_import_cmd,
        commands::apply_memories_import_cmd,
        commands::toggle_private_chat_cmd,
        commands::get_private_chat_cmd,
        commands::get_memory_settings_cmd,
        commands::save_memory_settings_cmd,
        commands::get_memory_db_info_cmd,
        commands::open_memory_folder_cmd,
        commands::summarize_session_now_cmd,
        commands::list_api_skills_cmd,
        commands::toggle_api_skill_cmd,
        commands::test_api_skill_cmd,
        commands::set_api_skill_key_cmd,
        commands::set_home_city_cmd,
        commands::set_home_country_cmd,
        commands::benchmark_speech_engines_cmd
    ]);

    #[cfg(not(feature = "test-capture"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        commands::get_orb_state,
        commands::set_orb_state,
        commands::toggle_orb_click_through,
        commands::get_remote_status,
        commands::disconnect_remote,
        commands::send_chat_message,
        commands::cancel_speech,
        commands::execute_tool,
        commands::confirm_tool_execution,
        commands::add_memory,
        commands::search_memories,
        commands::delete_memory,
        commands::wipe_all_memories,
        commands::start_computer_use_task,
        commands::stop_computer_use_task,
        commands::get_computer_use_status,
        commands::start_mission_mode,
        commands::stop_mission_mode,
        commands::get_mission_mode_status,
        commands::start_voice_live,
        commands::stop_voice_live,
        commands::get_voice_live_status,
        commands::get_voice_live_transcript,
        commands::push_voice_live_audio,
        commands::submit_background_job,
        commands::list_background_jobs,
        commands::get_background_job,
        commands::cancel_background_job,
        commands::get_background_job_logs,
        commands::run_doctor,
        commands::get_app_config,
        commands::save_app_config,
        commands::get_secrets_status,
        commands::is_first_run,
        commands::get_recent_logs,
        commands::get_system_metrics,
        commands::delete_recordings,
        commands::get_provider_chain_status,
        commands::update_provider_chain_order,
        commands::set_provider_enabled,
        commands::add_custom_provider,
        commands::remove_custom_provider,
        commands::test_provider,
        commands::set_allow_screenshots,
        commands::set_orb_size,
        commands::move_orb_window,
        commands::finish_orb_drag,
        commands::toggle_console_window,
        commands::force_orb_preview_state,
        commands::test_voice_pipeline,
        commands::list_alarms,
        commands::schedule_alarm_cmd,
        commands::dismiss_alarm_cmd,
        commands::snooze_alarm_cmd,
        commands::cancel_alarm_cmd,
        commands::test_alarm_10s,
        commands::configure_wake_timer_cmd,
        commands::list_todos_cmd,
        commands::add_todo_cmd,
        commands::toggle_todo_cmd,
        commands::delete_todo_cmd,
        commands::list_briefing_accounts,
        commands::connect_google_account,
        commands::add_imap_account,
        commands::disconnect_briefing_account,
        commands::get_briefing_preferences,
        commands::save_briefing_preferences,
        commands::list_briefing_rules,
        commands::add_briefing_rule_cmd,
        commands::delete_briefing_rule_cmd,
        commands::run_morning_briefing_now,
        commands::test_briefing_notification,
        commands::get_watcher_config,
        commands::save_watcher_config,
        commands::list_routines,
        commands::parse_routine_preview,
        commands::save_routine,
        commands::delete_routine,
        commands::run_routine_cmd,
        commands::get_awareness_state,
        commands::toggle_blind_mode_cmd,
        commands::capture_selected_text_cmd,
        commands::run_selected_text_action_cmd,
        commands::replace_selected_text_cmd,
        commands::execute_system_control_cmd,
        commands::get_persona_config,
        commands::save_persona_config,
        commands::set_windows_startup_cmd,
        commands::get_windows_startup_cmd,
        commands::export_settings_json,
        commands::preview_settings_import,
        commands::apply_settings_import,
        commands::prepare_whisper_download_cmd,
        commands::run_jarvis_doctor_cmd,
        commands::list_memories_cmd,
        commands::search_memories_meaning_cmd,
        commands::add_memory_full_cmd,
        commands::update_memory_cmd,
        commands::pin_memory_cmd,
        commands::get_memory_history_cmd,
        commands::bulk_delete_memories_cmd,
        commands::list_proposals_cmd,
        commands::accept_proposal_cmd,
        commands::reject_proposal_cmd,
        commands::suppress_proposal_cmd,
        commands::get_memory_stats_cmd,
        commands::export_memories_json_cmd,
        commands::preview_memories_import_cmd,
        commands::apply_memories_import_cmd,
        commands::toggle_private_chat_cmd,
        commands::get_private_chat_cmd,
        commands::get_memory_settings_cmd,
        commands::save_memory_settings_cmd,
        commands::get_memory_db_info_cmd,
        commands::open_memory_folder_cmd,
        commands::summarize_session_now_cmd,
        commands::list_api_skills_cmd,
        commands::toggle_api_skill_cmd,
        commands::test_api_skill_cmd,
        commands::set_api_skill_key_cmd,
        commands::set_home_city_cmd,
        commands::set_home_country_cmd,
        commands::benchmark_speech_engines_cmd
    ]);

    let remote_adapter_bg = Arc::clone(&remote_adapter);
    let remote_cfg = ruby_remote::load_remote_config();
    if remote_cfg.enabled && ruby_remote::get_telegram_bot_token().is_some() {
        std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(_) => return,
            };
            rt.block_on(async {
                let remote_cfg = ruby_remote::key_storage::load_remote_config();
                let policy = Arc::new(ruby_policy::DefaultSecurityPolicy::new(
                    remote_cfg.allowed_roots,
                ));
                let executor = Arc::new(ruby_actions::AllowlistedActionExecutor);
                let confirmation_mgr = remote_adapter_bg.confirmation_manager();
                let task_mgr = Arc::new(remote_adapter_bg.task_manager());
                let handler = Arc::new(ruby_remote::PolicyGatedCommandHandler::with_task_manager(
                    policy,
                    executor,
                    confirmation_mgr,
                    task_mgr,
                ));
                let _ = remote_adapter_bg.start_polling(handler).await;
            });
        });
    }

    let cu_kill_switch_setup = Arc::clone(&computer_use_kill_switch);
    let cu_active_goal_setup = Arc::clone(&computer_use_active_goal);
    let vl_manager_setup = Arc::clone(&voice_live_manager);
    let bg_supervisor_setup = Arc::clone(&bg_supervisor);
    let seq_counter_setup = Arc::clone(&seq_counter_ref);
    let orb_sm_setup = Arc::clone(&orb_sm_ref);
    let provider_chain_setup = Arc::clone(&provider_chain);
    let alarm_sched_setup = Arc::clone(&alarm_scheduler);

    builder
        .setup(move |app| {
            let app_cfg = commands::get_app_config().unwrap_or_default();
            if let Some(orb_win) = app.get_webview_window("orb") {
                // Set WebView2 DefaultBackgroundColor to fully transparent (A=0)
                let bg_res = orb_win.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                tracing::info!(webview_bg_transparent = bg_res.is_ok(), "orb_webview_bg_configured");

                configure_orb_window_win32(&orb_win.as_ref().window());

                // Apply saved orb_size (A3: S=56, M=72, L=104)
                let size_px = match app_cfg.orb_size.as_str() {
                    "Small" => 56,
                    "Large" => 104,
                    _ => 72,
                };
                let _ = orb_win.set_size(tauri::Size::Logical(tauri::LogicalSize {
                    width: size_px as f64,
                    height: size_px as f64,
                }));

                // Restore saved corner & monitor, or re-snap if monitor layout changed (A4)
                let scale = orb_win.scale_factor().unwrap_or(1.0);
                let phys_sz = (size_px as f64 * scale).round() as i32;
                let margin_phys = (16.0 * scale).round() as i32;
                let monitors = orb_win.available_monitors().unwrap_or_default();
                let target_mon = app_cfg
                    .orb_monitor
                    .as_ref()
                    .and_then(|saved| {
                        monitors
                            .iter()
                            .find(|m| m.name().map(|n| n == saved).unwrap_or(false))
                    })
                    .or_else(|| orb_win.primary_monitor().ok().flatten().as_ref().and_then(|pm| {
                        monitors.iter().find(|m| m.position() == pm.position())
                    }))
                    .or_else(|| monitors.first());
                if let Some(mon) = target_mon {
                    let wa = mon.work_area();
                    let work = WorkArea {
                        left: wa.position.x,
                        top: wa.position.y,
                        right: wa.position.x + wa.size.width as i32,
                        bottom: wa.position.y + wa.size.height as i32,
                    };
                    let corner = app_cfg.orb_corner.unwrap_or(SnapCorner::BottomRight);
                    let (sx, sy) = match corner {
                        SnapCorner::TopLeft => (work.left + margin_phys, work.top + margin_phys),
                        SnapCorner::TopRight => (work.right - phys_sz - margin_phys, work.top + margin_phys),
                        SnapCorner::BottomLeft => (work.left + margin_phys, work.bottom - phys_sz - margin_phys),
                        SnapCorner::BottomRight => (work.right - phys_sz - margin_phys, work.bottom - phys_sz - margin_phys),
                    };
                    let _ = orb_win.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
                        x: sx,
                        y: sy,
                    }));
                    tracing::info!(
                        orb_size = size_px,
                        orb_corner = ?corner,
                        orb_monitor = ?mon.name(),
                        allow_screenshots = app_cfg.allow_screenshots,
                        "orb_startup_effective_config"
                    );
                }

                if app_cfg.allow_screenshots {
                    set_window_display_affinity_live(&orb_win.as_ref().window(), true);
                }

                tracing::info!(
                    startup_to_orb_ms = startup_t0.elapsed().as_millis() as u64,
                    "orb_window_first_shown"
                );
            }

            let console_hwnd_val = Arc::new(std::sync::atomic::AtomicIsize::new(0));
            if let Some(console_win) = app.get_webview_window("console").or_else(|| app.get_webview_window("main")) {
                if let Ok(hwnd_val) = console_win.as_ref().window().hwnd() {
                    console_hwnd_val.store(hwnd_val.0 as isize, Ordering::SeqCst);
                    let hwnd = HWND(hwnd_val.0 as *mut _);
                    unsafe {
                        let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(0x00000011));
                    }
                }
            }

            let app_handle = app.handle().clone();
            let cu_kill_switch = Arc::clone(&cu_kill_switch_setup);
            let cu_active_goal = Arc::clone(&cu_active_goal_setup);
            let vl_manager = Arc::clone(&vl_manager_setup);
            let bg_supervisor_thread = Arc::clone(&bg_supervisor_setup);

            let handle_for_bg = app_handle.clone();
            bg_supervisor_setup.set_event_callback(Arc::new(move |id, status, output| {
                let _ = handle_for_bg.emit(
                    "background_task_event",
                    serde_json::json!({
                        "id": id.to_string(),
                        "status": format!("{:?}", status),
                        "output": output,
                    }),
                );
            }));

            // Shared Backend Scheduler (Alarms/Reminders + Morning Briefing)
            let sched_loop = Arc::clone(&alarm_sched_setup);
            let sched_app = app_handle.clone();
            let sched_orb = Arc::clone(&orb_sm_setup);
            let sched_seq = Arc::clone(&seq_counter_setup);
            let sched_watcher = Arc::clone(&watcher_engine);
            let sched_remote = Arc::clone(&remote_adapter);
            tauri::async_runtime::spawn(async move {
                // 1. Report any alarms missed while Ruby was closed
                if let Ok(missed) = sched_loop.check_missed_alarms_on_startup() {
                    if !missed.is_empty() {
                        let summary = missed.join("; ");
                        let _ = sched_app.emit("console_notice", &summary);
                        let _ = sched_app.emit("missed_alarms", &missed);
                        commands::show_windows_toast("Ruby Missed Alarm", &summary);
                    }
                }

                // 2. 1-second tick loop (runs even when console window is closed)
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    // Global OrbStateMachine tick (4s Error auto-clear & 30s state watchdog)
                    {
                        let tick_ev = {
                            let mut sm = sched_orb.lock().unwrap();
                            let now_ms = sm.monotonic_ms();
                            sm.tick(now_ms)
                        };
                        if let Some(next) = tick_ev {
                            emit_orb_state(&sched_app, &sched_seq, next);
                        }
                    }
                    if let Ok(fired) = sched_loop.tick_due_alarms() {
                        for ev in fired {
                            // Set Orb to attention state via OrbStateMachine (no blinking/pulsing)
                            {
                                let next = sched_orb.lock().unwrap().set_acting();
                                emit_orb_state(&sched_app, &sched_seq, next);
                            }
                            let _ = sched_app.emit("alarm_fired", &ev);
                            commands::show_windows_toast(
                                "Ruby Alarm",
                                &format!("{} ({})", ev.alarm.label, ev.formatted_time),
                            );

                            // Play bundled WAV ringtone via rodio (independent of TTS)
                            let audio_ctrl = sched_loop.audio().clone();
                            tokio::task::spawn_blocking(move || {
                                if let Err(e) = audio_ctrl.start_ringing_blocking() {
                                    tracing::warn!(error = %e, "alarm_rodio_playback_failed");
                                }
                            });

                            // Speak label if TTS works
                            let app_tts = sched_app.clone();
                            let speak_label = ev.alarm.label.clone();
                            tokio::spawn(async move {
                                let state = app_tts.state::<AppState>();
                                let cancel = state.tts_playback.cancel_token();
                                if let Ok((bytes, _)) = state
                                    .tts_chain
                                    .synthesize(&format!("Alarm: {speak_label}"), None, &cancel)
                                    .await
                                {
                                    state.tts_playback.play(&bytes, || {}, || {}).await;
                                }
                            });
                        }
                    }

                    // 3. Morning Briefing scheduled / missed-start check
                    if sched_loop.check_morning_briefing_due() {
                        let app_b = sched_app.clone();
                        tokio::spawn(async move {
                            let state = app_b.state::<AppState>();
                            if let Ok(report) = commands::execute_morning_briefing_internal(&state, false).await {
                                let _ = app_b.emit("morning_briefing_ready", &report);
                                commands::show_windows_toast("Ruby Morning Briefing", "Your morning report is ready");
                                let next = state.orb_sm.lock().unwrap().set_acting();
                                emit_orb_state(&app_b, &state.seq_counter, next);
                            }
                        });
                    }

                    // 3. Proactive Watchers ("heartbeat") on the shared scheduler
                    let st = sched_app.state::<AppState>();
                    if !st.quiet_mode.load(Ordering::SeqCst) {
                        let w_cfg = sched_watcher.config();
                        let os = ruby_platform::os_traits::windows_native::WindowsOsController;
                        let net = ruby_core::watchers::SystemNetworkProbe;
                        let disk = ruby_core::watchers::SystemDiskProbe;
                        let inputs = ruby_core::watchers::collect_system_watcher_inputs(
                            &os,
                            &net,
                            &disk,
                            &w_cfg,
                            "C:\\",
                        );
                        let alerts = sched_watcher.evaluate(inputs, false);
                        for alert in alerts {
                            let _ = sched_app.emit("watcher_alert", &alert);
                            let _ = sched_app.emit(
                                "console_notice",
                                format!("[Watcher] {}: {}", alert.title, alert.message),
                            );
                            commands::show_windows_toast(&alert.title, &alert.message);
                            if alert.send_telegram {
                                let _ = sched_remote
                                    .broadcast_notification(&format!(
                                        "🔔 {}: {}",
                                        alert.title, alert.message
                                    ))
                                    .await;
                            }
                        }
                    }
                }
            });
            let seq_counter_cb = Arc::clone(&seq_counter_setup);
            let orb_sm_cb = Arc::clone(&orb_sm_setup);
            let seq_counter_thread = Arc::clone(&seq_counter_setup);
            let orb_sm_thread = Arc::clone(&orb_sm_setup);
            let provider_chain_thread = Arc::clone(&provider_chain_setup);
            let console_hwnd_thread = Arc::clone(&console_hwnd_val);

            std::thread::spawn(move || {
                let kill_switch = Arc::new(AtomicBool::new(false));
                let desktop_controller = Box::new(WindowsDesktopController::new(Arc::clone(&kill_switch)));
                let audio_source = Box::new(CpalAudioCapture::new());
                let dictation_client = Box::new(ruby_core::provider_chain::ProviderChainDictationClient::new(provider_chain_thread));

                let app_handle_cb = app_handle.clone();
                let dictation_engine = Arc::new(SystemDictationEngine::new(
                    audio_source,
                    dictation_client,
                    desktop_controller,
                    Some(Arc::new(move |dict_state| {
                        let op_str = dict_state.to_orb_operational_label();
                        let next = {
                            let mut sm = orb_sm_cb.lock().unwrap();
                            match op_str {
                                "Listening" => sm.set_listening(),
                                "Transcribing" => sm.set_transcribing(),
                                "Thinking" => {
                                    let _ = sm.begin_request();
                                    sm.current()
                                }
                                "Speaking" => {
                                    let req = sm.begin_request();
                                    let now_ms = sm.monotonic_ms();
                                    sm.complete_request_at(req, ruby_core::Emotion::Neutral, 16, false, now_ms)
                                        .unwrap_or_else(|| sm.current())
                                }
                                "Error" => sm.set_error(),
                                _ => sm.set_idle(),
                            }
                        };
                        emit_orb_state(&app_handle_cb, &seq_counter_cb, next);
                    })),
                ));

                if let Ok(hook_handle) = KeyboardHookHandle::start() {
                    let rt = match tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    {
                        Ok(r) => r,
                        Err(_) => return,
                    };

                    rt.block_on(async {
                        while let Ok(action) = hook_handle.receiver().recv() {
                            match action {
                                HotKeyAction::PreRollStarted => {
                                    let _ = app_handle.emit("orb_notice", "Dictating");
                                    let _ = dictation_engine.start_pre_roll().await;
                                }
                                HotKeyAction::PreRollDiscarded => {
                                    let _ = dictation_engine.discard_pre_roll().await;
                                }
                                HotKeyAction::HoldStarted => {
                                    let _ = app_handle.emit("orb_notice", "Dictating");
                                    let _ = dictation_engine.commit_pre_roll().await;
                                }
                                HotKeyAction::AskRubyHoldStart => {
                                    let _ = app_handle.emit("orb_notice", "Asking Ruby");
                                    let _ = app_handle.emit("console_notice", "Asking Ruby...");
                                    let _ = dictation_engine.start_recording().await;
                                }
                                HotKeyAction::AskRubyHoldCommit => {
                                    let _ = app_handle.emit("orb_notice", "Asking Ruby");
                                    match dictation_engine.finish_and_route(None, false).await {
                                        Ok((_budget, transcript)) => {
                                            if !transcript.trim().is_empty() {
                                                let _ = app_handle.emit(
                                                    "dictation_chat_message",
                                                    serde_json::json!({
                                                        "text": transcript,
                                                        "mode": "ask_ruby"
                                                    }),
                                                );
                                                let _ = app_handle.emit(
                                                    "console_notice",
                                                    "Asking Ruby: Dictation -> sent to Ruby chat",
                                                );
                                            }
                                        }
                                        Err(e) => {
                                            let msg = format!("Ask Ruby error: {e}");
                                            let _ = app_handle.emit(
                                                "dictation_error",
                                                serde_json::json!({ "message": msg }),
                                            );
                                        }
                                    }
                                }
                                HotKeyAction::AskRubyHoldCancel => {
                                    dictation_engine.cancel().await;
                                }
                                HotKeyAction::HoldReleased { .. } => {
                                    handle_dictation_finish(
                                        &dictation_engine,
                                        &app_handle,
                                        &console_hwnd_thread,
                                    )
                                    .await;
                                }
                                HotKeyAction::DoubleTapToggled { active } => {
                                    if active {
                                        let _ = dictation_engine.start_recording().await;
                                    } else {
                                        handle_dictation_finish(
                                            &dictation_engine,
                                            &app_handle,
                                            &console_hwnd_thread,
                                        )
                                        .await;
                                    }
                                }
                                HotKeyAction::Cancelled => {
                                    let cu_active = cu_active_goal.lock().unwrap().is_some();
                                    let action = commands::dispatch_esc_hierarchy(
                                        cu_active,
                                        &cu_kill_switch,
                                        &vl_manager,
                                        dictation_engine.cancel(),
                                    )
                                    .await;
                                    if action == commands::EscHierarchyAction::ModeAKillSwitch {
                                        *cu_active_goal.lock().unwrap() = None;
                                        let _ = app_handle.emit(
                                            "computer_use_stopped",
                                            serde_json::json!({ "reason": "esc_kill_switch" }),
                                        );
                                    }
                                }
                                HotKeyAction::AbortedThirdKey { .. } => {
                                    dictation_engine.cancel().await;
                                }
                                HotKeyAction::KillSwitchTriggered => {
                                    kill_switch.store(true, Ordering::SeqCst);
                                    cu_kill_switch.cancel();
                                    *cu_active_goal.lock().unwrap() = None;
                                    let _ = vl_manager.stop().await;
                                    dictation_engine.cancel().await;
                                    let _ = bg_supervisor_thread.cancel_all_active();
                                    #[cfg(windows)]
                                    {
                                        use ruby_actions::computer_use::ComputerUseExecutor;
                                        let exec = ruby_actions::computer_use::WindowsComputerUseExecutor::new(false);
                                        let _ = exec.release_all_held_inputs().await;
                                    }
                                    let _ = app_handle.emit(
                                        "kill_switch_triggered",
                                        serde_json::json!({
                                            "status": "engaged",
                                            "notice": "KILL SWITCH ENGAGED (1200ms Esc-hold): All active operations aborted. Synthetic inputs released. Ruby remains running.",
                                        }),
                                    );
                                    // Notice to console UI and orb: stays RUNNING per Z1!
                                    {
                                        let next = orb_sm_thread.lock().unwrap().set_idle();
                                        emit_orb_state(&app_handle, &seq_counter_thread, next);
                                    }
                                }
                            }
                        }
                    });
                }
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running ruby application");
}

#[cfg(test)]
mod snap_tests {
    use super::*;

    fn wa(left: i32, top: i32, right: i32, bottom: i32) -> WorkArea {
        WorkArea {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn test_snap_top_left() {
        let (corner, x, y) = snap_corner_position(10, 10, 72, 72, wa(0, 0, 1920, 1040), 16);
        assert_eq!(corner, SnapCorner::TopLeft);
        assert_eq!(x, 16);
        assert_eq!(y, 16);
    }

    #[test]
    fn test_snap_top_right() {
        let (corner, x, y) = snap_corner_position(1800, 10, 72, 72, wa(0, 0, 1920, 1040), 16);
        assert_eq!(corner, SnapCorner::TopRight);
        assert_eq!(x, 1920 - 72 - 16);
        assert_eq!(y, 16);
    }

    #[test]
    fn test_snap_bottom_left() {
        let (corner, x, y) = snap_corner_position(10, 1000, 72, 72, wa(0, 0, 1920, 1040), 16);
        assert_eq!(corner, SnapCorner::BottomLeft);
        assert_eq!(x, 16);
        assert_eq!(y, 1040 - 72 - 16);
    }

    #[test]
    fn test_snap_bottom_right() {
        let (corner, x, y) = snap_corner_position(1800, 1000, 72, 72, wa(0, 0, 1920, 1040), 16);
        assert_eq!(corner, SnapCorner::BottomRight);
        assert_eq!(x, 1920 - 72 - 16);
        assert_eq!(y, 1040 - 72 - 16);
    }

    #[test]
    fn test_snap_negative_coordinates() {
        let (corner, x, y) = snap_corner_position(-1850, 20, 72, 72, wa(-1920, 0, 0, 1080), 16);
        assert_eq!(corner, SnapCorner::TopLeft);
        assert_eq!(x, -1920 + 16);
        assert_eq!(y, 16);
    }

    #[test]
    fn test_snap_taskbar_on_right() {
        let (corner, x, y) = snap_corner_position(1800, 20, 72, 72, wa(0, 0, 1840, 1080), 16);
        assert_eq!(corner, SnapCorner::TopRight);
        assert_eq!(x, 1840 - 72 - 16);
        assert_eq!(y, 16);
    }

    #[test]
    fn test_snap_taskbar_on_top() {
        let (corner, x, y) = snap_corner_position(100, 50, 72, 72, wa(0, 40, 1920, 1080), 16);
        assert_eq!(corner, SnapCorner::TopLeft);
        assert_eq!(x, 16);
        assert_eq!(y, 40 + 16);
    }

    #[test]
    fn test_snap_taskbar_on_left() {
        let (corner, x, y) = snap_corner_position(100, 900, 72, 72, wa(80, 0, 1920, 1080), 16);
        assert_eq!(corner, SnapCorner::BottomLeft);
        assert_eq!(x, 80 + 16);
        assert_eq!(y, 1080 - 72 - 16);
    }

    #[test]
    fn test_snap_taskbar_on_bottom() {
        let (corner, x, y) = snap_corner_position(1750, 950, 72, 72, wa(0, 0, 1920, 1032), 16);
        assert_eq!(corner, SnapCorner::BottomRight);
        assert_eq!(x, 1920 - 72 - 16);
        assert_eq!(y, 1032 - 72 - 16);
    }

    #[test]
    fn test_snap_secondary_monitor_right_high_dpi() {
        let (corner, x, y) = snap_corner_position(4200, 1300, 90, 90, wa(1920, 0, 4480, 1390), 20);
        assert_eq!(corner, SnapCorner::BottomRight);
        assert_eq!(x, 4480 - 90 - 20);
        assert_eq!(y, 1390 - 90 - 20);
    }

    #[test]
    fn test_tauri_conf_orb_flags() {
        let conf_str = include_str!("../tauri.conf.json");
        let val: serde_json::Value = serde_json::from_str(conf_str).expect("valid tauri.conf.json");
        let windows = val["app"]["windows"].as_array().expect("windows array");
        let orb = windows
            .iter()
            .find(|w| w["label"] == "orb")
            .expect("orb window config");
        assert_eq!(orb["transparent"], true);
        assert_eq!(orb["decorations"], false);
        assert_eq!(orb["shadow"], false);
        assert_eq!(orb["skipTaskbar"], true);
        assert_eq!(orb["width"], 72);
        assert_eq!(orb["height"], 72);
        let csp = val["app"]["security"]["csp"].as_str().unwrap_or("");
        assert!(!csp.contains("fonts.googleapis.com"));
        assert!(!csp.contains("fonts.gstatic.com"));
    }
}
