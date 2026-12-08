//! Telegram channel adapter implementation.

pub mod client;
pub mod pairing;
pub mod rate_limiter;
pub mod screen;

use async_trait::async_trait;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::{debug, error, info, warn};

use ruby_gemini::dictation_client::redact_sensitive_content;

use crate::audit::AuditLogger;
use crate::confirmation::ConfirmationManager;
use crate::key_storage::{
    load_persisted_offset, load_remote_config, save_persisted_offset, save_remote_config,
    RemoteConfig,
};
use crate::power::get_system_power_status;
use crate::state_machine::TaskManager;
use crate::traits::{ChannelAdapter, CommandOutput, RemoteCommandHandler};
use crate::types::{RemoteError, RemoteStatus, TaskState};

use self::client::TelegramClient;
use self::pairing::{PairingManager, PairingResult};
use self::rate_limiter::{SenderRateLimiter, StepRateLimiter};
pub use self::screen::{
    CapturedScreen, DefaultRemoteScreenCapturer, MockRemoteScreenCapturer, RemoteScreenCapturer,
};

pub const TELEGRAM_MAX_MESSAGE_CHARS: usize = 4000;
pub const STALENESS_THRESHOLD_SECS: u64 = 120;

/// Intent matcher for plain-text status queries (D3).
/// Matches where/till where/how far/progress/status/update/kya hua
/// case- and punctuation-insensitively, so they return the tracker view
/// and NEVER create a task.
pub fn is_plain_text_status_query(text: &str) -> bool {
    let normalized: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_punctuation() {
                ' '
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    if normalized.is_empty() {
        return false;
    }

    let exact_phrases = [
        "where",
        "where are we",
        "till where",
        "how far",
        "progress",
        "status",
        "update",
        "kya hua",
    ];
    if exact_phrases.contains(&normalized.as_str()) {
        return true;
    }

    let subphrases = [
        "where are we",
        "till where",
        "how far",
        "kya hua",
        "what s the status",
        "whats the status",
        "any update",
        "task progress",
    ];
    subphrases.iter().any(|p| normalized.contains(p))
}

pub type DoctorProviderFn = Arc<dyn Fn() -> String + Send + Sync>;

pub type RemoteDoRunnerFn = Arc<
    dyn Fn(
            String,
            ruby_core::progress::ProgressUpdater,
            Arc<AtomicBool>,
        )
            -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, String>> + Send>>
        + Send
        + Sync,
>;

pub struct TelegramAdapter {
    client: Arc<TelegramClient>,
    config: Arc<Mutex<RemoteConfig>>,
    pairing_mgr: PairingManager,
    task_mgr: TaskManager,
    confirmation_mgr: ConfirmationManager,
    audit_logger: AuditLogger,
    rate_limiter: SenderRateLimiter,
    running: Arc<AtomicBool>,
    last_command_time: Arc<Mutex<Option<u64>>>,
    handler: Arc<Mutex<Option<Arc<dyn RemoteCommandHandler>>>>,
    computer_use_enabled: Arc<AtomicBool>,
    bg_supervisor: Arc<Mutex<Option<Arc<ruby_core::tasks::BackgroundTaskSupervisor>>>>,
    voice_live_mgr: Arc<Mutex<Option<Arc<ruby_core::voice_live::VoiceLiveManager>>>>,
    tool_mgr: Arc<Mutex<Option<Arc<ruby_mcp::PolicyGatedToolManager>>>>,
    screen_capturer: Arc<Mutex<Option<Arc<dyn RemoteScreenCapturer>>>>,
    metrics: Arc<Mutex<Option<Arc<ruby_core::MetricsCollector>>>>,
    progress_reader: Arc<Mutex<Option<ruby_core::progress::ProgressReader>>>,
    step_rate_limiter: StepRateLimiter,
    mission_client_override: Arc<Mutex<Option<Arc<dyn ruby_core::AgyClient>>>>,
    alarm_scheduler: Arc<Mutex<Option<Arc<ruby_core::alarms::SharedScheduler>>>>,
    remote_task_active: Arc<AtomicBool>,
    remote_kill_switch: Arc<AtomicBool>,
    pending_mission_plans: Arc<Mutex<std::collections::HashMap<String, Vec<String>>>>,
    doctor_provider: Arc<Mutex<Option<DoctorProviderFn>>>,
    do_runner: Arc<Mutex<Option<RemoteDoRunnerFn>>>,
}

impl TelegramAdapter {
    pub fn new(bot_token: String) -> Self {
        Self::with_base_url(bot_token, None)
    }

    pub fn with_base_url(bot_token: String, base_url: Option<String>) -> Self {
        let client = match base_url {
            Some(url) => Arc::new(TelegramClient::with_base_url(bot_token, url)),
            None => Arc::new(TelegramClient::new(bot_token)),
        };

        let config = Arc::new(Mutex::new(load_remote_config()));
        let pairing_mgr = PairingManager::new();
        let task_mgr = TaskManager::new();
        let confirmation_mgr = ConfirmationManager::new();
        let audit_logger = AuditLogger::new(AuditLogger::default_path());
        let rate_limiter = SenderRateLimiter::default();
        let running = Arc::new(AtomicBool::new(false));
        let last_command_time = Arc::new(Mutex::new(None));

        Self {
            client,
            config,
            pairing_mgr,
            task_mgr,
            confirmation_mgr,
            audit_logger,
            rate_limiter,
            running,
            last_command_time,
            handler: Arc::new(Mutex::new(None)),
            computer_use_enabled: Arc::new(AtomicBool::new(
                ruby_config::ComputerUseConfig::load().enabled,
            )),
            bg_supervisor: Arc::new(Mutex::new(None)),
            voice_live_mgr: Arc::new(Mutex::new(None)),
            tool_mgr: Arc::new(Mutex::new(None)),
            screen_capturer: Arc::new(Mutex::new(None)),
            metrics: Arc::new(Mutex::new(None)),
            progress_reader: Arc::new(Mutex::new(None)),
            step_rate_limiter: StepRateLimiter::default(),
            mission_client_override: Arc::new(Mutex::new(None)),
            alarm_scheduler: Arc::new(Mutex::new(None)),
            remote_task_active: Arc::new(AtomicBool::new(false)),
            remote_kill_switch: Arc::new(AtomicBool::new(false)),
            pending_mission_plans: Arc::new(Mutex::new(std::collections::HashMap::new())),
            doctor_provider: Arc::new(Mutex::new(None)),
            do_runner: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_doctor_provider(&self, f: DoctorProviderFn) {
        *self.doctor_provider.lock().unwrap() = Some(f);
    }

    pub fn set_do_runner(&self, runner: RemoteDoRunnerFn) {
        *self.do_runner.lock().unwrap() = Some(runner);
    }

    pub fn set_metrics_collector(&self, collector: Arc<ruby_core::MetricsCollector>) {
        *self.metrics.lock().unwrap() = Some(collector);
    }

    pub fn set_alarm_scheduler(&self, sched: Arc<ruby_core::alarms::SharedScheduler>) {
        *self.alarm_scheduler.lock().unwrap() = Some(sched);
    }

    pub fn set_screen_capturer(&self, capturer: Arc<dyn RemoteScreenCapturer>) {
        *self.screen_capturer.lock().unwrap() = Some(capturer);
    }

    pub fn screen_capturer(&self) -> Option<Arc<dyn RemoteScreenCapturer>> {
        self.screen_capturer.lock().unwrap().clone()
    }

    pub fn set_voice_live_manager(&self, voice_live: Arc<ruby_core::voice_live::VoiceLiveManager>) {
        *self.voice_live_mgr.lock().unwrap() = Some(voice_live);
    }

    pub fn set_tool_manager(&self, tool_mgr: Arc<ruby_mcp::PolicyGatedToolManager>) {
        *self.tool_mgr.lock().unwrap() = Some(tool_mgr);
    }

    pub fn set_background_supervisor(
        &self,
        supervisor: Arc<ruby_core::tasks::BackgroundTaskSupervisor>,
    ) {
        *self.bg_supervisor.lock().unwrap() = Some(supervisor);
    }

    pub fn set_progress_reader(&self, reader: ruby_core::progress::ProgressReader) {
        *self.progress_reader.lock().unwrap() = Some(reader);
    }

    pub fn get_progress_reader(&self) -> Option<ruby_core::progress::ProgressReader> {
        if let Some(ref r) = *self.progress_reader.lock().unwrap() {
            return Some(r.clone());
        }
        if let Some(ref sup) = *self.bg_supervisor.lock().unwrap() {
            return sup.active_progress_reader();
        }
        None
    }

    pub fn set_mission_client(&self, client: Arc<dyn ruby_core::AgyClient>) {
        *self.mission_client_override.lock().unwrap() = Some(client);
    }

    pub fn step_rate_limiter(&self) -> &StepRateLimiter {
        &self.step_rate_limiter
    }

    pub fn with_confirmation_manager(
        bot_token: String,
        confirmation_mgr: ConfirmationManager,
    ) -> Self {
        let client = if bot_token.is_empty() {
            Arc::new(TelegramClient::new("UNCONFIGURED".to_string()))
        } else {
            Arc::new(TelegramClient::new(bot_token))
        };

        let config = Arc::new(Mutex::new(load_remote_config()));
        let pairing_mgr = PairingManager::new();
        let task_mgr = TaskManager::new();
        let audit_logger = AuditLogger::new(AuditLogger::default_path());
        let rate_limiter = SenderRateLimiter::default();
        let running = Arc::new(AtomicBool::new(false));
        let last_command_time = Arc::new(Mutex::new(None));

        Self {
            client,
            config,
            pairing_mgr,
            task_mgr,
            confirmation_mgr,
            audit_logger,
            rate_limiter,
            running,
            last_command_time,
            handler: Arc::new(Mutex::new(None)),
            computer_use_enabled: Arc::new(AtomicBool::new(
                ruby_config::ComputerUseConfig::load().enabled,
            )),
            bg_supervisor: Arc::new(Mutex::new(None)),
            voice_live_mgr: Arc::new(Mutex::new(None)),
            tool_mgr: Arc::new(Mutex::new(None)),
            screen_capturer: Arc::new(Mutex::new(None)),
            metrics: Arc::new(Mutex::new(None)),
            progress_reader: Arc::new(Mutex::new(None)),
            step_rate_limiter: StepRateLimiter::default(),
            mission_client_override: Arc::new(Mutex::new(None)),
            alarm_scheduler: Arc::new(Mutex::new(None)),
            remote_task_active: Arc::new(AtomicBool::new(false)),
            remote_kill_switch: Arc::new(AtomicBool::new(false)),
            pending_mission_plans: Arc::new(Mutex::new(std::collections::HashMap::new())),
            doctor_provider: Arc::new(Mutex::new(None)),
            do_runner: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_components(
        client: Arc<TelegramClient>,
        config: Arc<Mutex<RemoteConfig>>,
        pairing_mgr: PairingManager,
        task_mgr: TaskManager,
        confirmation_mgr: ConfirmationManager,
        audit_logger: AuditLogger,
    ) -> Self {
        Self {
            client,
            config,
            pairing_mgr,
            task_mgr,
            confirmation_mgr,
            audit_logger,
            rate_limiter: SenderRateLimiter::default(),
            running: Arc::new(AtomicBool::new(false)),
            last_command_time: Arc::new(Mutex::new(None)),
            handler: Arc::new(Mutex::new(None)),
            computer_use_enabled: Arc::new(AtomicBool::new(
                ruby_config::ComputerUseConfig::load().enabled,
            )),
            bg_supervisor: Arc::new(Mutex::new(None)),
            voice_live_mgr: Arc::new(Mutex::new(None)),
            tool_mgr: Arc::new(Mutex::new(None)),
            screen_capturer: Arc::new(Mutex::new(None)),
            metrics: Arc::new(Mutex::new(None)),
            progress_reader: Arc::new(Mutex::new(None)),
            step_rate_limiter: StepRateLimiter::default(),
            mission_client_override: Arc::new(Mutex::new(None)),
            alarm_scheduler: Arc::new(Mutex::new(None)),
            remote_task_active: Arc::new(AtomicBool::new(false)),
            remote_kill_switch: Arc::new(AtomicBool::new(false)),
            pending_mission_plans: Arc::new(Mutex::new(std::collections::HashMap::new())),
            doctor_provider: Arc::new(Mutex::new(None)),
            do_runner: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_computer_use_enabled(&self, enabled: bool) {
        self.computer_use_enabled.store(enabled, Ordering::SeqCst);
    }

    pub fn is_computer_use_enabled(&self) -> bool {
        self.computer_use_enabled.load(Ordering::SeqCst)
    }

    pub fn set_command_handler(&self, handler: Arc<dyn RemoteCommandHandler>) {
        *self.handler.lock().unwrap() = Some(handler);
    }

    pub fn task_manager(&self) -> TaskManager {
        self.task_mgr.clone()
    }

    pub fn confirmation_manager(&self) -> ConfirmationManager {
        self.confirmation_mgr.clone()
    }

    pub fn pairing_manager(&self) -> PairingManager {
        self.pairing_mgr.clone()
    }

    /// Disconnects and unpairs the current remote.
    pub fn disconnect_remote(&self) -> Result<(), String> {
        let mut lock = self.config.lock().map_err(|e| e.to_string())?;
        lock.paired_user_id = None;
        save_remote_config(&lock)?;
        self.pairing_mgr.clear();
        self.running.store(false, Ordering::SeqCst);
        info!("Remote disconnected and user unpaired by request.");
        Ok(())
    }

    /// Returns the current remote status.
    pub fn get_status(&self) -> RemoteStatus {
        let lock = self.config.lock().ok();
        let paired_user_id = lock.as_ref().and_then(|c| c.paired_user_id);
        let paired = paired_user_id.is_some();
        let enabled = lock.as_ref().map(|c| c.enabled).unwrap_or(false);

        let (active_pairing_code, pairing_code_expires_in_secs) = if !paired {
            let (code, remaining) = self.pairing_mgr.get_or_generate_code();
            (Some(code), Some(remaining))
        } else {
            (None, None)
        };

        RemoteStatus {
            enabled,
            paired,
            paired_user_id,
            connected: self.running.load(Ordering::SeqCst),
            active_pairing_code,
            pairing_code_expires_in_secs,
            last_command_time_secs: self.last_command_time.lock().ok().and_then(|t| *t),
        }
    }

    /// Sends a proactive failure report or "I'm stuck, what now?" message to Haseeb (paired user).
    pub async fn notify_stuck_or_failed(
        &self,
        context: &str,
        details: &str,
    ) -> Result<(), RemoteError> {
        let paired_id = {
            let lock = self
                .config
                .lock()
                .map_err(|e| RemoteError::Io(e.to_string()))?;
            lock.paired_user_id
        };

        if let Some(user_id) = paired_id {
            let message = format!(
                "⚠️ [Ruby Alert] I'm stuck or encountered a failure during {context}:\n{details}\n\nWhat would you like me to do next? (Reply with instructions or /stop to halt)"
            );
            self.send_redacted_reply(user_id, &message).await?;
            self.audit_logger
                .log_entry(user_id, None, "notify_stuck", "sent");
            info!(
                "Sent stuck/failure notification to paired user ID {}",
                user_id
            );
            Ok(())
        } else {
            warn!("Cannot send stuck/failure alert: No paired Telegram user configured.");
            Err(RemoteError::Auth("No paired user ID to notify".into()))
        }
    }

    /// Applies secret redaction and sends. If text exceeds 4000 chars, sends preview + document upload.
    async fn send_redacted_reply(&self, chat_id: i64, text: &str) -> Result<(), RemoteError> {
        let sanitized = redact_sensitive_content(text, None);
        if sanitized.len() <= TELEGRAM_MAX_MESSAGE_CHARS {
            self.client.send_message(chat_id, &sanitized).await?;
        } else {
            let cut = floor_char_boundary(&sanitized, 1000);
            let preview = format!(
                "{}\n\n[... output exceeds {} characters; full text attached below as output.txt]",
                &sanitized[..cut],
                TELEGRAM_MAX_MESSAGE_CHARS
            );
            let _ = self.client.send_message(chat_id, &preview).await;
            let _ = self
                .client
                .send_document(
                    chat_id,
                    "output.txt",
                    sanitized.as_bytes(),
                    Some("Full command output"),
                )
                .await;
        }
        Ok(())
    }

    /// Dispatches a single incoming Telegram update.
    pub async fn process_update(
        &self,
        update: serde_json::Value,
        now_secs: u64,
    ) -> Result<Option<i64>, RemoteError> {
        let update_id = match update["update_id"].as_i64() {
            Some(id) => id,
            None => return Ok(None),
        };

        let message = &update["message"];
        if message.is_null() {
            return Ok(Some(update_id));
        }

        // 1. Strict chat type filter: Only private chats allowed
        let chat_type = message["chat"]["type"].as_str().unwrap_or("");
        if chat_type != "private" {
            debug!("Ignoring non-private message (chat type: '{}')", chat_type);
            return Ok(Some(update_id));
        }

        let sender_id = match message["from"]["id"].as_i64() {
            Some(id) => id,
            None => return Ok(Some(update_id)),
        };

        let chat_id = match message["chat"]["id"].as_i64() {
            Some(id) => id,
            None => return Ok(Some(update_id)),
        };

        let message_date = message["date"].as_u64().unwrap_or(0);
        let raw_text = message["text"].as_str().unwrap_or("").trim();

        let paired_user_id = self.config.lock().ok().and_then(|c| c.paired_user_id);

        // 2. Pairing Gate
        if paired_user_id.is_none() {
            // Unpaired mode: Check for /pair <code>
            if raw_text.starts_with("/pair") {
                let parts: Vec<&str> = raw_text.split_whitespace().collect();
                if parts.len() == 2 {
                    let code = parts[1];
                    match self.pairing_mgr.validate_code(code) {
                        PairingResult::Success => {
                            if let Ok(mut lock) = self.config.lock() {
                                lock.paired_user_id = Some(sender_id);
                                let _ = save_remote_config(&lock);
                            }
                            self.audit_logger
                                .log_entry(sender_id, None, "pair", "success");
                            info!(
                                "Telegram bot paired successfully with user ID: {}",
                                sender_id
                            );
                            self.send_redacted_reply(
                                chat_id,
                                "✅ Paired successfully with Ruby Assistant.\nUse /help to view available commands.",
                            )
                            .await?;
                            return Ok(Some(update_id));
                        }
                        PairingResult::MaxAttemptsExceeded => {
                            self.audit_logger.log_entry(
                                sender_id,
                                None,
                                "pair",
                                "invalidated_max_attempts_exceeded",
                            );
                            warn!(
                                "Pairing code invalidated after 5 failed attempts from sender ID: {}",
                                sender_id
                            );
                            self.send_redacted_reply(
                                chat_id,
                                "❌ Pairing code invalidated after 5 failed attempts. Please generate a new code in the Ruby Assistant Console.",
                            )
                            .await?;
                            return Ok(Some(update_id));
                        }
                        PairingResult::InvalidOrExpired => {
                            self.audit_logger.log_entry(
                                sender_id,
                                None,
                                "pair",
                                "invalid_or_expired_code",
                            );
                            warn!(
                                "Rejected invalid or expired pairing attempt from sender ID: {}",
                                sender_id
                            );
                            self.send_redacted_reply(
                                chat_id,
                                "❌ Invalid or expired pairing code. Please generate a fresh code in the Ruby Assistant Console.",
                            )
                            .await?;
                            return Ok(Some(update_id));
                        }
                    }
                }
                // Malformed /pair command
                self.audit_logger
                    .log_entry(sender_id, None, "pair", "invalid_or_expired_code");
                warn!(
                    "Rejected malformed pairing attempt from sender ID: {}",
                    sender_id
                );
                self.send_redacted_reply(
                    chat_id,
                    "❌ Invalid or expired pairing code. Please generate a fresh code in the Ruby Assistant Console.",
                )
                .await?;
                return Ok(Some(update_id));
            }

            // In unpaired mode, silently ignore any other command to prevent information leakage
            return Ok(Some(update_id));
        }

        // 3. Authorization check: Drop every message from unauthorized user IDs silently (no reply)
        let authorized_user_id = paired_user_id.unwrap();
        if sender_id != authorized_user_id {
            if self.rate_limiter.should_log(sender_id) {
                warn!("Ignored message from unauthorized sender ID: {}", sender_id);
            }
            self.audit_logger
                .log_entry(sender_id, None, "unauthorized", "dropped_silently");
            return Ok(Some(update_id));
        }

        // Update last command time
        if let Ok(mut t) = self.last_command_time.lock() {
            *t = Some(now_secs);
        }

        // 4. Staleness Gate: Drop messages older than 120s at receipt
        if now_secs.saturating_sub(message_date) > STALENESS_THRESHOLD_SECS {
            self.audit_logger.log_entry(
                sender_id,
                None,
                "stale_message",
                "dropped_offline_reply_sent",
            );
            warn!(
                "Dropped stale message from sender ID: {} (age: {}s > 120s threshold)",
                sender_id,
                now_secs.saturating_sub(message_date)
            );
            self.send_redacted_reply(chat_id, "Laptop was offline — resend if still needed")
                .await?;
            return Ok(Some(update_id));
        }

        // 5. Command Parsing & Execution
        let (cmd, args) = if raw_text.starts_with('/') {
            let mut parts = raw_text.splitn(2, ' ');
            let command = parts.next().unwrap_or("").to_ascii_lowercase();
            let remainder = parts.next().unwrap_or("").trim();
            (command, remainder)
        } else {
            ("plain_text".to_string(), raw_text)
        };

        match cmd.as_str() {
            "/help" => {
                let help_text = "Ruby Assistant Remote (Mode A & Mode B Background)\n\n\
                Available Commands:\n\
                • /do <goal> - Run a confirmed computer-use goal (one at a time)\n\
                • /screen - Capture and receive current desktop screenshot\n\
                • /mission <goal> - Propose plan & run Mission Mode developer loop\n\
                • /doctor - Run Ruby Doctor health checks\n\
                • /jobs - List background tasks in Mode B queue\n\
                • /job <id> - View detailed status of a background task\n\
                • /cancel <id> - Cancel a running or queued background task\n\
                • /logs <id> - Retrieve execution logs for a background task\n\
                • /status - Laptop power, battery, uptime, active tasks & progress (done/current/remaining)\n\
                • /progress - Direct alias for live task progress tracker view\n\
                • /alarms - List scheduled alarms and reminders\n\
                • /cancel_alarm <id> - Cancel a scheduled alarm by ID\n\
                • /tasks - View recent tasks and current states\n\
                • /stop - Immediately cancel all active and queued tasks\n\
                • /ag [id] - Inspect Antigravity agent conversations & artifact summaries\n\
                • /yes <code> - Confirm pending escalated action\n\
                • /no - Cancel pending escalated action\n\
                • /help - Show this command list\n\
                • Read-only tools (inside allowed roots):\n\
                  - list <path> / ls <path>\n\
                  - read <path> / cat <path> (capped at 64KB, binary refused)\n\
                  - info <path> / stat <path>\n\
                  - send <path> / fetch <path> (document upload capped at 10MB)\n\
                  - git status / git log / git diff\n\
                  - gh pr list / gh issue list";
                self.audit_logger
                    .log_entry(sender_id, None, "help", "success");
                self.send_redacted_reply(chat_id, help_text).await?;
            }
            "/screen" => {
                let allow_screenshots = self.config.lock().unwrap().allow_screenshots;
                if !allow_screenshots {
                    self.audit_logger
                        .log_entry(sender_id, None, "screen", "refused_disabled");
                    self.send_redacted_reply(
                        chat_id,
                        "❌ Screen capture is disabled in configuration (remote.allow_screenshots = false).",
                    )
                    .await?;
                } else {
                    let capturer_opt = self.screen_capturer.lock().unwrap().clone();
                    if capturer_opt.is_none() {
                        self.audit_logger
                            .log_entry(sender_id, None, "screen", "not_initialized");
                        self.send_redacted_reply(
                            chat_id,
                            "❌ Screen capture is not initialized or computer use is unavailable.",
                        )
                        .await?;
                    } else {
                        let code = self
                            .confirmation_mgr
                            .register_action("remote_screen_capture", "remote_screen_capture");
                        let expires = crate::confirmation::CONFIRMATION_TTL.as_secs();
                        self.audit_logger.log_entry(
                            sender_id,
                            None,
                            "screen",
                            "pending_confirmation",
                        );
                        let prompt = format!(
                            "⚠️ Confirm remote screen capture?\nNotice: Telegram bot messages are not end-to-end encrypted.\nReply /yes {code} (expires in {expires}s) or /no to reject."
                        );
                        self.send_redacted_reply(chat_id, &prompt).await?;
                    }
                }
            }
            "/jobs" => {
                let reply = {
                    let guard = self.bg_supervisor.lock().unwrap();
                    if let Some(supervisor) = guard.as_ref() {
                        ruby_core::tasks::handle_background_command(supervisor, "/jobs", "")
                    } else {
                        "Mode B Background Supervisor is not initialized.".to_string()
                    }
                };
                self.audit_logger
                    .log_entry(sender_id, None, "jobs", "success");
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            "/job" => {
                let reply = {
                    let guard = self.bg_supervisor.lock().unwrap();
                    if let Some(supervisor) = guard.as_ref() {
                        ruby_core::tasks::handle_background_command(supervisor, "/job", args.trim())
                    } else {
                        "Mode B Background Supervisor is not initialized.".to_string()
                    }
                };
                self.audit_logger.log_entry(sender_id, None, "job", "query");
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            "/cancel" => {
                let reply = {
                    let guard = self.bg_supervisor.lock().unwrap();
                    if let Some(supervisor) = guard.as_ref() {
                        ruby_core::tasks::handle_background_command(
                            supervisor,
                            "/cancel",
                            args.trim(),
                        )
                    } else {
                        "Mode B Background Supervisor is not initialized.".to_string()
                    }
                };
                self.audit_logger
                    .log_entry(sender_id, None, "cancel", "cancelled");
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            "/logs" => {
                let trimmed = args.trim();
                let is_uuid = uuid::Uuid::parse_str(trimmed).is_ok();
                let redacted = if !trimmed.is_empty() && is_uuid {
                    let raw_logs = {
                        let guard = self.bg_supervisor.lock().unwrap();
                        if let Some(supervisor) = guard.as_ref() {
                            ruby_core::tasks::handle_background_command(
                                supervisor, "/logs", trimmed,
                            )
                        } else {
                            "Mode B Background Supervisor is not initialized.".to_string()
                        }
                    };
                    redact_sensitive_content(&raw_logs, None)
                } else {
                    let n = trimmed.parse::<usize>().unwrap_or(10).min(50);
                    let paths = ruby_config::RubyPaths::resolve();
                    let log_dir = paths
                        .workspace_dir
                        .parent()
                        .unwrap_or(std::path::Path::new("."))
                        .join("logs");
                    let logger = ruby_core::logging::RedactedJsonLogger::new(log_dir);
                    let recent = logger.get_recent_logs(None, n);
                    if recent.is_empty() {
                        "No system logs recorded yet.".to_string()
                    } else {
                        let mut lines =
                            vec![format!("📋 Last {} Redacted System Logs:", recent.len())];
                        for e in recent {
                            lines.push(format!(
                                "[{}] {} {}: {}",
                                e.timestamp, e.level, e.target, e.message
                            ));
                        }
                        lines.join("\n")
                    }
                };
                self.audit_logger
                    .log_entry(sender_id, None, "logs", "query");

                if redacted.len() > 4000 {
                    let cut = floor_char_boundary(&redacted, 500);
                    let preview = format!(
                        "📋 Logs (preview):\n{}\n\n[Full logs attached as document]",
                        &redacted[..cut]
                    );
                    self.send_redacted_reply(chat_id, &preview).await?;
                    let doc_name = format!(
                        "logs_{}.txt",
                        if trimmed.is_empty() {
                            "system"
                        } else {
                            trimmed
                        }
                    );
                    self.client
                        .send_document(chat_id, &doc_name, redacted.as_bytes(), Some("Full logs"))
                        .await?;
                } else {
                    self.send_redacted_reply(chat_id, &redacted).await?;
                }
            }
            "/do" => {
                let goal = args.trim();
                if !self.computer_use_enabled.load(Ordering::SeqCst) {
                    self.send_redacted_reply(
                        chat_id,
                        "❌ Computer Use is disabled in settings (computer_use_enabled = false).",
                    )
                    .await?;
                } else if goal.is_empty() {
                    self.send_redacted_reply(chat_id, "Usage: /do <goal>")
                        .await?;
                } else if self.remote_task_active.load(Ordering::SeqCst) {
                    self.send_redacted_reply(
                        chat_id,
                        "❌ A remote task is already running (one remote task at a time). Send /stop to cancel it first.",
                    )
                    .await?;
                } else {
                    let action_desc = format!("Remote /do: {}", goal);
                    let code = self
                        .confirmation_mgr
                        .register_action("remote_do", &action_desc);
                    let expires = crate::confirmation::CONFIRMATION_TTL.as_secs();
                    self.audit_logger
                        .log_entry(sender_id, None, "do", "pending_confirmation");
                    let prompt_msg = format!(
                        "⚠️ Remote Computer Use (/do) requires confirmation:\n\
                        • Goal: \"{}\"\n\
                        Reply /yes {} (expires in {}s) or /no to cancel.",
                        goal, code, expires
                    );
                    self.send_redacted_reply(chat_id, &prompt_msg).await?;
                }
            }
            "/doctor" => {
                let report = if let Some(provider) = self.doctor_provider.lock().unwrap().clone() {
                    provider()
                } else {
                    "🩺 Ruby Doctor (Remote Summary):\n• Telegram: PASS (connected)\n• Run full hardware/key diagnostics from Desktop Settings > Ruby Doctor."
                        .to_string()
                };
                self.audit_logger
                    .log_entry(sender_id, None, "doctor", "success");
                self.send_redacted_reply(chat_id, &report).await?;
            }
            "/mission_edit" => {
                let edited = args.trim();
                if edited.is_empty() {
                    self.send_redacted_reply(
                        chat_id,
                        "Usage: /mission_edit <step 1> | <step 2> | ...",
                    )
                    .await?;
                } else {
                    let steps: Vec<String> = edited
                        .split('|')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let updated_msg = {
                        let mut plans = self.pending_mission_plans.lock().unwrap();
                        if let Some((_k, v)) = plans.iter_mut().next() {
                            *v = steps.clone();
                            let numbered = steps
                                .iter()
                                .enumerate()
                                .map(|(i, s)| format!("{}. {}", i + 1, s))
                                .collect::<Vec<_>>()
                                .join("\n");
                            Some(format!(
                                "✏️ Updated Mission Plan:\n{}\nReply /yes <code> to run or /no to reject.",
                                numbered
                            ))
                        } else {
                            None
                        }
                    };
                    if let Some(msg) = updated_msg {
                        self.send_redacted_reply(chat_id, &msg).await?;
                    } else {
                        self.send_redacted_reply(chat_id, "No pending mission plan to edit.")
                            .await?;
                    }
                }
            }
            "/mission" => {
                let goal = args.trim();
                if goal.is_empty() {
                    self.send_redacted_reply(
                        chat_id,
                        "Usage: /mission <goal> (e.g. /mission Refactor authentication module)",
                    )
                    .await?;
                } else if self.remote_task_active.load(Ordering::SeqCst) {
                    self.send_redacted_reply(
                        chat_id,
                        "❌ A remote task is already running (one remote task at a time). Send /stop first.",
                    )
                    .await?;
                } else {
                    let ws_root = {
                        let conf = self.config.lock().unwrap();
                        if !conf.allowed_roots.is_empty() {
                            conf.allowed_roots[0].clone()
                        } else {
                            ruby_config::RubyPaths::resolve().workspace_dir
                        }
                    };
                    let app_config = ruby_config::AppConfig::load();
                    let backend_choice = "agy";

                    if backend_choice == "gemini" && !app_config.gemini_cli_enabled {
                        self.send_redacted_reply(
                            chat_id,
                            "❌ Gemini CLI backend is disabled in settings (gemini_cli_enabled = false). Enable it in Settings to run Gemini missions.",
                        )
                        .await?;
                        return Ok(Some(update_id));
                    }

                    // A3: Propose numbered plan BEFORE asking for confirmation
                    let proposed_plan = {
                        let client_opt = self.mission_client_override.lock().unwrap().clone();
                        if let Some(client) = client_opt {
                            let cfg = ruby_core::mission::MissionConfig {
                                mission_id: "plan-preview".to_string(),
                                goal: goal.to_string(),
                                workspace_root: ws_root.clone(),
                                allowed_roots: vec![ws_root.clone()],
                                ..Default::default()
                            };
                            let sup = ruby_core::mission::MissionSupervisor::new(
                                cfg,
                                ws_root.join("logs"),
                            );
                            sup.propose_plan(&*client).await.unwrap_or_else(|_| {
                                vec![
                                    format!("Inspect workspace for '{}'", goal),
                                    format!("Implement changes for '{}'", goal),
                                    "Run tests and verify".to_string(),
                                ]
                            })
                        } else {
                            vec![
                                format!("Inspect workspace for '{}'", goal),
                                format!("Implement changes for '{}'", goal),
                                "Run tests and verify".to_string(),
                            ]
                        }
                    };

                    let action_desc = format!("Mission Mode: {}", goal);
                    let code = self
                        .confirmation_mgr
                        .register_action("mission_mode", &action_desc);
                    self.pending_mission_plans
                        .lock()
                        .unwrap()
                        .insert(code.clone(), proposed_plan.clone());
                    let expires = crate::confirmation::CONFIRMATION_TTL.as_secs();

                    self.audit_logger
                        .log_entry(sender_id, None, "mission", "pending_confirmation");

                    let numbered_plan = proposed_plan
                        .iter()
                        .enumerate()
                        .map(|(i, s)| format!("{}. {}", i + 1, s))
                        .collect::<Vec<_>>()
                        .join("\n");

                    let prompt_msg = format!(
                        "⚠️ Mission Mode Plan (approval required):\n\
                        • Goal: \"{}\"\n\
                        • Workspace: {}\n\
                        • Plan:\n{}\n\n\
                        Reply /yes {} to approve & run, /mission_edit <s1> | <s2> to edit, or /no to reject (expires in {}s).",
                        goal,
                        ws_root.display(),
                        numbered_plan,
                        code,
                        expires
                    );
                    self.send_redacted_reply(chat_id, &prompt_msg).await?;
                }
            }
            "/ag" => {
                let ag_reply = crate::antigravity::inspect_antigravity_brain(if args.is_empty() {
                    None
                } else {
                    Some(args)
                });
                self.audit_logger
                    .log_entry(sender_id, None, "ag", "success");
                self.send_redacted_reply(chat_id, &ag_reply).await?;
            }
            "/alarms" => {
                let sched_opt = self.alarm_scheduler.lock().unwrap().clone();
                let reply = match sched_opt {
                    None => "⏰ Alarm scheduler not initialized.".to_string(),
                    Some(sched) => match sched.list_active_alarms() {
                        Ok(list) if list.is_empty() => "⏰ No active alarms scheduled.".to_string(),
                        Ok(list) => {
                            let now_u = chrono::Utc::now();
                            let tz_off = ruby_core::alarms::local_timezone_offset_secs();
                            let mut out = format!("⏰ Scheduled Alarms ({}):\n", list.len());
                            for a in list {
                                let t_str = chrono::DateTime::parse_from_rfc3339(&a.fire_at_utc)
                                    .map(|dt| {
                                        ruby_core::alarms::format_resolved_time(
                                            dt.with_timezone(&chrono::Utc),
                                            now_u,
                                            tz_off,
                                        )
                                    })
                                    .unwrap_or_else(|_| a.fire_at_utc.clone());
                                out.push_str(&format!(
                                    "• [{}] {} — {} ({:?}, {:?})\n",
                                    a.id, a.label, t_str, a.repeat_rule, a.status
                                ));
                            }
                            out
                        }
                        Err(e) => format!("❌ Failed to list alarms: {e}"),
                    },
                };
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            "/cancel_alarm" => {
                let id = args.trim();
                if id.is_empty() {
                    self.send_redacted_reply(chat_id, "Usage: /cancel_alarm <id>")
                        .await?;
                } else {
                    let sched_opt = self.alarm_scheduler.lock().unwrap().clone();
                    let reply = match sched_opt {
                        None => "⏰ Alarm scheduler not initialized.".to_string(),
                        Some(sched) => match sched.cancel_alarm(id) {
                            Ok(true) => format!("✅ Cancelled alarm [{id}]."),
                            Ok(false) => format!("❌ No alarm found with ID [{id}]."),
                            Err(e) => format!("❌ Error cancelling alarm: {e}"),
                        },
                    };
                    self.send_redacted_reply(chat_id, &reply).await?;
                }
            }
            "/status" | "/progress" => {
                let power = get_system_power_status();
                let active_tasks = self.task_mgr.active_task_count();
                let mut status_reply = format!(
                    "Ruby Laptop Status:\n\
                    • State: Active & Polling\n\
                    • Power: {}\n\
                    • Uptime: {}\n\
                    • Active Tasks: {}",
                    power.battery_status_desc, power.uptime_desc, active_tasks
                );
                if let Some(reader) = self.get_progress_reader() {
                    status_reply.push_str("\n\n");
                    status_reply.push_str(&reader.format_view());
                } else {
                    status_reply.push_str(
                        "\n\n📊 Task Progress:\n• Status: No active task running (idle).",
                    );
                }
                if let Some(ref m) = *self.metrics.lock().unwrap() {
                    status_reply.push_str("\n\n");
                    status_reply.push_str(&m.format_status_report());
                }
                self.audit_logger
                    .log_entry(sender_id, None, "status", "success");
                self.send_redacted_reply(chat_id, &status_reply).await?;
            }
            "/wipe" => {
                self.audit_logger
                    .log_entry(sender_id, None, "wipe", "refused_desktop_only");
                self.send_redacted_reply(
                    chat_id,
                    "❌ /wipe is desktop-only and cannot be executed remotely.",
                )
                .await?;
            }
            "/tasks" => {
                let recent = self.task_mgr.get_recent_tasks(5);
                let reply = if recent.is_empty() {
                    "No recent tasks recorded.".to_string()
                } else {
                    let mut lines = vec!["Recent Remote Tasks:".to_string()];
                    for t in recent {
                        lines.push(format!(
                            "• [{}] State: {} | Prompt: \"{}\"",
                            t.id,
                            t.state.as_str(),
                            t.raw_prompt
                        ));
                    }
                    lines.join("\n")
                };
                self.audit_logger
                    .log_entry(sender_id, None, "tasks", "success");
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            "/stop" => {
                self.remote_kill_switch.store(true, Ordering::SeqCst);
                self.remote_task_active.store(false, Ordering::SeqCst);
                let cancelled_count = self.task_mgr.cancel_all_active();
                let pending_action = self.confirmation_mgr.cancel_pending();

                // Stop voice live streaming immediately
                let voice_live_opt = self.voice_live_mgr.lock().unwrap().clone();
                if let Some(voice_live) = voice_live_opt {
                    let _ = voice_live.stop().await;
                }

                // Stop all MCP server processes
                let tool_mgr_opt = self.tool_mgr.lock().unwrap().clone();
                if let Some(tool_mgr) = tool_mgr_opt {
                    let _ = tool_mgr.stop_all().await;
                }

                // Cancel any running background tasks
                if let Some(supervisor) = self.bg_supervisor.lock().unwrap().as_ref() {
                    if let Ok(jobs) = supervisor.list_jobs(10) {
                        for j in jobs {
                            if matches!(
                                j.status,
                                ruby_core::TaskStatus::Running
                                    | ruby_core::TaskStatus::Queued
                                    | ruby_core::TaskStatus::NeedsInput
                            ) {
                                let _ = supervisor.cancel(j.id);
                            }
                        }
                    }
                }

                self.audit_logger
                    .log_entry(sender_id, None, "stop", "all_cancelled");
                let reply = if cancelled_count > 0 || pending_action.is_some() {
                    format!(
                        "🛑 Cancelled {} active task(s), stopped voice/tools, and cleared pending actions.",
                        cancelled_count
                    )
                } else {
                    "🛑 Stop confirmed. Stopped active sessions and tools.".to_string()
                };
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            "/quit" => {
                let code = self
                    .confirmation_mgr
                    .register_action("remote_quit", "Remote Ruby Application Shutdown");
                let expires = crate::confirmation::CONFIRMATION_TTL.as_secs();
                self.audit_logger
                    .log_entry(sender_id, None, "quit", "pending_confirmation");
                let prompt = format!(
                    "⚠️ Confirm remote Ruby application shutdown?\nNotice: This will terminate the Ruby process on the host machine.\nReply /yes {code} (expires in {expires}s) or /no to cancel."
                );
                self.send_redacted_reply(chat_id, &prompt).await?;
            }
            "/yes" => {
                let code = args;
                if code.is_empty() {
                    self.send_redacted_reply(chat_id, "Usage: /yes <code>")
                        .await?;
                } else {
                    match self.confirmation_mgr.verify_code(code) {
                        Ok(action) => {
                            self.audit_logger
                                .log_entry(sender_id, None, "yes", "confirmed");
                            let recent = self.task_mgr.get_recent_tasks(5);
                            if let Some(t) = recent.iter().find(|t| {
                                t.sender_id == sender_id && t.state == TaskState::NeedsInput
                            }) {
                                self.task_mgr.update_task_state(
                                    &t.id,
                                    TaskState::Done,
                                    Some(format!("Confirmed: {}", action.description)),
                                    None,
                                );
                            }
                            if action.description == "remote_quit"
                                || action.description == "Remote Ruby Application Shutdown"
                            {
                                self.audit_logger.log_entry(
                                    sender_id,
                                    None,
                                    "quit",
                                    "confirmed_shutdown",
                                );
                                self.send_redacted_reply(
                                    chat_id,
                                    "🛑 Ruby application is shutting down gracefully. Goodbye.",
                                )
                                .await?;
                                self.running.store(false, Ordering::SeqCst);
                                return Ok(Some(update_id));
                            }
                            if action.description == "remote_screen_capture" {
                                let capturer_opt = self.screen_capturer.lock().unwrap().clone();
                                if let Some(capturer) = capturer_opt {
                                    match capturer.capture_screen().await {
                                        Ok(captured) => {
                                            self.audit_logger
                                                .log_entry(sender_id, None, "screen", "success");
                                            let caption = format!(
                                                "📸 Desktop Screenshot ({}x{})",
                                                captured.width, captured.height
                                            );
                                            let send_res = self
                                                .client
                                                .send_photo(
                                                    chat_id,
                                                    "screen.jpg",
                                                    &captured.data,
                                                    Some(&caption),
                                                )
                                                .await;

                                            if send_res.is_err() {
                                                let doc_res = self
                                                    .client
                                                    .send_document(
                                                        chat_id,
                                                        "screen.jpg",
                                                        &captured.data,
                                                        Some(&caption),
                                                    )
                                                    .await;
                                                if let Err(e) = doc_res {
                                                    self.send_redacted_reply(
                                                        chat_id,
                                                        &format!(
                                                            "❌ Failed to send screenshot: {e}"
                                                        ),
                                                    )
                                                    .await?;
                                                }
                                            }
                                        }
                                        Err(reason) => {
                                            let sanitized_reason =
                                                reason.replace(' ', "_").to_lowercase();
                                            self.audit_logger.log_entry(
                                                sender_id,
                                                None,
                                                "screen",
                                                &format!("refused_{sanitized_reason}"),
                                            );
                                            self.send_redacted_reply(
                                                chat_id,
                                                &format!("❌ Screen capture refused: {reason}."),
                                            )
                                            .await?;
                                        }
                                    }
                                } else {
                                    self.audit_logger.log_entry(
                                        sender_id,
                                        None,
                                        "screen",
                                        "not_initialized",
                                    );
                                    self.send_redacted_reply(
                                        chat_id,
                                        "❌ Screen capture is not initialized or computer use is unavailable.",
                                    )
                                    .await?;
                                }
                            } else if action.description.starts_with("Remote /do: ") {
                                if self.remote_task_active.swap(true, Ordering::SeqCst) {
                                    self.send_redacted_reply(
                                        chat_id,
                                        "❌ A remote task is already running (one remote task at a time).",
                                    )
                                    .await?;
                                    return Ok(Some(update_id));
                                }
                                self.remote_kill_switch.store(false, Ordering::SeqCst);
                                let goal = action
                                    .description
                                    .strip_prefix("Remote /do: ")
                                    .unwrap_or(&action.description)
                                    .to_string();
                                let (updater, reader) =
                                    ruby_core::progress::ProgressTracker::for_computer_use(
                                        &goal, 10,
                                    );
                                *self.progress_reader.lock().unwrap() = Some(reader);

                                let rate_limiter = self.step_rate_limiter.clone();
                                let client_step = Arc::clone(&self.client);
                                updater.set_listener(Arc::new(move |ev| {
                                    let line = match ev.status {
                                        ruby_core::progress::StepStatus::Done => format!(
                                            "✅ /do step {}/{} done: {}",
                                            ev.step_index, ev.total_steps, ev.step_name
                                        ),
                                        ruby_core::progress::StepStatus::Failed => format!(
                                            "❌ /do step {}/{} failed: {}",
                                            ev.step_index, ev.total_steps, ev.step_name
                                        ),
                                        _ => return,
                                    };
                                    if let Some(batched) = rate_limiter.enqueue_or_flush(line) {
                                        let c = Arc::clone(&client_step);
                                        tokio::spawn(async move {
                                            let _ = c.send_message(chat_id, &batched).await;
                                        });
                                    }
                                }));

                                let runner_opt = self.do_runner.lock().unwrap().clone();
                                let kill_sw = Arc::clone(&self.remote_kill_switch);
                                let active_flag = Arc::clone(&self.remote_task_active);
                                let client_done = Arc::clone(&self.client);
                                let goal_done = goal.clone();

                                tokio::spawn(async move {
                                    let res = if let Some(runner) = runner_opt {
                                        runner(goal_done.clone(), updater.clone(), kill_sw.clone())
                                            .await
                                    } else {
                                        Err("Remote /do runner not initialized on this host."
                                            .to_string())
                                    };
                                    active_flag.store(false, Ordering::SeqCst);
                                    let summary = match res {
                                        Ok(msg) => format!("✅ /do completed: {msg}"),
                                        Err(e) => format!("❌ /do stopped/failed: {e}"),
                                    };
                                    let _ = client_done.send_message(chat_id, &summary).await;
                                });

                                self.send_redacted_reply(
                                    chat_id,
                                    &format!("🚀 Remote /do started: \"{}\"\nSend /status for progress or /stop to halt.", goal),
                                )
                                .await?;
                            } else if action.description.starts_with("Mission Mode: ") {
                                let approved_plan = self
                                    .pending_mission_plans
                                    .lock()
                                    .unwrap()
                                    .remove(code)
                                    .unwrap_or_default();
                                let goal = action
                                    .description
                                    .strip_prefix("Mission Mode: ")
                                    .unwrap_or(&action.description)
                                    .to_string();

                                let (ws_root, allowed_roots) = {
                                    let conf = self.config.lock().unwrap();
                                    if !conf.allowed_roots.is_empty() {
                                        (conf.allowed_roots[0].clone(), conf.allowed_roots.clone())
                                    } else {
                                        let ruby_paths = ruby_config::RubyPaths::resolve();
                                        let ws = ruby_paths.workspace_dir.clone();
                                        (
                                            ws.clone(),
                                            vec![
                                                ws,
                                                std::path::PathBuf::from("D:\\projects"),
                                                std::path::PathBuf::from("D:\\"),
                                                std::env::temp_dir(),
                                            ],
                                        )
                                    }
                                };

                                let app_config = ruby_config::AppConfig::load();
                                let backend_choice = "agy";

                                if backend_choice == "gemini" && !app_config.gemini_cli_enabled {
                                    self.send_redacted_reply(
                                        chat_id,
                                        "❌ Gemini CLI backend is disabled in settings (gemini_cli_enabled = false).",
                                    )
                                    .await?;
                                    return Ok(Some(update_id));
                                }

                                let mission_id = format!(
                                    "mission-{}",
                                    ruby_policy::UnifiedConfirmationManager::generate_secure_code_6_digits()
                                );

                                let log_dir = ws_root
                                    .parent()
                                    .unwrap_or(std::path::Path::new("."))
                                    .join("logs");

                                let mission_config = ruby_core::mission::MissionConfig {
                                    mission_id: mission_id.clone(),
                                    goal: goal.clone(),
                                    workspace_root: ws_root.clone(),
                                    allowed_roots,
                                    max_steps: 30,
                                    max_wall_clock_seconds: 8 * 3600,
                                    max_output_bytes_per_step: 102400,
                                    dry_run: false,
                                    auto_rollback_on_failure: app_config.auto_rollback_on_failure,
                                    ..Default::default()
                                };

                                let supervisor = ruby_core::mission::MissionSupervisor::new(
                                    mission_config,
                                    log_dir,
                                );

                                if let Err(e) = supervisor.validate_workspace_confinement() {
                                    self.send_redacted_reply(
                                        chat_id,
                                        &format!(
                                            "❌ Mission rejected by policy: workspace confinement violation ({e})"
                                        ),
                                    )
                                    .await?;
                                    return Ok(Some(update_id));
                                }

                                let client_res = if let Some(override_client) =
                                    self.mission_client_override.lock().unwrap().clone()
                                {
                                    Ok(override_client)
                                } else {
                                    let gemini_path = std::path::PathBuf::from(
                                        std::env::var("GEMINI_PATH")
                                            .unwrap_or_else(|_| "gemini".to_string()),
                                    );
                                    let agy_path = std::path::PathBuf::from(
                                        std::env::var("AGY_PATH")
                                            .unwrap_or_else(|_| "agy".to_string()),
                                    );
                                    ruby_core::mission::create_mission_client(
                                        Some(backend_choice),
                                        app_config.gemini_cli_enabled,
                                        gemini_path,
                                        agy_path,
                                    )
                                };

                                let client = match client_res {
                                    Ok(c) => c,
                                    Err(e) => {
                                        self.send_redacted_reply(
                                            chat_id,
                                            &format!("❌ Failed to initialize mission client: {e}"),
                                        )
                                        .await?;
                                        return Ok(Some(update_id));
                                    }
                                };

                                let (updater, reader) =
                                    ruby_core::progress::ProgressTracker::for_mission(&goal, 30);
                                self.set_progress_reader(reader);

                                let client_notify = Arc::clone(&self.client);
                                let rate_limiter = self.step_rate_limiter.clone();
                                updater.set_listener(Arc::new(
                                    move |ev: ruby_core::progress::StepEvent| {
                                        let client = Arc::clone(&client_notify);
                                        match ev.status {
                                            ruby_core::progress::StepStatus::Done => {
                                                let line = if ev.total_unknown {
                                                    format!(
                                                        "✅ Step {} done: {} (step {} done, total unknown)",
                                                        ev.step_index, ev.step_name, ev.done_count
                                                    )
                                                } else {
                                                    format!(
                                                        "✅ Step {}/{} done: {} ({} done, {} remaining)",
                                                        ev.step_index,
                                                        ev.total_steps,
                                                        ev.step_name,
                                                        ev.done_count,
                                                        ev.remaining_count
                                                    )
                                                };
                                                if let Some(batched) = rate_limiter.enqueue_or_flush(line) {
                                                    tokio::spawn(async move {
                                                        let _ = client.send_message(chat_id, &batched).await;
                                                    });
                                                } else {
                                                    let rl_flush = rate_limiter.clone();
                                                    tokio::spawn(async move {
                                                        tokio::time::sleep(Duration::from_secs(5)).await;
                                                        if let Some(batched) = rl_flush.flush_if_ready() {
                                                            let _ = client.send_message(chat_id, &batched).await;
                                                        }
                                                    });
                                                }
                                            }
                                            ruby_core::progress::StepStatus::Failed => {
                                                let reason = ev
                                                    .message
                                                    .as_deref()
                                                    .unwrap_or("execution error");
                                                let fail_line = if ev.total_unknown {
                                                    format!(
                                                        "❌ Step {} failed: {}\n• Reason: {}",
                                                        ev.step_index, ev.step_name, reason
                                                    )
                                                } else {
                                                    format!(
                                                        "❌ Step {}/{} failed: {}\n• Reason: {}",
                                                        ev.step_index,
                                                        ev.total_steps,
                                                        ev.step_name,
                                                        reason
                                                    )
                                                };
                                                if let Some(immediate) =
                                                    rate_limiter.flush_bypass_for_urgent(Some(fail_line))
                                                {
                                                    tokio::spawn(async move {
                                                        let _ = client.send_message(chat_id, &immediate).await;
                                                    });
                                                }
                                            }
                                            _ => {}
                                        }
                                    },
                                ));

                                let mut sup = supervisor.with_progress_updater(updater);
                                let client_for_run = Arc::clone(&client);
                                let client_for_finish = Arc::clone(&self.client);
                                let audit_for_run = self.audit_logger.clone();
                                let mission_id_bg = mission_id.clone();
                                let rl_finish = self.step_rate_limiter.clone();

                                tokio::spawn(async move {
                                    match if approved_plan.is_empty() {
                                        sup.run_mission(client_for_run.as_ref()).await
                                    } else {
                                        sup.run_mission_with_plan(
                                            client_for_run.as_ref(),
                                            &approved_plan,
                                        )
                                        .await
                                    } {
                                        Ok(summary) => {
                                            audit_for_run.log_entry(
                                                sender_id,
                                                Some(&mission_id_bg),
                                                "mission",
                                                "completed",
                                            );
                                            let report = format!(
                                                "🌅 *Mission Completed Successfully*\n• Goal: {}\n• Steps: {}\n• Elapsed: {}s",
                                                summary.goal,
                                                summary.total_steps,
                                                summary.elapsed_seconds
                                            );
                                            if let Some(final_msg) =
                                                rl_finish.flush_bypass_for_urgent(Some(report))
                                            {
                                                let _ = client_for_finish
                                                    .send_message(chat_id, &final_msg)
                                                    .await;
                                            }
                                        }
                                        Err(e) => {
                                            audit_for_run.log_entry(
                                                sender_id,
                                                Some(&mission_id_bg),
                                                "mission",
                                                "failed",
                                            );
                                            let report = format!("❌ *Mission Failed*: {}", e);
                                            let _ = client_for_finish
                                                .send_message(chat_id, &report)
                                                .await;
                                        }
                                    }
                                });

                                self.audit_logger.log_entry(
                                    sender_id,
                                    Some(&mission_id),
                                    "mission",
                                    "confirmed_started",
                                );
                                let start_reply = format!(
                                    "🚀 Mission Mode [{}] initiated.\nGoal: \"{}\"\n\
                                    Live progress will be reported. Send /status or /progress to inspect tracker.",
                                    mission_id, goal
                                );
                                self.send_redacted_reply(chat_id, &start_reply).await?;
                            } else {
                                let reply = format!("✅ Confirmed action: {}", action.description);
                                self.send_redacted_reply(chat_id, &reply).await?;
                            }
                        }
                        Err(e) => {
                            self.audit_logger
                                .log_entry(sender_id, None, "yes", "rejected");
                            let reply = format!("❌ {}", e);
                            self.send_redacted_reply(chat_id, &reply).await?;
                        }
                    }
                }
            }
            "/no" => {
                let cancelled = self.confirmation_mgr.cancel_pending();
                self.audit_logger
                    .log_entry(sender_id, None, "no", "cancelled");
                let recent = self.task_mgr.get_recent_tasks(5);
                if let Some(t) = recent
                    .iter()
                    .find(|t| t.sender_id == sender_id && t.state == TaskState::NeedsInput)
                {
                    self.task_mgr.update_task_state(
                        &t.id,
                        TaskState::Cancelled,
                        None,
                        Some("User cancelled pending confirmation".into()),
                    );
                }
                let reply = match cancelled {
                    Some(act) => format!("❌ Rejected action: {}", act.description),
                    None => "❌ No pending action to reject.".to_string(),
                };
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            "plain_text" => {
                let is_query = is_plain_text_status_query(args);

                if is_query {
                    if let Some(reader) = self.get_progress_reader() {
                        self.audit_logger.log_entry(
                            sender_id,
                            None,
                            "plain_text_progress_query",
                            "success",
                        );
                        let view = reader.format_view();
                        self.send_redacted_reply(chat_id, &view).await?;
                        return Ok(Some(update_id));
                    } else {
                        self.send_redacted_reply(
                            chat_id,
                            "📊 Task Progress:\n• Status: No active task running (idle).",
                        )
                        .await?;
                        return Ok(Some(update_id));
                    }
                }

                let task = self.task_mgr.create_task(sender_id, args);
                let incoming = crate::types::IncomingMessage {
                    update_id,
                    message_id: message["message_id"].as_i64().unwrap_or(0),
                    sender_id,
                    chat_id,
                    text: args.to_string(),
                    timestamp_secs: message_date,
                    is_private: true,
                };
                let handler_opt = self.handler.lock().unwrap().clone();
                let reply = if let Some(h) = handler_opt {
                    self.task_mgr
                        .update_task_state(&task.id, TaskState::Running, None, None);
                    match h.handle_command(incoming).await {
                        Ok(CommandOutput::Text(res)) => {
                            if res.contains("requires confirmation") {
                                self.task_mgr.update_task_state(
                                    &task.id,
                                    TaskState::NeedsInput,
                                    Some(res.clone()),
                                    None,
                                );
                            } else {
                                self.task_mgr.update_task_state(
                                    &task.id,
                                    TaskState::Done,
                                    Some(res.clone()),
                                    None,
                                );
                            }
                            self.audit_logger.log_entry(
                                sender_id,
                                Some(&task.id),
                                "plain_text",
                                "task_completed",
                            );
                            res
                        }
                        Ok(CommandOutput::FileUpload { path }) => {
                            const MAX_UPLOAD_BYTES: u64 = 10 * 1024 * 1024;
                            let reply = match std::fs::metadata(&path) {
                                Ok(meta) if meta.len() > MAX_UPLOAD_BYTES => {
                                    format!(
                                        "Upload blocked: file size ({} bytes) exceeds 10 MB limit",
                                        meta.len()
                                    )
                                }
                                Ok(_) => match std::fs::read(&path) {
                                    Ok(bytes) => {
                                        let filename = path
                                            .file_name()
                                            .and_then(|f| f.to_str())
                                            .unwrap_or("document.bin");
                                        let _ = self
                                            .client
                                            .send_document(
                                                chat_id,
                                                filename,
                                                &bytes,
                                                Some(&format!("Document: {filename}")),
                                            )
                                            .await;
                                        format!("Sent document: {filename} ({} bytes)", bytes.len())
                                    }
                                    Err(_) => "Failed to read document for upload".to_string(),
                                },
                                Err(_) => "Failed to read document for upload".to_string(),
                            };
                            self.task_mgr.update_task_state(
                                &task.id,
                                TaskState::Done,
                                Some(reply.clone()),
                                None,
                            );
                            self.audit_logger.log_entry(
                                sender_id,
                                Some(&task.id),
                                "file_upload",
                                "task_completed",
                            );
                            reply
                        }
                        Err(e) => {
                            let err_msg = format!("Task failed: {}", e);
                            self.task_mgr.update_task_state(
                                &task.id,
                                TaskState::Failed,
                                None,
                                Some(err_msg.clone()),
                            );
                            self.audit_logger.log_entry(
                                sender_id,
                                Some(&task.id),
                                "plain_text",
                                "task_failed",
                            );
                            err_msg
                        }
                    }
                } else {
                    self.task_mgr.update_task_state(
                        &task.id,
                        TaskState::Done,
                        Some("received, tool execution isn't enabled yet".to_string()),
                        None,
                    );
                    self.audit_logger.log_entry(
                        sender_id,
                        Some(&task.id),
                        "plain_text",
                        "task_created_done",
                    );
                    format!("[{}] received, tool execution isn't enabled yet", task.id)
                };
                self.send_redacted_reply(chat_id, &reply).await?;
            }
            other => {
                let reply = format!(
                    "Unknown command '{}'. Send /help for available commands.",
                    other
                );
                self.send_redacted_reply(chat_id, &reply).await?;
            }
        }

        Ok(Some(update_id))
    }

    /// Broadcasts an alert or notification to the paired Telegram user (if paired).
    pub async fn broadcast_notification(&self, text: &str) -> Result<(), RemoteError> {
        let paired_id = self.config.lock().ok().and_then(|c| c.paired_user_id);
        if let Some(chat_id) = paired_id {
            self.send_redacted_reply(chat_id, text).await?;
        }
        Ok(())
    }

    /// Handles desktop session lock changes.
    /// On lock: pauses running Mode A tasks and notifies paired user via Telegram;
    /// Mode B (background jobs) continues running.
    pub async fn on_session_lock_changed(&self, is_locked: bool) -> Result<(), RemoteError> {
        if is_locked {
            let cu_active = self.is_computer_use_enabled();
            if cu_active {
                info!("Session locked: pausing Mode A Computer Use tasks");
                let recent = self.task_mgr.get_recent_tasks(5);
                for t in recent {
                    if t.state == TaskState::Running {
                        self.task_mgr.update_task_state(
                            &t.id,
                            TaskState::NeedsInput,
                            Some("Paused: Desktop session locked".into()),
                            None,
                        );
                    }
                }
                let paired_id = self.config.lock().unwrap().paired_user_id;
                if let Some(paired_id) = paired_id {
                    self.send_redacted_reply(
                        paired_id,
                        "⚠️ Desktop session locked: Mode A autonomous task paused for security. Mode B background tasks continue running.",
                    ).await?;
                }
            }
        }
        Ok(())
    }
}

#[async_trait]
impl ChannelAdapter for TelegramAdapter {
    fn name(&self) -> &str {
        "telegram"
    }

    async fn start_polling(
        &self,
        handler: Arc<dyn RemoteCommandHandler>,
    ) -> Result<(), RemoteError> {
        self.running.store(true, Ordering::SeqCst);
        *self.handler.lock().unwrap() = Some(Arc::clone(&handler));
        let client = Arc::clone(&self.client);
        let running = Arc::clone(&self.running);

        let mut offset = load_persisted_offset();
        info!(
            "Starting Telegram long polling with initial offset: {}",
            offset
        );

        // L4: Startup announcement to paired chat if paired
        let startup_paired_id = self.config.lock().ok().and_then(|c| c.paired_user_id);
        if let Some(paired_id) = startup_paired_id {
            let cu_on = self.computer_use_enabled.load(Ordering::SeqCst);
            let msg = format!(
                "Ruby online (v{}, mode_a: {}, shell: false)",
                env!("CARGO_PKG_VERSION"),
                if cu_on { "enabled" } else { "off" }
            );
            let _ = self.client.send_message(paired_id, &msg).await;
        }

        let mut backoff = Duration::from_millis(500);
        let max_backoff = Duration::from_secs(60);

        while running.load(Ordering::SeqCst) {
            let res = client.get_updates(Some(offset), 25).await;
            match res {
                Ok(val) => {
                    backoff = Duration::from_millis(500);
                    if let Some(updates) = val["result"].as_array() {
                        let now_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();

                        for update in updates {
                            match self.process_update(update.clone(), now_secs).await {
                                Ok(Some(up_id)) => {
                                    offset = up_id + 1;
                                    let _ = save_persisted_offset(offset);
                                }
                                Ok(None) => {}
                                Err(e) => {
                                    error!("Error processing Telegram update: {:?}", e);
                                }
                            }
                        }
                    }
                }
                Err(RemoteError::Conflict409) => {
                    warn!(
                        "Telegram 409 Conflict: Another poller is active. Pausing polling for 15s."
                    );
                    tokio::time::sleep(Duration::from_secs(15)).await;
                }
                Err(RemoteError::RateLimited429(retry_after)) => {
                    warn!(
                        "Telegram 429 Too Many Requests: Rate limited; waiting {}s.",
                        retry_after
                    );
                    tokio::time::sleep(Duration::from_secs(retry_after)).await;
                }
                Err(RemoteError::TokenRevoked) => {
                    error!("Telegram bot token revoked or invalid (401). Stopping polling permanently.");
                    running.store(false, Ordering::SeqCst);
                    break;
                }
                Err(e) => {
                    if !running.load(Ordering::SeqCst) {
                        break;
                    }
                    let jitter_ms =
                        (ruby_policy::UnifiedConfirmationManager::generate_secure_code_6_digits()
                            .parse::<u32>()
                            .unwrap_or(123)
                            % 500) as u64;
                    let sleep_dur = backoff + Duration::from_millis(jitter_ms);
                    warn!(
                        "Telegram getUpdates network error: {:?}; retrying in {:?}",
                        e, sleep_dur
                    );
                    tokio::time::sleep(sleep_dur).await;
                    backoff = std::cmp::min(backoff * 2, max_backoff);
                }
            }
        }

        // L4: Best-effort going offline announcement
        let offline_paired_id = self.config.lock().ok().and_then(|c| c.paired_user_id);
        if let Some(paired_id) = offline_paired_id {
            let _ = self
                .client
                .send_message(paired_id, "Ruby going offline (shutting down).")
                .await;
        }

        info!("Telegram long polling stopped cleanly.");
        Ok(())
    }

    async fn send_reply(&self, chat_id: i64, text: &str) -> Result<(), RemoteError> {
        self.send_redacted_reply(chat_id, text).await
    }

    async fn send_file(
        &self,
        chat_id: i64,
        filename: &str,
        data: &[u8],
        caption: Option<&str>,
    ) -> Result<(), RemoteError> {
        let cap_redacted = caption.map(|c| redact_sensitive_content(c, None));
        let lower = filename.to_ascii_lowercase();
        if (lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png"))
            && self
                .client
                .send_photo(chat_id, filename, data, cap_redacted.as_deref())
                .await
                .is_ok()
        {
            return Ok(());
        }
        self.client
            .send_document(chat_id, filename, data, cap_redacted.as_deref())
            .await?;
        Ok(())
    }

    async fn stop(&self) -> Result<(), RemoteError> {
        self.running.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    if max_bytes >= s.len() {
        return s.len();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}

#[cfg(test)]
mod utf8_boundary_tests {
    use super::floor_char_boundary;

    #[test]
    fn test_telegram_preview_floor_char_boundary_handles_multibyte_emoji() {
        // '✅' is 3 bytes; 334 * 3 = 1002 bytes, straddling byte 1000.
        let s = "✅".repeat(334);
        let cut = floor_char_boundary(&s, 1000);
        assert!(cut <= 1000 && s.is_char_boundary(cut));
        assert_eq!(&s[..cut], "✅".repeat(333));
    }
}
