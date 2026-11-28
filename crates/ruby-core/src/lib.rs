//! Ruby Agent Core Supervisor & Task Lifecycle State Machine.
//! Supports Dual Execution:
//! Mode A: Live Computer Use (Foreground screen driving + SendInput + kill switch).
//! Mode B: Background Task Supervisor (Sandboxed execution, zero cursor hijacking).
//! Enforces: GUI requests in background mode return `GUI_ISOLATION_REQUIRED`.
//! Task states are kept strictly separate from the Orb emotion enum.

pub mod action_hierarchy;
pub mod alarms;
pub mod api_skills;
pub mod briefing;
pub mod chat;
pub mod checkpoint;
pub mod crash_safety;
pub mod doctor;
pub mod logging;
pub mod memory_manager;
pub mod metrics;
pub mod mission;
pub mod persona;
pub mod progress;
pub mod provider_chain;
pub mod routines;
pub mod screen_awareness;
pub mod selected_text;
pub mod system_control;
pub mod task_router;
pub mod tasks;
pub mod tts;
pub mod voice_live;
pub mod watchers;

pub use action_hierarchy::{classify_goal_tier, ActionHierarchyResolver, ActionStep, ActionTier};
pub use checkpoint::{CheckpointManager, CheckpointRecord};
pub use mission::{
    create_mission_client, AgyClient, FallbackAgyClient, GeminiCliClient, MissionConfig,
    MissionStatus, MissionStepRecord, MissionSummary, MissionSupervisor, MockAgyClient,
    ProcessAgyClient,
};
pub use progress::{
    ProgressReader, ProgressSnapshot, ProgressStep, ProgressTracker, ProgressUpdater, StepEvent,
    StepStatus,
};
pub use task_router::{TaskClassification, TaskRouter};

pub use doctor::{DiagnosticItem, DiagnosticStatus, DoctorReport, RubyDoctor};
pub use logging::{LogEntry, RedactedJsonLogger};
pub use metrics::{MetricsCollector, SystemMetricsSnapshot};
pub use provider_chain::{
    build_provider_chain, build_provider_chain_from_env, GeminiProvider, ModelProvider,
    OpenAiCompatibleProvider, ProviderCapabilities, ProviderChain, ProviderChainChatClient,
    ProviderChainComputerUseClient, ProviderChainDictationClient,
};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Task execution failed: {0}")]
    Execution(String),
    #[error("GUI actions in background mode require isolation: GUI_ISOLATION_REQUIRED")]
    GuiIsolationRequired,
    #[error("Task was cancelled by user")]
    Cancelled,
    #[error("Task timed out")]
    Timeout,
}

/// Operational state of the assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum OperationalState {
    Idle,
    Listening,
    Transcribing,
    Thinking,
    Speaking,
    Acting,
    Error,
}

/// Emotional expressions returned by Gemini context analysis.
/// Kept separate from operational states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Emotion {
    Neutral,
    Happy,
    Excited,
    Sad,
    Empathetic,
    Curious,
    Surprised,
}

impl Emotion {
    /// Validates and applies a state transition from the current emotion to a next emotion.
    /// Keeps emotional continuity smooth while allowing responsive expression updates.
    pub fn transition_to(&self, next: Emotion) -> Emotion {
        match (*self, next) {
            (current, target) if current == target || target == Emotion::Neutral => target,
            (Emotion::Neutral, target) => target,
            (Emotion::Empathetic, Emotion::Sad) | (Emotion::Sad, Emotion::Empathetic) => next,
            (Emotion::Happy, Emotion::Excited) | (Emotion::Excited, Emotion::Happy) => next,
            (Emotion::Curious, Emotion::Happy)
            | (Emotion::Curious, Emotion::Excited)
            | (Emotion::Curious, Emotion::Empathetic) => next,
            (Emotion::Surprised, Emotion::Happy)
            | (Emotion::Surprised, Emotion::Excited)
            | (Emotion::Surprised, Emotion::Curious) => next,
            _ => next,
        }
    }

    pub fn is_distressed(&self) -> bool {
        matches!(self, Emotion::Sad | Emotion::Empathetic)
    }

    pub fn is_positive(&self) -> bool {
        matches!(self, Emotion::Happy | Emotion::Excited)
    }
}

/// Background Task Lifecycle States.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum TaskStatus {
    Created,
    Queued,
    Running,
    Verifying,
    NeedsInput,
    Completed,
    Failed,
    Cancelled,
    Timeout,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackgroundTask {
    #[ts(type = "string")]
    pub id: Uuid,
    pub goal: String,
    pub status: TaskStatus,
    #[ts(type = "string")]
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub output: Option<String>,
}

#[async_trait]
pub trait ExecutionBackend: Send + Sync {
    async fn execute_command(&self, cmd: &str, args: &[String]) -> Result<String, CoreError>;
    async fn write_file(&self, path: &str, contents: &[u8]) -> Result<(), CoreError>;
    async fn read_file(&self, path: &str) -> Result<Vec<u8>, CoreError>;
    async fn execute_browser_action(
        &self,
        action: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, CoreError> {
        let _ = (action, params);
        Err(CoreError::Execution(format!(
            "Browser action '{}' not supported on this backend",
            action
        )))
    }
    async fn request_gui_action(&self, _action: &str) -> Result<(), CoreError> {
        Err(CoreError::GuiIsolationRequired)
    }
    fn backend_name(&self) -> &'static str;
}

/// Mock backend for offline CI tests.
pub struct MockBackend;

#[async_trait]
impl ExecutionBackend for MockBackend {
    async fn execute_command(&self, _cmd: &str, _args: &[String]) -> Result<String, CoreError> {
        Ok("Mock command output".to_string())
    }

    async fn write_file(&self, _path: &str, _contents: &[u8]) -> Result<(), CoreError> {
        Ok(())
    }

    async fn read_file(&self, _path: &str) -> Result<Vec<u8>, CoreError> {
        Ok(b"Mock file contents".to_vec())
    }

    async fn execute_browser_action(
        &self,
        action: &str,
        _params: &serde_json::Value,
    ) -> Result<serde_json::Value, CoreError> {
        Ok(serde_json::json!({
            "status": "mock_success",
            "action": action,
            "title": "Mock Page Title",
            "content": "Mock browser content for offline testing"
        }))
    }

    fn backend_name(&self) -> &'static str {
        "MockBackend"
    }
}

/// Future Windows Sandbox execution backend.
/// Labeled UNVERIFIED-ON-DEVICE: enforces that real container isolation
/// is never claimed until verified on physical Windows 11 hardware with Windows Sandbox enabled.
#[derive(Default)]
pub struct WindowsSandboxBackend {
    pub enabled: bool,
}

impl WindowsSandboxBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ExecutionBackend for WindowsSandboxBackend {
    async fn execute_command(&self, _cmd: &str, _args: &[String]) -> Result<String, CoreError> {
        Err(CoreError::Execution(
            "WindowsSandboxBackend: Windows Sandbox feature is not enabled or provisioned (UNVERIFIED-ON-DEVICE)".to_string(),
        ))
    }

    async fn write_file(&self, _path: &str, _contents: &[u8]) -> Result<(), CoreError> {
        Err(CoreError::Execution(
            "WindowsSandboxBackend: Container filesystem not mapped (UNVERIFIED-ON-DEVICE)"
                .to_string(),
        ))
    }

    async fn read_file(&self, _path: &str) -> Result<Vec<u8>, CoreError> {
        Err(CoreError::Execution(
            "WindowsSandboxBackend: Container filesystem not mapped (UNVERIFIED-ON-DEVICE)"
                .to_string(),
        ))
    }

    fn backend_name(&self) -> &'static str {
        "WindowsSandboxBackend (UNVERIFIED-ON-DEVICE)"
    }
}

/// Future Hyper-V / MicroVM execution backend.
/// Labeled UNVERIFIED-ON-DEVICE: stubbed behind the common ExecutionBackend trait.
#[derive(Default)]
pub struct VMBackend {
    pub vm_id: Option<String>,
}

impl VMBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ExecutionBackend for VMBackend {
    async fn execute_command(&self, _cmd: &str, _args: &[String]) -> Result<String, CoreError> {
        Err(CoreError::Execution(
            "VMBackend: Virtual Machine isolation instance not provisioned (UNVERIFIED-ON-DEVICE)"
                .to_string(),
        ))
    }

    async fn write_file(&self, _path: &str, _contents: &[u8]) -> Result<(), CoreError> {
        Err(CoreError::Execution(
            "VMBackend: VM filesystem share not mounted (UNVERIFIED-ON-DEVICE)".to_string(),
        ))
    }

    async fn read_file(&self, _path: &str) -> Result<Vec<u8>, CoreError> {
        Err(CoreError::Execution(
            "VMBackend: VM filesystem share not mounted (UNVERIFIED-ON-DEVICE)".to_string(),
        ))
    }

    fn backend_name(&self) -> &'static str {
        "VMBackend (UNVERIFIED-ON-DEVICE)"
    }
}

/// The Orb's complete visual state packet crossing the IPC boundary.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OrbVisualState {
    pub operational: OperationalState,
    pub emotion: Emotion,
    pub thinking_spin_active: bool,
    pub speaking_active: bool,
    /// Emotion ease-out progress after `Speaking` ends:
    /// `0.0` during active expression, `0.0..1.0` while easing to `Neutral` over 700ms.
    #[serde(default)]
    pub ease_progress: f32,
}

impl Default for OrbVisualState {
    fn default() -> Self {
        Self {
            operational: OperationalState::Idle,
            emotion: Emotion::Neutral,
            thinking_spin_active: false,
            speaking_active: false,
            ease_progress: 0.0,
        }
    }
}

impl OrbVisualState {
    /// Port of Python `LiquidBlob.uses_black_core`:
    /// Only Idle, Listening, and Speaking operational states use the dark face core.
    /// Sad and all emotional expressions do NOT use the black core.
    pub fn uses_black_core(&self) -> bool {
        match self.operational {
            OperationalState::Idle | OperationalState::Listening | OperationalState::Speaking => {
                // If an emotional expression is actively overriding, black core is turned off
                matches!(self.emotion, Emotion::Neutral)
            }
            OperationalState::Transcribing
            | OperationalState::Thinking
            | OperationalState::Error
            | OperationalState::Acting => false,
        }
    }
}

/// Minimum `Speaking` hold duration in milliseconds (1.8s).
pub const ORB_MIN_SPEAKING_HOLD_MS: u64 = 1_800;
/// Maximum `Speaking` hold duration in milliseconds (14.0s).
pub const ORB_MAX_SPEAKING_HOLD_MS: u64 = 14_000;
/// Emotion ease-out duration to `Neutral` in milliseconds (~700ms).
pub const ORB_EMOTION_EASE_MS: u64 = 700;
/// Error state auto-clear duration to `Idle / Neutral` in milliseconds (4.0s).
pub const ORB_ERROR_CLEAR_MS: u64 = 4_000;
/// Watchdog timeout: no state other than Idle/Listening may persist > 30s without an event.
pub const ORB_WATCHDOG_MS: u64 = 30_000;

/// Computes the `Speaking` hold duration in ms for a reply of `reply_chars` characters:
/// `max(1.8s, min(14s, chars / 14.0))`.
pub fn compute_speaking_hold_ms(reply_chars: usize) -> u64 {
    let ms = ((reply_chars as f64 / 14.0) * 1000.0).round() as u64;
    ms.clamp(ORB_MIN_SPEAKING_HOLD_MS, ORB_MAX_SPEAKING_HOLD_MS)
}

/// Single explicit backend state machine for the Orb (A5).
/// Tracks active request IDs so overlapping requests and late events after idle
/// never corrupt the visible state. Every transition is logged via `tracing`.
#[derive(Debug, Clone)]
pub struct OrbStateMachine {
    state: OrbVisualState,
    next_req_id: u64,
    active_req_id: Option<u64>,
    last_completed_req_id: Option<u64>,
    speaking_started_ms: Option<u64>,
    speaking_min_hold_ms: u64,
    tts_playing: bool,
    tts_finished: bool,
    easing_started_ms: Option<u64>,
    easing_from_emotion: Emotion,
    state_timer_origin_ms: Option<u64>,
    start_instant: std::time::Instant,
}

impl Default for OrbStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl OrbStateMachine {
    pub fn new() -> Self {
        Self {
            state: OrbVisualState::default(),
            next_req_id: 1,
            active_req_id: None,
            last_completed_req_id: None,
            speaking_started_ms: None,
            speaking_min_hold_ms: 0,
            tts_playing: false,
            tts_finished: true,
            easing_started_ms: None,
            easing_from_emotion: Emotion::Neutral,
            state_timer_origin_ms: None,
            start_instant: std::time::Instant::now(),
        }
    }

    pub fn monotonic_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    fn default_now_ms(&self) -> u64 {
        self.monotonic_ms()
    }

    pub fn current(&self) -> OrbVisualState {
        self.state
    }

    pub fn ease_progress(&self) -> f32 {
        self.state.ease_progress
    }

    pub fn active_request_id(&self) -> Option<u64> {
        self.active_req_id
    }

    fn clear_speaking_and_easing(&mut self) {
        self.speaking_started_ms = None;
        self.speaking_min_hold_ms = 0;
        self.tts_playing = false;
        self.tts_finished = true;
        self.easing_started_ms = None;
        self.easing_from_emotion = Emotion::Neutral;
    }

    #[allow(clippy::too_many_arguments)]
    fn transition_at(
        &mut self,
        op: OperationalState,
        emotion: Emotion,
        thinking_spin: bool,
        speaking: bool,
        ease_progress: f32,
        reason: &str,
        req_id: Option<u64>,
        explicit_now_ms: Option<u64>,
    ) -> OrbVisualState {
        let from = self.state.operational;
        self.state = OrbVisualState {
            operational: op,
            emotion,
            thinking_spin_active: thinking_spin,
            speaking_active: speaking,
            ease_progress,
        };
        self.state_timer_origin_ms = explicit_now_ms;
        tracing::info!(
            from = ?from,
            to = ?op,
            emotion = ?emotion,
            thinking_spin,
            speaking,
            ease_progress,
            req_id = ?req_id,
            reason,
            "orb_state_transition"
        );
        self.state
    }

    #[allow(clippy::too_many_arguments)]
    fn transition(
        &mut self,
        op: OperationalState,
        emotion: Emotion,
        thinking_spin: bool,
        speaking: bool,
        ease_progress: f32,
        reason: &str,
        req_id: Option<u64>,
    ) -> OrbVisualState {
        self.transition_at(
            op,
            emotion,
            thinking_spin,
            speaking,
            ease_progress,
            reason,
            req_id,
            None,
        )
    }

    /// Starts a new request at an explicit clock timestamp `now_ms`.
    pub fn begin_request_at(&mut self, now_ms: u64) -> u64 {
        let req_id = self.next_req_id;
        self.next_req_id += 1;
        self.active_req_id = Some(req_id);
        self.clear_speaking_and_easing();
        self.transition_at(
            OperationalState::Thinking,
            Emotion::Neutral,
            true,
            false,
            0.0,
            "request_started",
            Some(req_id),
            Some(now_ms),
        );
        req_id
    }

    /// Starts a new LLM/thinking request and returns its unique `req_id`.
    /// Interrupts any active `Speaking` or emotion easing immediately and enters
    /// `Thinking` with `thinking_spin_active = true`.
    pub fn begin_request(&mut self) -> u64 {
        let req_id = self.next_req_id;
        self.next_req_id += 1;
        self.active_req_id = Some(req_id);
        self.clear_speaking_and_easing();
        self.transition(
            OperationalState::Thinking,
            Emotion::Neutral,
            true,
            false,
            0.0,
            "request_started",
            Some(req_id),
        );
        req_id
    }

    /// Completes an active request using an explicit monotonic timestamp (`now_ms`),
    /// `reply_chars`, and `tts_playing`.
    /// ALWAYS enters `Speaking` with the reply's emotion, even when `tts_playing == false`.
    /// Returns `None` if `req_id` is stale/late.
    pub fn complete_request_at(
        &mut self,
        req_id: u64,
        emotion: Emotion,
        reply_chars: usize,
        tts_playing: bool,
        now_ms: u64,
    ) -> Option<OrbVisualState> {
        if self.active_req_id != Some(req_id) {
            tracing::debug!(
                req_id,
                active = ?self.active_req_id,
                "orb_state_ignored_stale_complete"
            );
            return None;
        }
        self.active_req_id = None;
        self.last_completed_req_id = Some(req_id);
        self.speaking_started_ms = Some(now_ms);
        self.speaking_min_hold_ms = compute_speaking_hold_ms(reply_chars);
        self.tts_playing = tts_playing;
        self.tts_finished = !tts_playing;
        self.easing_started_ms = None;
        self.easing_from_emotion = emotion;

        Some(self.transition_at(
            OperationalState::Speaking,
            emotion,
            false,
            true,
            0.0,
            "request_completed",
            Some(req_id),
            Some(now_ms),
        ))
    }

    /// Completes an active request. ALWAYS enters `Speaking` with the reply's emotion,
    /// even when `will_speak == false` (TTS off or fails).
    /// Returns `None` if `req_id` is stale/late.
    pub fn complete_request(
        &mut self,
        req_id: u64,
        emotion: Emotion,
        will_speak: bool,
    ) -> Option<OrbVisualState> {
        let now_ms = self.default_now_ms();
        self.complete_request_at(req_id, emotion, 0, will_speak, now_ms)
    }

    /// Marks an active request as failed (`Error`) at `now_ms`. Ignores stale `req_id`.
    pub fn fail_request_at(&mut self, req_id: u64, now_ms: u64) -> Option<OrbVisualState> {
        if self.active_req_id != Some(req_id) {
            tracing::debug!(
                req_id,
                active = ?self.active_req_id,
                "orb_state_ignored_stale_error"
            );
            return None;
        }
        self.active_req_id = None;
        self.clear_speaking_and_easing();
        Some(self.transition_at(
            OperationalState::Error,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "request_failed",
            Some(req_id),
            Some(now_ms),
        ))
    }

    /// Marks an active request as failed (`Error`). Ignores stale `req_id`.
    pub fn fail_request(&mut self, req_id: u64) -> Option<OrbVisualState> {
        let now_ms = self.default_now_ms();
        self.fail_request_at(req_id, now_ms)
    }

    /// Cancels an active request (or any active request / speaking / easing if `req_id` is `None`).
    /// Returns `None` if a specific `req_id` is provided that is no longer active.
    pub fn cancel_request(&mut self, req_id: Option<u64>) -> Option<OrbVisualState> {
        if let Some(id) = req_id {
            if self.active_req_id != Some(id) {
                tracing::debug!(
                    req_id = id,
                    active = ?self.active_req_id,
                    "orb_state_ignored_stale_cancel"
                );
                return None;
            }
        }
        let cancelled_id = self.active_req_id.take();
        self.clear_speaking_and_easing();
        Some(self.transition(
            OperationalState::Idle,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "request_cancelled",
            cancelled_id,
        ))
    }

    /// Interrupts any active request, `Speaking` hold, or emotion easing immediately (e.g. `Esc` or new input).
    pub fn cancel_or_interrupt(&mut self) -> OrbVisualState {
        let cancelled_id = self.active_req_id.take();
        self.clear_speaking_and_easing();
        self.transition(
            OperationalState::Idle,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "interrupted",
            cancelled_id,
        )
    }

    /// Notifies the state machine that TTS playback has ended at `now_ms`.
    /// If the minimum `Speaking` hold (`max(1.8s, min(14s, chars / 14.0))`) has already elapsed,
    /// transitions out of `Speaking` (starting the ~700ms emotion ease-out if non-Neutral).
    /// Otherwise keeps `Speaking` until `tick(now_ms)` reaches the minimum hold.
    pub fn finish_speaking_at(
        &mut self,
        req_id: Option<u64>,
        now_ms: u64,
    ) -> Option<OrbVisualState> {
        if self.active_req_id.is_some() {
            return None;
        }
        if let Some(id) = req_id {
            if self.last_completed_req_id != Some(id)
                || self.state.operational != OperationalState::Speaking
            {
                return None;
            }
        }
        if self.state.operational != OperationalState::Speaking {
            return None;
        }
        self.tts_playing = false;
        self.tts_finished = true;

        let started = self.speaking_started_ms.unwrap_or(now_ms);
        if now_ms.saturating_sub(started) >= self.speaking_min_hold_ms {
            Some(self.end_speaking_hold(now_ms, req_id))
        } else {
            None
        }
    }

    /// Transitions from `Speaking` back to `Idle` (or emotion ease-out) once TTS playback finishes,
    /// respecting the minimum `Speaking` hold duration.
    pub fn finish_speaking(&mut self, req_id: Option<u64>) -> Option<OrbVisualState> {
        let now_ms = self.default_now_ms();
        self.finish_speaking_at(req_id, now_ms)
    }

    fn end_speaking_hold(&mut self, now_ms: u64, req_id: Option<u64>) -> OrbVisualState {
        self.speaking_started_ms = None;
        self.tts_playing = false;
        self.tts_finished = true;
        if self.state.emotion == Emotion::Neutral {
            self.easing_started_ms = None;
            self.easing_from_emotion = Emotion::Neutral;
            self.transition(
                OperationalState::Idle,
                Emotion::Neutral,
                false,
                false,
                0.0,
                "speaking_finished",
                req_id,
            )
        } else {
            self.easing_started_ms = Some(now_ms);
            self.easing_from_emotion = self.state.emotion;
            self.transition(
                OperationalState::Idle,
                self.easing_from_emotion,
                false,
                false,
                0.0,
                "speaking_finished_easing_emotion",
                req_id,
            )
        }
    }

    /// Advances time-driven `Speaking` hold, ~700ms emotion ease-out, 4s `Error` auto-clear,
    /// and 30s state watchdog using an injected monotonic clock (`now_ms`).
    /// Returns `Some(OrbVisualState)` whenever the visual state changes.
    pub fn tick(&mut self, now_ms: u64) -> Option<OrbVisualState> {
        let origin_ms = *self.state_timer_origin_ms.get_or_insert(now_ms);
        let state_elapsed = now_ms.saturating_sub(origin_ms);

        // 1. Error auto-clears to Idle/Neutral after 4s.
        if self.state.operational == OperationalState::Error {
            if state_elapsed >= ORB_ERROR_CLEAR_MS {
                self.active_req_id = None;
                self.clear_speaking_and_easing();
                return Some(self.transition_at(
                    OperationalState::Idle,
                    Emotion::Neutral,
                    false,
                    false,
                    0.0,
                    "error_auto_cleared_4s",
                    None,
                    Some(now_ms),
                ));
            }
            return None;
        }

        // 2. Watchdog: no state other than Idle or Listening may last >30s without a new event.
        if !matches!(
            self.state.operational,
            OperationalState::Idle | OperationalState::Listening
        ) && state_elapsed >= ORB_WATCHDOG_MS
        {
            self.active_req_id = None;
            self.clear_speaking_and_easing();
            return Some(self.transition_at(
                OperationalState::Idle,
                Emotion::Neutral,
                false,
                false,
                0.0,
                "watchdog_30s_timeout",
                self.last_completed_req_id,
                Some(now_ms),
            ));
        }

        if self.active_req_id.is_some() {
            return None;
        }

        if self.state.operational == OperationalState::Speaking {
            if self.tts_playing && !self.tts_finished {
                return None;
            }
            let started = self.speaking_started_ms.unwrap_or(now_ms);
            if now_ms.saturating_sub(started) >= self.speaking_min_hold_ms {
                let req_id = self.last_completed_req_id;
                return Some(self.end_speaking_hold(now_ms, req_id));
            }
            return None;
        }

        if let Some(ease_start) = self.easing_started_ms {
            let elapsed = now_ms.saturating_sub(ease_start);
            if elapsed >= ORB_EMOTION_EASE_MS {
                self.easing_started_ms = None;
                self.easing_from_emotion = Emotion::Neutral;
                return Some(self.transition_at(
                    OperationalState::Idle,
                    Emotion::Neutral,
                    false,
                    false,
                    0.0,
                    "emotion_ease_complete",
                    self.last_completed_req_id,
                    Some(now_ms),
                ));
            }
            let progress = (elapsed as f32) / (ORB_EMOTION_EASE_MS as f32);
            if (progress - self.state.ease_progress).abs() > f32::EPSILON {
                self.state.ease_progress = progress;
                return Some(self.state);
            }
        } else if self.state.operational == OperationalState::Idle
            && self.state.emotion != Emotion::Neutral
            && state_elapsed >= ORB_ERROR_CLEAR_MS
        {
            // Safety net: Idle with a stray non-Neutral emotion without ease timer clears cleanly.
            return Some(self.transition_at(
                OperationalState::Idle,
                Emotion::Neutral,
                false,
                false,
                0.0,
                "stray_emotion_cleared",
                None,
                Some(now_ms),
            ));
        }

        None
    }

    pub fn set_listening(&mut self) -> OrbVisualState {
        self.clear_speaking_and_easing();
        self.transition(
            OperationalState::Listening,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "listening",
            None,
        )
    }

    pub fn set_transcribing(&mut self) -> OrbVisualState {
        self.clear_speaking_and_easing();
        self.transition(
            OperationalState::Transcribing,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "transcribing",
            None,
        )
    }

    pub fn set_idle(&mut self) -> OrbVisualState {
        self.active_req_id = None;
        self.clear_speaking_and_easing();
        self.transition(
            OperationalState::Idle,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "idle",
            None,
        )
    }

    pub fn set_acting(&mut self) -> OrbVisualState {
        self.clear_speaking_and_easing();
        self.transition(
            OperationalState::Acting,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "acting",
            None,
        )
    }

    pub fn set_error(&mut self) -> OrbVisualState {
        self.active_req_id = None;
        self.clear_speaking_and_easing();
        self.transition(
            OperationalState::Error,
            Emotion::Neutral,
            false,
            false,
            0.0,
            "error",
            None,
        )
    }

    pub fn force_preview(
        &mut self,
        operational: OperationalState,
        emotion: Emotion,
        thinking_spin: Option<bool>,
        speaking_active: Option<bool>,
    ) -> OrbVisualState {
        self.clear_speaking_and_easing();
        let spin = thinking_spin.unwrap_or(operational == OperationalState::Thinking);
        let speak = speaking_active.unwrap_or(operational == OperationalState::Speaking);
        self.transition(
            operational,
            emotion,
            spin,
            speak,
            0.0,
            "preview_or_override",
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sad_mood_has_no_black_core() {
        let state = OrbVisualState {
            operational: OperationalState::Idle,
            emotion: Emotion::Sad,
            ..Default::default()
        };
        assert!(!state.uses_black_core(), "Sad mood must NOT use black core");
    }

    #[test]
    fn test_neutral_listening_and_speaking_keep_approved_core() {
        let idle = OrbVisualState {
            operational: OperationalState::Idle,
            emotion: Emotion::Neutral,
            ..Default::default()
        };
        assert!(idle.uses_black_core());

        let listening = OrbVisualState {
            operational: OperationalState::Listening,
            emotion: Emotion::Neutral,
            ..Default::default()
        };
        assert!(listening.uses_black_core());

        let speaking = OrbVisualState {
            operational: OperationalState::Speaking,
            emotion: Emotion::Neutral,
            ..Default::default()
        };
        assert!(speaking.uses_black_core());
    }

    #[test]
    fn test_emotional_expressions_do_not_use_black_core() {
        for emotion in [
            Emotion::Happy,
            Emotion::Excited,
            Emotion::Empathetic,
            Emotion::Curious,
            Emotion::Surprised,
        ] {
            let state = OrbVisualState {
                operational: OperationalState::Speaking,
                emotion,
                ..Default::default()
            };
            assert!(
                !state.uses_black_core(),
                "{:?} must NOT use black core",
                emotion
            );
        }
    }

    // ─── A5: OrbStateMachine tests ────────────────────────────────────────────

    #[test]
    fn test_orb_sm_request_starts_then_thinking() {
        let mut sm = OrbStateMachine::new();
        assert_eq!(sm.current().operational, OperationalState::Idle);
        let req_id = sm.begin_request();
        assert_eq!(req_id, 1);
        assert_eq!(sm.current().operational, OperationalState::Thinking);
        assert!(sm.current().thinking_spin_active);
        assert!(!sm.current().speaking_active);
    }

    #[test]
    fn test_orb_sm_fast_response() {
        let mut sm = OrbStateMachine::new();
        let req_id = sm.begin_request();
        assert_eq!(sm.current().operational, OperationalState::Thinking);

        let next = sm
            .complete_request_at(req_id, Emotion::Happy, 10, true, 1_000)
            .unwrap();
        assert_eq!(next.operational, OperationalState::Speaking);
        assert_eq!(next.emotion, Emotion::Happy);
        assert!(!next.thinking_spin_active);
        assert!(next.speaking_active);

        // TTS ends at 2_800ms (after 1.8s min hold) -> transitions to Idle easing Happy -> Neutral
        let idle = sm.finish_speaking_at(Some(req_id), 2_800).unwrap();
        assert_eq!(idle.operational, OperationalState::Idle);
        assert!(!idle.speaking_active);
        assert_eq!(idle.emotion, Emotion::Happy);
    }

    #[test]
    fn test_orb_sm_error() {
        let mut sm = OrbStateMachine::new();
        let req_id = sm.begin_request();
        let err = sm.fail_request(req_id).unwrap();
        assert_eq!(err.operational, OperationalState::Error);
        assert!(!err.thinking_spin_active);
        assert_eq!(sm.active_request_id(), None);
    }

    #[test]
    fn test_orb_sm_cancel() {
        let mut sm = OrbStateMachine::new();
        let req_id = sm.begin_request();
        let cancelled = sm.cancel_request(Some(req_id)).unwrap();
        assert_eq!(cancelled.operational, OperationalState::Idle);
        assert!(!cancelled.thinking_spin_active);
        assert_eq!(sm.active_request_id(), None);
    }

    #[test]
    fn test_orb_sm_two_overlapping_requests() {
        let mut sm = OrbStateMachine::new();
        let req1 = sm.begin_request();
        let req2 = sm.begin_request();
        assert_ne!(req1, req2);
        assert_eq!(sm.active_request_id(), Some(req2));

        // Stale completion of req1 must be ignored; orb stays Thinking
        assert!(sm.complete_request(req1, Emotion::Neutral, false).is_none());
        assert_eq!(sm.current().operational, OperationalState::Thinking);
        assert!(sm.current().thinking_spin_active);

        // Completion of req2 ALWAYS enters Speaking even when will_speak=false
        let done = sm.complete_request(req2, Emotion::Curious, false).unwrap();
        assert_eq!(done.operational, OperationalState::Speaking);
        assert_eq!(done.emotion, Emotion::Curious);
        assert!(!done.thinking_spin_active);
        assert!(done.speaking_active);
    }

    #[test]
    fn test_orb_sm_late_event_after_idle_is_ignored() {
        let mut sm = OrbStateMachine::new();
        let req1 = sm.begin_request();
        sm.cancel_request(Some(req1)).unwrap();
        assert_eq!(sm.current().operational, OperationalState::Idle);

        // Late completion, late error, and late finish_speaking must all be ignored
        assert!(sm.complete_request(req1, Emotion::Happy, true).is_none());
        assert!(sm.fail_request(req1).is_none());
        assert!(sm.finish_speaking(Some(req1)).is_none());
        assert_eq!(sm.current().operational, OperationalState::Idle);
    }

    #[test]
    fn test_orb_sm_will_speak_false_holds_speaking_at_least_1800ms() {
        let mut sm = OrbStateMachine::new();
        let req = sm.begin_request();

        let s = sm
            .complete_request_at(req, Emotion::Happy, 5, false, 10_000)
            .unwrap();
        assert_eq!(s.operational, OperationalState::Speaking);
        assert_eq!(s.emotion, Emotion::Happy);
        assert!(s.speaking_active);

        // Before 1800ms: still Speaking
        assert!(sm.tick(11_000).is_none());
        assert!(sm.tick(11_799).is_none());
        assert_eq!(sm.current().operational, OperationalState::Speaking);

        // At 1800ms: Speaking hold ends, enters Idle and starts 700ms ease-out
        let eased_start = sm.tick(11_800).unwrap();
        assert_eq!(eased_start.operational, OperationalState::Idle);
        assert!(!eased_start.speaking_active);
        assert_eq!(eased_start.emotion, Emotion::Happy);
        assert_eq!(eased_start.ease_progress, 0.0);
    }

    #[test]
    fn test_orb_sm_hold_duration_scales_with_reply_length() {
        // 5 chars -> clamped to 1800ms
        assert_eq!(compute_speaking_hold_ms(5), 1_800);
        // 70 chars -> 70 / 14 = 5.0s -> 5000ms
        assert_eq!(compute_speaking_hold_ms(70), 5_000);
        // 500 chars -> clamped to 14000ms
        assert_eq!(compute_speaking_hold_ms(500), 14_000);

        let mut sm = OrbStateMachine::new();
        let req = sm.begin_request();
        sm.complete_request_at(req, Emotion::Curious, 70, false, 1_000)
            .unwrap();

        // Still speaking at 5999ms (4999ms elapsed < 5000ms)
        assert!(sm.tick(5_999).is_none());
        assert_eq!(sm.current().operational, OperationalState::Speaking);

        // Ends at 6000ms (5000ms elapsed)
        let ended = sm.tick(6_000).unwrap();
        assert_eq!(ended.operational, OperationalState::Idle);
        assert_eq!(ended.emotion, Emotion::Curious);
    }

    #[test]
    fn test_orb_sm_tts_playing_extends_beyond_min_hold() {
        let mut sm = OrbStateMachine::new();
        let req = sm.begin_request();
        sm.complete_request_at(req, Emotion::Excited, 10, true, 1_000)
            .unwrap();

        // Past 1800ms, TTS is still playing -> stays Speaking
        assert!(sm.tick(4_000).is_none());
        assert_eq!(sm.current().operational, OperationalState::Speaking);

        // TTS ends at 5_500ms -> ends Speaking immediately since min_hold already elapsed
        let ended = sm.finish_speaking_at(Some(req), 5_500).unwrap();
        assert_eq!(ended.operational, OperationalState::Idle);
        assert_eq!(ended.emotion, Emotion::Excited);
    }

    #[test]
    fn test_orb_sm_tts_ending_early_still_respects_min_hold() {
        let mut sm = OrbStateMachine::new();
        let req = sm.begin_request();
        sm.complete_request_at(req, Emotion::Empathetic, 14, true, 1_000)
            .unwrap();

        // TTS ends at 1_500ms (only 500ms elapsed < 1800ms) -> stays Speaking
        assert!(sm.finish_speaking_at(Some(req), 1_500).is_none());
        assert_eq!(sm.current().operational, OperationalState::Speaking);

        // Tick at 2_800ms (1800ms elapsed) -> ends Speaking
        let ended = sm.tick(2_800).unwrap();
        assert_eq!(ended.operational, OperationalState::Idle);
        assert_eq!(ended.emotion, Emotion::Empathetic);
    }

    #[test]
    fn test_orb_sm_emotion_eases_out_over_700ms() {
        let mut sm = OrbStateMachine::new();
        let req = sm.begin_request();
        sm.complete_request_at(req, Emotion::Surprised, 5, false, 1_000)
            .unwrap();

        // Hold ends at 2_800ms
        let ease0 = sm.tick(2_800).unwrap();
        assert_eq!(ease0.operational, OperationalState::Idle);
        assert_eq!(ease0.emotion, Emotion::Surprised);
        assert_eq!(ease0.ease_progress, 0.0);

        // Halfway through 700ms ease (2_800 + 350 = 3_150)
        let ease_mid = sm.tick(3_150).unwrap();
        assert_eq!(ease_mid.operational, OperationalState::Idle);
        assert_eq!(ease_mid.emotion, Emotion::Surprised);
        assert!((ease_mid.ease_progress - 0.5).abs() < 0.01);

        // Complete at 2_800 + 700 = 3_500ms -> Neutral
        let settled = sm.tick(3_500).unwrap();
        assert_eq!(settled.operational, OperationalState::Idle);
        assert_eq!(settled.emotion, Emotion::Neutral);
        assert_eq!(settled.ease_progress, 0.0);
    }

    #[test]
    fn test_orb_sm_interrupt_during_speaking_and_easing_is_immediate() {
        let mut sm = OrbStateMachine::new();
        let req1 = sm.begin_request();
        sm.complete_request_at(req1, Emotion::Happy, 70, false, 1_000)
            .unwrap();
        assert_eq!(sm.current().operational, OperationalState::Speaking);

        // Esc / cancel_or_interrupt interrupts Speaking immediately
        let interrupted = sm.cancel_or_interrupt();
        assert_eq!(interrupted.operational, OperationalState::Idle);
        assert_eq!(interrupted.emotion, Emotion::Neutral);
        assert!(!interrupted.speaking_active);
        assert_eq!(interrupted.ease_progress, 0.0);

        // Start another request, let it enter easing, then interrupt with begin_request
        let req2 = sm.begin_request();
        sm.complete_request_at(req2, Emotion::Sad, 5, false, 2_000)
            .unwrap();
        sm.tick(3_800).unwrap(); // now Idle + easing Sad
        assert_eq!(sm.current().emotion, Emotion::Sad);

        let req3 = sm.begin_request();
        assert_ne!(req2, req3);
        assert_eq!(sm.current().operational, OperationalState::Thinking);
        assert_eq!(sm.current().emotion, Emotion::Neutral);
        assert!(sm.current().thinking_spin_active);
        assert!(!sm.current().speaking_active);
    }

    #[test]
    fn test_orb_sm_error_clears_after_4s_and_watchdog_clears_after_30s() {
        let mut sm = OrbStateMachine::new();
        let req = sm.begin_request_at(1_000);
        sm.fail_request_at(req, 2_000).unwrap();
        assert_eq!(sm.current().operational, OperationalState::Error);

        // Before 4s elapsed (< 6_000ms) -> stays Error
        assert!(sm.tick(5_999).is_none());
        assert_eq!(sm.current().operational, OperationalState::Error);

        // At 4s elapsed (6_000ms) -> auto-clears to Idle/Neutral
        let cleared = sm.tick(6_000).unwrap();
        assert_eq!(cleared.operational, OperationalState::Idle);
        assert_eq!(cleared.emotion, Emotion::Neutral);

        // 30s watchdog on stuck Thinking
        let req2 = sm.begin_request_at(10_000);
        assert_eq!(sm.current().operational, OperationalState::Thinking);
        assert!(sm.tick(39_999).is_none());
        let wd = sm.tick(40_000).unwrap();
        assert_eq!(wd.operational, OperationalState::Idle);
        assert_eq!(wd.emotion, Emotion::Neutral);
        // Old request is now stale and ignored
        assert!(sm
            .complete_request_at(req2, Emotion::Happy, 20, true, 40_100)
            .is_none());

        // 30s watchdog also stops stuck TTS Speaking
        let req3 = sm.begin_request_at(50_000);
        sm.complete_request_at(req3, Emotion::Happy, 20, true, 51_000)
            .unwrap();
        assert!(sm.tick(80_999).is_none());
        let wd_speak = sm.tick(81_000).unwrap();
        assert_eq!(wd_speak.operational, OperationalState::Idle);
        assert_eq!(wd_speak.emotion, Emotion::Neutral);
    }

    #[test]
    fn test_orb_sm_two_overlapping_requests_and_happy_tts_lifecycle() {
        let mut sm = OrbStateMachine::new();
        let req1 = sm.begin_request_at(1_000);
        let req2 = sm.begin_request_at(1_200);
        assert_ne!(req1, req2);

        // Stale req1 completion and TTS end are ignored
        assert!(sm
            .complete_request_at(req1, Emotion::Sad, 10, true, 1_300)
            .is_none());
        assert!(sm.finish_speaking_at(Some(req1), 2_000).is_none());
        assert_eq!(sm.current().operational, OperationalState::Thinking);

        // req2 completes with Happy and real TTS -> Speaking -> finish_speaking -> 700ms ease -> Idle/Neutral
        let sp = sm
            .complete_request_at(req2, Emotion::Happy, 14, true, 1_500)
            .unwrap();
        assert_eq!(sp.operational, OperationalState::Speaking);
        assert_eq!(sp.emotion, Emotion::Happy);

        // TTS ends at 4_000ms (after 1_800ms min hold)
        let easing = sm.finish_speaking_at(Some(req2), 4_000).unwrap();
        assert_eq!(easing.operational, OperationalState::Idle);
        assert_eq!(easing.emotion, Emotion::Happy);

        let settled = sm.tick(4_700).unwrap();
        assert_eq!(settled.operational, OperationalState::Idle);
        assert_eq!(settled.emotion, Emotion::Neutral);

        // Cancel returns immediately to Idle/Neutral
        let _req3 = sm.begin_request_at(5_000);
        let cancelled = sm.cancel_or_interrupt();
        assert_eq!(cancelled.operational, OperationalState::Idle);
        assert_eq!(cancelled.emotion, Emotion::Neutral);
    }
}
