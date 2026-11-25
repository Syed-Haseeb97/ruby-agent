//! Ruby Agent Core Supervisor & Task Lifecycle State Machine.
//! Supports Dual Execution:
//! Mode A: Live Computer Use (Foreground screen driving + SendInput + kill switch).
//! Mode B: Background Task Supervisor (Sandboxed execution, zero cursor hijacking).
//! Enforces: GUI requests in background mode return `GUI_ISOLATION_REQUIRED`.
//! Task states are kept strictly separate from the Orb emotion enum.

pub mod action_hierarchy;
pub mod alarms;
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OrbVisualState {
    pub operational: OperationalState,
    pub emotion: Emotion,
    pub thinking_spin_active: bool,
    pub speaking_active: bool,
}

impl Default for OrbVisualState {
    fn default() -> Self {
        Self {
            operational: OperationalState::Idle,
            emotion: Emotion::Neutral,
            thinking_spin_active: false,
            speaking_active: false,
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

/// Single explicit backend state machine for the Orb (A5).
/// Tracks active request IDs so overlapping requests and late events after idle
/// never corrupt the visible state. Every transition is logged via `tracing`.
#[derive(Debug, Clone)]
pub struct OrbStateMachine {
    state: OrbVisualState,
    next_req_id: u64,
    active_req_id: Option<u64>,
    last_completed_req_id: Option<u64>,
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
        }
    }

    pub fn current(&self) -> OrbVisualState {
        self.state
    }

    pub fn active_request_id(&self) -> Option<u64> {
        self.active_req_id
    }

    fn transition(
        &mut self,
        op: OperationalState,
        emotion: Emotion,
        thinking_spin: bool,
        speaking: bool,
        reason: &str,
        req_id: Option<u64>,
    ) -> OrbVisualState {
        let from = self.state.operational;
        self.state = OrbVisualState {
            operational: op,
            emotion,
            thinking_spin_active: thinking_spin,
            speaking_active: speaking,
        };
        tracing::info!(
            from = ?from,
            to = ?op,
            emotion = ?emotion,
            thinking_spin,
            speaking,
            req_id = ?req_id,
            reason,
            "orb_state_transition"
        );
        self.state
    }

    /// Starts a new LLM/thinking request and returns its unique `req_id`.
    /// Immediately enters `Thinking` with `thinking_spin_active = true`.
    pub fn begin_request(&mut self) -> u64 {
        let req_id = self.next_req_id;
        self.next_req_id += 1;
        self.active_req_id = Some(req_id);
        self.transition(
            OperationalState::Thinking,
            Emotion::Neutral,
            true,
            false,
            "request_started",
            Some(req_id),
        );
        req_id
    }

    /// Completes an active request. Returns `None` if `req_id` is stale/late
    /// (e.g. a newer request is active or the machine is already idle).
    pub fn complete_request(
        &mut self,
        req_id: u64,
        emotion: Emotion,
        will_speak: bool,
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
        let next_op = if will_speak {
            OperationalState::Speaking
        } else {
            OperationalState::Idle
        };
        Some(self.transition(
            next_op,
            emotion,
            false,
            will_speak,
            "request_completed",
            Some(req_id),
        ))
    }

    /// Marks an active request as failed (`Error`). Ignores stale `req_id`.
    pub fn fail_request(&mut self, req_id: u64) -> Option<OrbVisualState> {
        if self.active_req_id != Some(req_id) {
            tracing::debug!(
                req_id,
                active = ?self.active_req_id,
                "orb_state_ignored_stale_error"
            );
            return None;
        }
        self.active_req_id = None;
        Some(self.transition(
            OperationalState::Error,
            Emotion::Neutral,
            false,
            false,
            "request_failed",
            Some(req_id),
        ))
    }

    /// Cancels an active request (or any active request if `req_id` is `None`).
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
        Some(self.transition(
            OperationalState::Idle,
            Emotion::Neutral,
            false,
            false,
            "request_cancelled",
            cancelled_id,
        ))
    }

    /// Transitions from `Speaking` back to `Idle` once TTS playback finishes.
    /// Ignored if a new request has already started or if `req_id` doesn't match.
    pub fn finish_speaking(&mut self, req_id: Option<u64>) -> Option<OrbVisualState> {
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
        Some(self.transition(
            OperationalState::Idle,
            Emotion::Neutral,
            false,
            false,
            "speaking_finished",
            req_id,
        ))
    }

    pub fn set_listening(&mut self) -> OrbVisualState {
        self.transition(
            OperationalState::Listening,
            Emotion::Neutral,
            false,
            false,
            "listening",
            None,
        )
    }

    pub fn set_transcribing(&mut self) -> OrbVisualState {
        self.transition(
            OperationalState::Transcribing,
            Emotion::Neutral,
            false,
            false,
            "transcribing",
            None,
        )
    }

    pub fn set_idle(&mut self) -> OrbVisualState {
        self.active_req_id = None;
        self.transition(
            OperationalState::Idle,
            Emotion::Neutral,
            false,
            false,
            "idle",
            None,
        )
    }

    pub fn set_acting(&mut self) -> OrbVisualState {
        self.transition(
            OperationalState::Acting,
            Emotion::Neutral,
            false,
            false,
            "acting",
            None,
        )
    }

    pub fn set_error(&mut self) -> OrbVisualState {
        self.active_req_id = None;
        self.transition(
            OperationalState::Error,
            Emotion::Neutral,
            false,
            false,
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
        let spin = thinking_spin.unwrap_or(operational == OperationalState::Thinking);
        let speak = speaking_active.unwrap_or(operational == OperationalState::Speaking);
        self.transition(
            operational,
            emotion,
            spin,
            speak,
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

        let next = sm.complete_request(req_id, Emotion::Happy, true).unwrap();
        assert_eq!(next.operational, OperationalState::Speaking);
        assert_eq!(next.emotion, Emotion::Happy);
        assert!(!next.thinking_spin_active);
        assert!(next.speaking_active);

        let idle = sm.finish_speaking(Some(req_id)).unwrap();
        assert_eq!(idle.operational, OperationalState::Idle);
        assert!(!idle.speaking_active);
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

        // Completion of req2 succeeds
        let done = sm.complete_request(req2, Emotion::Curious, false).unwrap();
        assert_eq!(done.operational, OperationalState::Idle);
        assert_eq!(done.emotion, Emotion::Curious);
        assert!(!done.thinking_spin_active);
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
}
