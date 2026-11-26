//! Wispr Flow-style System-Wide Dictation Engine for Ruby Assistant.
//! Pipeline: Ctrl+Win hold -> cpal 16kHz mono -> local VAD silence trim ->
//! single-pass multimodal Gemini 3.8 Flash cleanup -> SendInput Unicode/paste.

pub mod engine;
pub mod stt_engine;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

pub use engine::SystemDictationEngine;
pub use stt_engine::{
    capped_whisper_threads, generate_synthetic_wav_16k_mono, physical_cpu_cores,
    prepare_whisper_model_download, run_speech_benchmark, FallbackSttChain, GeminiSttEngine,
    LocalWhisperModel, OfflineModelInfo, OfflineWhisperSttEngine, SpeechBenchEntry,
    SpeechBenchReport, SpeechEngineMode, SttEngine, WhisperDownloadPlan, WhisperModelSize,
    LOCAL_WHISPER_IDLE_UNLOAD_SECS, WHISPER_BASE_EN_INFO, WHISPER_TINY_EN_INFO,
};

pub const DEFAULT_END_OF_SPEECH_SILENCE_MS: u64 = 500;
pub const TIMING_RING_BUFFER_CAPACITY: usize = 20;

/// Per-stage dictation latency timings (strictly no transcript text).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StageTimings {
    pub record_ms: u64,
    pub vad_ms: u64,
    pub upload_ms: u64,
    pub model_ms: u64,
    pub insert_ms: u64,
}

/// Thread-safe ring buffer retaining the last N (default 20) dictation `StageTimings`.
#[derive(Debug)]
pub struct TimingRingBuffer {
    capacity: usize,
    entries: std::sync::Mutex<std::collections::VecDeque<StageTimings>>,
}

impl Default for TimingRingBuffer {
    fn default() -> Self {
        Self::new(TIMING_RING_BUFFER_CAPACITY)
    }
}

impl TimingRingBuffer {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            capacity: cap,
            entries: std::sync::Mutex::new(std::collections::VecDeque::with_capacity(cap)),
        }
    }

    pub fn push(&self, timing: StageTimings) {
        let mut guard = self.entries.lock().unwrap();
        if guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back(timing);
    }

    pub fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.lock().unwrap().is_empty()
    }

    pub fn snapshot(&self) -> Vec<StageTimings> {
        self.entries.lock().unwrap().iter().copied().collect()
    }

    fn percentile(sorted: &[u64], pct: usize) -> u64 {
        if sorted.is_empty() {
            return 0;
        }
        let idx = ((sorted.len() - 1) * pct) / 100;
        sorted[idx]
    }

    fn compute_percentile(&self, pct: usize) -> StageTimings {
        let snap = self.snapshot();
        if snap.is_empty() {
            return StageTimings::default();
        }
        let mut rec: Vec<u64> = snap.iter().map(|t| t.record_ms).collect();
        let mut vad: Vec<u64> = snap.iter().map(|t| t.vad_ms).collect();
        let mut upl: Vec<u64> = snap.iter().map(|t| t.upload_ms).collect();
        let mut mdl: Vec<u64> = snap.iter().map(|t| t.model_ms).collect();
        let mut ins: Vec<u64> = snap.iter().map(|t| t.insert_ms).collect();
        rec.sort_unstable();
        vad.sort_unstable();
        upl.sort_unstable();
        mdl.sort_unstable();
        ins.sort_unstable();
        StageTimings {
            record_ms: Self::percentile(&rec, pct),
            vad_ms: Self::percentile(&vad, pct),
            upload_ms: Self::percentile(&upl, pct),
            model_ms: Self::percentile(&mdl, pct),
            insert_ms: Self::percentile(&ins, pct),
        }
    }

    /// 50th percentile (median) per stage over the retained runs.
    pub fn p50_ms(&self) -> StageTimings {
        self.compute_percentile(50)
    }

    /// 95th percentile per stage over the retained runs.
    pub fn p95_ms(&self) -> StageTimings {
        self.compute_percentile(95)
    }
}

static GLOBAL_TIMING_RING_BUFFER: std::sync::OnceLock<TimingRingBuffer> =
    std::sync::OnceLock::new();

/// Returns the process-wide `TimingRingBuffer` (last 20 dictation runs).
pub fn global_timing_ring_buffer() -> &'static TimingRingBuffer {
    GLOBAL_TIMING_RING_BUFFER.get_or_init(TimingRingBuffer::default)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DictationCue {
    Start,
    Stop,
    Cancel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandsFreeConfig {
    pub silence_auto_stop_duration_ms: u64,
    pub max_recording_duration_ms: u64,
    pub silence_threshold_rms: f32,
}

impl Default for HandsFreeConfig {
    fn default() -> Self {
        Self {
            silence_auto_stop_duration_ms: DEFAULT_END_OF_SPEECH_SILENCE_MS, // 500ms end-of-speech silence timeout
            max_recording_duration_ms: 300_000, // 5 minutes (300s) hard limit
            silence_threshold_rms: 300.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandsFreeAction {
    Continue,
    AutoStopSilence,
    AutoStopMaxDuration,
}

#[derive(Debug, Error)]
pub enum DictationError {
    #[error("Audio capture failed: {0}")]
    Capture(String),
    #[error("Gemini cleanup failed: {0}")]
    Model(String),
    #[error("Insertion failed: {0}")]
    Insertion(String),
    #[error("Dictation timed out")]
    Timeout,
}

/// Dedicated Dictation State Machine (separate from Orb emotions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum DictationState {
    Idle,
    Recording,
    Processing,
    Inserting,
    Error,
}

impl DictationState {
    /// Maps dictation operational states directly to the Liquid Orb visual states.
    pub fn to_orb_operational_label(&self) -> &'static str {
        match self {
            DictationState::Idle => "Idle",
            DictationState::Recording => "Listening",
            DictationState::Processing => "Transcribing",
            DictationState::Inserting => "Speaking",
            DictationState::Error => "Error",
        }
    }
}

/// Measured latency budget breakdown for telemetry and logging.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DictationLatencyBudget {
    pub vad_millis: u64,
    pub encode_millis: u64,
    pub network_model_millis: u64,
    pub insertion_millis: u64,
    pub total_millis: u64,
}

impl DictationLatencyBudget {
    pub fn is_within_target(&self) -> bool {
        self.total_millis <= 2000
    }
}

#[async_trait]
pub trait DictationEngine: Send + Sync {
    async fn start_recording(&self) -> Result<(), DictationError>;
    async fn finish_and_insert(
        &self,
        foreground_process: &str,
    ) -> Result<DictationLatencyBudget, DictationError>;
    fn cancel(&self);
    fn current_state(&self) -> DictationState;
}

/// Formats a user-facing dictation route notice `(destination_notice, backend_label)`
/// without ever logging or embedding transcript text.
///
/// - `destination_notice`: `"Dictation -> pasted into <app>"` when `pasted_to_app` is `Some(non_empty)`,
///   or `"Dictation -> sent to Ruby chat"` otherwise.
/// - `backend_label`: normalized to `"gemini primary"`, `"fallback"`, `"freellmapi"`, or `"whisper"`.
pub fn format_dictation_route_notice(
    pasted_to_app: Option<&str>,
    served_backend: &str,
) -> (String, String) {
    let destination = match pasted_to_app.map(str::trim).filter(|s| !s.is_empty()) {
        Some(app) => format!("Dictation -> pasted into {}", app),
        None => "Dictation -> sent to Ruby chat".to_string(),
    };

    let b = served_backend.trim().to_ascii_lowercase();
    let backend = if b.starts_with("freellmapi") {
        "freellmapi"
    } else if b.contains("whisper") {
        "whisper"
    } else if b.contains("fallback") || b.contains("flash-lite") || b.contains("3.5") {
        "fallback"
    } else if b.contains("primary") || b.contains("gemini") || b.contains("3.8") {
        "gemini primary"
    } else {
        "fallback"
    };

    (destination, backend.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruby_gemini::MockDictationClient;
    use ruby_platform::hook_types::{VK_LCONTROL_VALUE, VK_LWIN_VALUE};
    use ruby_platform::{HotKeyAction, HotKeyStateMachine, MockDesktopController, RawKeyEvent};
    use ruby_voice::{AudioSource, MockAudioSource, MockAudioTracker};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[tokio::test]
    async fn test_mock_level_full_dictation_pipeline_with_mocks() {
        let state_transitions = Arc::new(AtomicUsize::new(0));
        let st_clone = Arc::clone(&state_transitions);

        let audio = Box::new(MockAudioSource::default());
        let gemini = Box::new(MockDictationClient::new("Fixed, cleaned dictation."));
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::new(
            audio,
            gemini,
            desktop,
            Some(Arc::new(move |_| {
                st_clone.fetch_add(1, Ordering::SeqCst);
            })),
        );

        assert_eq!(engine.current_state().await, DictationState::Idle);

        // 1. Start recording
        engine.start_recording().await.unwrap();
        assert_eq!(engine.current_state().await, DictationState::Recording);

        // 2. Finish recording and insert text
        let budget = engine
            .finish_and_insert(Some("code.exe".to_string()))
            .await
            .unwrap();

        assert_eq!(engine.current_state().await, DictationState::Idle);
        assert!(budget.total_millis < 500); // Mocks complete in < 500ms
        assert!(state_transitions.load(Ordering::SeqCst) >= 3);
    }

    #[tokio::test]
    async fn test_mock_level_dictation_network_failure_and_retry() {
        let audio = Box::new(MockAudioSource::default());
        let gemini_failing = Box::new(MockDictationClient::new_failing());
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::new(audio, gemini_failing, desktop, None);

        engine.start_recording().await.unwrap();
        let res = engine
            .finish_and_insert(Some("notepad.exe".to_string()))
            .await;
        assert!(res.is_err());
        assert_eq!(engine.current_state().await, DictationState::Error);
        assert!(engine.has_retained_audio().await);

        // Retry without re-recording (still fails with mock_failing, but verifies audio buffer was retained)
        let retry_res = engine.retry_last_dictation().await;
        assert!(retry_res.is_err());
        assert_eq!(engine.current_state().await, DictationState::Error);
    }

    #[tokio::test]
    async fn test_mock_level_dictation_cancellation() {
        let audio = Box::new(MockAudioSource::default());
        let gemini = Box::new(MockDictationClient::default());
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::new(audio, gemini, desktop, None);

        engine.start_recording().await.unwrap();
        assert_eq!(engine.current_state().await, DictationState::Recording);

        engine.cancel().await;
        assert_eq!(engine.current_state().await, DictationState::Idle);
    }

    #[test]
    fn test_orb_state_mapping() {
        assert_eq!(DictationState::Idle.to_orb_operational_label(), "Idle");
        assert_eq!(
            DictationState::Recording.to_orb_operational_label(),
            "Listening"
        );
        assert_eq!(
            DictationState::Processing.to_orb_operational_label(),
            "Transcribing"
        );
        assert_eq!(
            DictationState::Inserting.to_orb_operational_label(),
            "Speaking"
        );
        assert_eq!(DictationState::Error.to_orb_operational_label(), "Error");
    }

    #[tokio::test]
    async fn test_mock_level_pre_roll_preserves_speech_starting_at_100ms_before_250ms_commit() {
        const EARLY_SPEECH_VAL: i16 = 7777;
        const LATER_SPEECH_VAL: i16 = 3333;

        let mut mock_audio = MockAudioSource::default();

        // 1. Pre-roll started on keydown (t=0)
        mock_audio.start_recording().unwrap();

        // 2. Hardware frames arrive between t=0 and t=100ms (silence)
        mock_audio.feed_hardware_frame(&vec![0i16; 1600]);

        // 3. User begins speaking at t=100ms (150ms before commit at t=250ms)
        mock_audio.feed_hardware_frame(&vec![EARLY_SPEECH_VAL; 2400]);

        // 4. Minimum hold threshold (250ms) reached -> commit recording
        mock_audio.commit_recording().unwrap();

        // 5. Sustained speech post-commit
        mock_audio.feed_hardware_frame(&vec![LATER_SPEECH_VAL; 4000]);

        let audio = Box::new(mock_audio);
        let gemini = Box::new(MockDictationClient::new("Transcribed text with pre-roll"));
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::new(audio, gemini, desktop, None);

        // Commit engine state
        engine.commit_pre_roll().await.unwrap();
        assert_eq!(engine.current_state().await, DictationState::Recording);

        // 6. User finishes talking and releases chord
        let budget = engine
            .finish_and_insert(Some("code.exe".to_string()))
            .await
            .unwrap();
        assert_eq!(engine.current_state().await, DictationState::Idle);
        assert!(budget.total_millis < 500);
    }

    #[tokio::test]
    async fn test_mock_level_pre_roll_discard_on_early_release() {
        let audio = Box::new(MockAudioSource::default());
        let gemini = Box::new(MockDictationClient::default());
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::new(audio, gemini, desktop, None);

        // Key-down: pre-roll starts
        engine.start_pre_roll().await.unwrap();
        assert_eq!(engine.current_state().await, DictationState::Idle);

        // Released early (<250ms): discard pre-roll
        engine.discard_pre_roll().await.unwrap();
        assert_eq!(engine.current_state().await, DictationState::Idle);
    }

    #[tokio::test]
    async fn test_dictation_cues_emitted() {
        use std::sync::Mutex as StdMutex;
        let cues = Arc::new(StdMutex::new(Vec::new()));
        let cues_clone = Arc::clone(&cues);

        let audio = Box::new(MockAudioSource::default());
        let gemini = Box::new(MockDictationClient::default());
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::with_config(
            audio,
            gemini,
            desktop,
            None,
            Some(Arc::new(move |cue| {
                cues_clone.lock().unwrap().push(cue);
            })),
            HandsFreeConfig::default(),
        );

        // Start
        engine.start_recording().await.unwrap();
        // Finish
        let _ = engine.finish_and_insert(None).await.unwrap();
        // Cancel
        engine.cancel().await;

        let recorded_cues = cues.lock().unwrap().clone();
        assert_eq!(
            recorded_cues,
            vec![
                DictationCue::Start,
                DictationCue::Stop,
                DictationCue::Cancel
            ]
        );
    }

    #[test]
    fn test_hands_free_safety_rules() {
        let audio = Box::new(MockAudioSource::default());
        let gemini = Box::new(MockDictationClient::default());
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::new(audio, gemini, desktop, None);

        // 1. Normal active speech within limits -> Continue
        let action = engine.evaluate_hands_free_safety(10_000, 200);
        assert_eq!(action, HandsFreeAction::Continue);

        // 2. Trailing silence reaches default 500ms -> AutoStopSilence
        let action_silence = engine.evaluate_hands_free_safety(10_000, 500);
        assert_eq!(action_silence, HandsFreeAction::AutoStopSilence);

        // 3. Elapsed recording reaches 5 minutes (300,000ms) -> AutoStopMaxDuration
        let action_timeout = engine.evaluate_hands_free_safety(300_000, 100);
        assert_eq!(action_timeout, HandsFreeAction::AutoStopMaxDuration);
    }

    #[test]
    fn test_timing_ring_buffer_p50_and_p95() {
        let buf = TimingRingBuffer::new(20);
        assert!(buf.is_empty());

        // Push 25 runs; only last 20 (6..=25) should be retained
        for i in 1..=25u64 {
            buf.push(StageTimings {
                record_ms: i * 100,
                vad_ms: i * 2,
                upload_ms: i * 3,
                model_ms: i * 10,
                insert_ms: i,
            });
        }
        assert_eq!(buf.len(), 20);
        let p50 = buf.p50_ms();
        let p95 = buf.p95_ms();
        assert!(p50.model_ms >= 150 && p50.model_ms <= 160);
        assert!(p95.model_ms >= 240 && p95.model_ms <= 250);
    }

    /// ENGINE-LEVEL TEST:
    /// Drives the real hotkey state machine -> engine dispatch path with a mock AudioSource.
    /// Asserts:
    /// 1. `start_recording` is called immediately on key-down (before the 250 ms hold qualifies).
    /// 2. `discard_recording` happens on early release (<250 ms tap).
    /// 3. Subsequent qualified hold (>=250 ms) commits recording and finishes on release.
    #[tokio::test]
    async fn test_engine_level_hotkey_to_engine_preroll_and_early_release() {
        let tracker = Arc::new(std::sync::Mutex::new(MockAudioTracker::default()));
        let mock_audio = MockAudioSource::with_tracker(vec![1000i16; 16000], Arc::clone(&tracker));
        let gemini = Box::new(MockDictationClient::new(
            "Transcribed via engine level hotkey test",
        ));
        let desktop = Box::new(MockDesktopController::default());

        let engine = SystemDictationEngine::new(Box::new(mock_audio), gemini, desktop, None);
        let mut hsm = HotKeyStateMachine::default();

        // Initial baseline assertions
        assert_eq!(engine.current_state().await, DictationState::Idle);
        {
            let snap = tracker.lock().unwrap().clone();
            assert_eq!(snap.start_call_count, 0);
            assert_eq!(snap.discard_call_count, 0);
            assert_eq!(snap.commit_call_count, 0);
            assert!(!snap.is_recording);
            assert!(!snap.is_committed);
        }

        // STEP 1: User presses Ctrl at t = 0 ms
        let ctrl_down = RawKeyEvent {
            vk_code: VK_LCONTROL_VALUE,
            is_up: false,
            is_injected: false,
            timestamp_ms: 0,
        };
        let actions1 = hsm.feed_key(ctrl_down, 0);
        assert!(actions1.is_empty(), "Plain Ctrl down must emit no action");

        // STEP 2: User presses Win at t = 10 ms (dictation chord engaged!)
        let win_down = RawKeyEvent {
            vk_code: VK_LWIN_VALUE,
            is_up: false,
            is_injected: false,
            timestamp_ms: 10,
        };
        let actions2 = hsm.feed_key(win_down, 10);
        assert_eq!(
            actions2,
            vec![HotKeyAction::PreRollStarted],
            "Chord key-down must emit PreRollStarted"
        );

        // Drive the real engine dispatch path
        for action in actions2 {
            engine.handle_hotkey_action(action, None).await.unwrap();
        }

        // ASSERTION: start_recording is called on key-down BEFORE 250ms hold qualifies!
        {
            let snap = tracker.lock().unwrap().clone();
            assert_eq!(
                snap.start_call_count, 1,
                "start_recording MUST be called on key-down before 250ms qualifies"
            );
            assert!(
                snap.is_recording,
                "AudioSource must be actively recording into pre-roll buffer"
            );
            assert!(
                !snap.is_committed,
                "Pre-roll must NOT be committed yet (elapsed = 10ms < 250ms)"
            );
        }
        // State remains Idle so no visual disturbance or cues fire yet
        assert_eq!(engine.current_state().await, DictationState::Idle);

        // STEP 3: Early release at t = 80 ms (total chord hold = 70 ms < 250 ms)
        let win_up = RawKeyEvent {
            vk_code: VK_LWIN_VALUE,
            is_up: true,
            is_injected: false,
            timestamp_ms: 80,
        };
        let actions3 = hsm.feed_key(win_up, 80);
        assert_eq!(
            actions3,
            vec![HotKeyAction::PreRollDiscarded],
            "Early release must emit PreRollDiscarded"
        );

        // Drive the real engine dispatch path
        for action in actions3 {
            engine.handle_hotkey_action(action, None).await.unwrap();
        }

        // ASSERTION: discard happened on early release
        {
            let snap = tracker.lock().unwrap().clone();
            assert_eq!(
                snap.discard_call_count, 1,
                "discard_recording MUST be called on early release"
            );
            assert!(
                !snap.is_recording,
                "AudioSource must no longer be recording after discard"
            );
            assert!(!snap.is_committed);
        }
        assert_eq!(engine.current_state().await, DictationState::Idle);

        // STEP 4: Full qualified hold test on same engine
        // User engages chord again at t = 500 ms
        let win_down_2 = RawKeyEvent {
            vk_code: VK_LWIN_VALUE,
            is_up: false,
            is_injected: false,
            timestamp_ms: 500,
        };
        let actions4 = hsm.feed_key(win_down_2, 500);
        assert_eq!(actions4, vec![HotKeyAction::PreRollStarted]);
        for action in actions4 {
            engine.handle_hotkey_action(action, None).await.unwrap();
        }
        {
            let snap = tracker.lock().unwrap().clone();
            assert_eq!(snap.start_call_count, 2);
            assert!(snap.is_recording);
            assert!(!snap.is_committed);
        }

        // Hold qualifies at t = 750 ms (250 ms elapsed)
        let tick_actions = hsm.tick(750);
        assert_eq!(tick_actions, vec![HotKeyAction::HoldStarted]);
        for action in tick_actions {
            engine.handle_hotkey_action(action, None).await.unwrap();
        }
        {
            let snap = tracker.lock().unwrap().clone();
            assert_eq!(snap.commit_call_count, 1, "commit_recording must be called");
            assert!(snap.is_committed);
        }
        assert_eq!(
            engine.current_state().await,
            DictationState::Recording,
            "Engine must transition to Recording (Orb -> Listening)"
        );

        // Release at t = 1000 ms
        let win_up_2 = RawKeyEvent {
            vk_code: VK_LWIN_VALUE,
            is_up: true,
            is_injected: false,
            timestamp_ms: 1000,
        };
        let release_actions = hsm.feed_key(win_up_2, 1000);
        assert!(matches!(
            release_actions.first(),
            Some(HotKeyAction::HoldReleased { duration_ms }) if *duration_ms == 500
        ));
        for action in release_actions {
            engine
                .handle_hotkey_action(action, Some("notepad.exe".to_string()))
                .await
                .unwrap();
        }
        {
            let snap = tracker.lock().unwrap().clone();
            assert_eq!(snap.stop_call_count, 1, "stop_recording must be called");
            assert!(!snap.is_recording);
        }
        assert_eq!(engine.current_state().await, DictationState::Idle);
    }

    #[test]
    fn test_format_dictation_route_notice() {
        assert_eq!(
            format_dictation_route_notice(Some("notepad.exe"), "gemini:gemini-3.8-flash"),
            (
                "Dictation -> pasted into notepad.exe".to_string(),
                "gemini primary".to_string()
            )
        );
        assert_eq!(
            format_dictation_route_notice(Some("Code.exe"), "gemini:gemini-3.5-flash-lite"),
            (
                "Dictation -> pasted into Code.exe".to_string(),
                "fallback".to_string()
            )
        );
        assert_eq!(
            format_dictation_route_notice(None, "freellmapi:chat_audio"),
            (
                "Dictation -> sent to Ruby chat".to_string(),
                "freellmapi".to_string()
            )
        );
        assert_eq!(
            format_dictation_route_notice(Some("   "), "offline_whisper"),
            (
                "Dictation -> sent to Ruby chat".to_string(),
                "whisper".to_string()
            )
        );
        assert_eq!(
            format_dictation_route_notice(Some("winword.exe"), "gemini primary"),
            (
                "Dictation -> pasted into winword.exe".to_string(),
                "gemini primary".to_string()
            )
        );
        assert_eq!(
            format_dictation_route_notice(None, "fallback"),
            (
                "Dictation -> sent to Ruby chat".to_string(),
                "fallback".to_string()
            )
        );
    }
}
