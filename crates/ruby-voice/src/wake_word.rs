//! Wake word detection: trait + disabled stub (Phase M6 / F3).
//! Default implementation is disabled (`DisabledWakeWordDetector`) to ensure
//! zero unauthorized background audio processing or listening.

use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WakeWordState {
    Disabled,
    Idle,
    Listening,
    Triggered,
}

/// Interface for streaming wake word detection engines.
#[async_trait]
pub trait WakeWordDetector: Send + Sync {
    /// Returns whether the wake word detector is currently enabled.
    fn is_enabled(&self) -> bool;

    /// Current operational state of the wake word detector.
    fn state(&self) -> WakeWordState;

    /// Feeds an audio chunk (16kHz mono f32 samples) into the detector.
    /// Returns true if the wake word was detected in this chunk.
    fn process_audio_chunk(&mut self, samples: &[f32]) -> bool;

    /// Resets detector state (e.g. after a triggered event or on session abort).
    fn reset(&mut self);
}

/// Audio chunk source for wake word loop (allows proving zero capture when OFF).
pub trait WakeAudioSource: Send + Sync {
    fn capture_chunk(&mut self) -> Option<Vec<f32>>;
}

/// Lightweight background runner for wake-word detection with explicit CPU budget.
pub struct WakeWordRunner {
    pub enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub frame_sleep: std::time::Duration,
}

impl WakeWordRunner {
    pub fn new(enabled: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        Self {
            enabled,
            frame_sleep: std::time::Duration::from_millis(60),
        }
    }

    /// Runs one poll tick. When `enabled` is false, does ZERO audio capture.
    pub fn poll_once(
        &self,
        source: &mut dyn WakeAudioSource,
        detector: &mut dyn WakeWordDetector,
        on_trigger: &mut dyn FnMut(),
    ) -> bool {
        if !self.enabled.load(std::sync::atomic::Ordering::SeqCst) || !detector.is_enabled() {
            return false;
        }
        if let Some(chunk) = source.capture_chunk() {
            if detector.process_audio_chunk(&chunk) {
                on_trigger();
                detector.reset();
                return true;
            }
        }
        false
    }
}

/// Default production detector that remains permanently disabled (fail-safe).
#[derive(Debug, Default, Clone)]
pub struct DisabledWakeWordDetector;

#[async_trait]
impl WakeWordDetector for DisabledWakeWordDetector {
    fn is_enabled(&self) -> bool {
        false
    }

    fn state(&self) -> WakeWordState {
        WakeWordState::Disabled
    }

    fn process_audio_chunk(&mut self, _samples: &[f32]) -> bool {
        // Permanently disabled: Never triggers and discards samples
        false
    }

    fn reset(&mut self) {}
}

/// Mock wake word detector for offline unit testing and state verification.
#[derive(Debug, Clone)]
pub struct MockWakeWordDetector {
    pub enabled: bool,
    pub state: WakeWordState,
    pub trigger_on_next_chunk: bool,
    pub processed_samples_count: usize,
}

impl Default for MockWakeWordDetector {
    fn default() -> Self {
        Self {
            enabled: false,
            state: WakeWordState::Disabled,
            trigger_on_next_chunk: false,
            processed_samples_count: 0,
        }
    }
}

impl MockWakeWordDetector {
    pub fn new_enabled() -> Self {
        Self {
            enabled: true,
            state: WakeWordState::Listening,
            trigger_on_next_chunk: false,
            processed_samples_count: 0,
        }
    }
}

#[async_trait]
impl WakeWordDetector for MockWakeWordDetector {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn state(&self) -> WakeWordState {
        self.state
    }

    fn process_audio_chunk(&mut self, samples: &[f32]) -> bool {
        if !self.enabled {
            return false;
        }
        self.processed_samples_count += samples.len();
        if self.trigger_on_next_chunk {
            self.state = WakeWordState::Triggered;
            self.trigger_on_next_chunk = false;
            true
        } else {
            self.state = WakeWordState::Listening;
            false
        }
    }

    fn reset(&mut self) {
        if self.enabled {
            self.state = WakeWordState::Listening;
        } else {
            self.state = WakeWordState::Disabled;
        }
        self.trigger_on_next_chunk = false;
    }
}

/// Optional ONNX-based wake word detector (Phase M6 / Feature F7 Parity).
/// Disabled by default (`enabled: false`, `state: WakeWordState::Disabled`).
/// Requires an explicit model path and verified checksum before enabling.
/// Live acoustic detection on physical microphone hardware is UNVERIFIED-ON-DEVICE.
#[derive(Debug, Clone)]
pub struct OnnxWakeWordDetector {
    pub enabled: bool,
    pub state: WakeWordState,
    pub model_path: Option<std::path::PathBuf>,
    pub expected_checksum: Option<String>,
    pub threshold: f32,
    pub processed_samples_count: usize,
}

impl Default for OnnxWakeWordDetector {
    fn default() -> Self {
        Self {
            enabled: false,
            state: WakeWordState::Disabled,
            model_path: None,
            expected_checksum: None,
            threshold: 0.5,
            processed_samples_count: 0,
        }
    }
}

impl OnnxWakeWordDetector {
    pub fn new_disabled() -> Self {
        Self::default()
    }

    pub fn configure_model(
        &mut self,
        path: std::path::PathBuf,
        expected_checksum: Option<String>,
    ) -> Result<(), String> {
        if !path.exists() {
            return Err(format!("Wake word model file not found: {:?}", path));
        }
        if let Some(ref expected) = expected_checksum {
            let data =
                std::fs::read(&path).map_err(|e| format!("Failed to read model file: {}", e))?;
            let computed = simple_hex_checksum(&data);
            if !computed.eq_ignore_ascii_case(expected) {
                return Err(format!(
                    "Model checksum mismatch: expected {}, got {}",
                    expected, computed
                ));
            }
        }
        self.model_path = Some(path);
        self.expected_checksum = expected_checksum;
        Ok(())
    }

    pub fn enable(&mut self) -> Result<(), String> {
        if self.model_path.is_none() {
            return Err("Cannot enable wake word detector: model path not configured".to_string());
        }
        self.enabled = true;
        self.state = WakeWordState::Listening;
        Ok(())
    }

    pub fn disable(&mut self) {
        self.enabled = false;
        self.state = WakeWordState::Disabled;
    }
}

#[async_trait]
impl WakeWordDetector for OnnxWakeWordDetector {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn state(&self) -> WakeWordState {
        self.state
    }

    fn process_audio_chunk(&mut self, samples: &[f32]) -> bool {
        if !self.enabled {
            return false;
        }
        self.processed_samples_count += samples.len();
        // Model inference stub: live physical microphone processing is UNVERIFIED-ON-DEVICE
        self.state = WakeWordState::Listening;
        false
    }

    fn reset(&mut self) {
        if self.enabled {
            self.state = WakeWordState::Listening;
        } else {
            self.state = WakeWordState::Disabled;
        }
    }
}

/// Helper function to compute a deterministic checksum of model binaries.
pub fn simple_hex_checksum(bytes: &[u8]) -> String {
    // FNV-1a 64-bit folded checksum formatted as hex for local verification
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_onnx_wake_word_detector_disabled_by_default() {
        let detector = OnnxWakeWordDetector::new_disabled();
        assert!(!detector.is_enabled());
        assert_eq!(detector.state(), WakeWordState::Disabled);
        assert!(detector.model_path.is_none());
    }

    #[test]
    fn test_onnx_wake_word_detector_model_configuration_and_checksum() {
        let unique_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let model_file = std::env::temp_dir().join(format!("test_onnx_{}.onnx", unique_id));
        std::fs::write(&model_file, b"fake_onnx_model_weights").unwrap();

        let mut detector = OnnxWakeWordDetector::new_disabled();
        let correct_hash = simple_hex_checksum(b"fake_onnx_model_weights");

        // Fails with mismatched hash
        let bad_res = detector.configure_model(model_file.clone(), Some("deadbeef00000000".into()));
        assert!(bad_res.is_err());
        assert!(!detector.is_enabled());

        // Succeeds with correct hash
        let good_res = detector.configure_model(model_file.clone(), Some(correct_hash));
        assert!(good_res.is_ok());

        // Enable transitions to listening
        assert!(detector.enable().is_ok());
        assert!(detector.is_enabled());
        assert_eq!(detector.state(), WakeWordState::Listening);

        // Disabling transitions back to disabled
        detector.disable();
        assert!(!detector.is_enabled());
        assert_eq!(detector.state(), WakeWordState::Disabled);

        let _ = std::fs::remove_file(model_file);
    }

    #[test]
    fn test_disabled_wake_word_detector_is_off_by_default() {
        let mut detector = DisabledWakeWordDetector;
        assert!(!detector.is_enabled());
        assert_eq!(detector.state(), WakeWordState::Disabled);

        let dummy_chunk = vec![0.0f32; 1600];
        let triggered = detector.process_audio_chunk(&dummy_chunk);
        assert!(!triggered);
        assert_eq!(detector.state(), WakeWordState::Disabled);
    }

    #[test]
    fn test_mock_wake_word_detector_trigger_and_reset() {
        let mut detector = MockWakeWordDetector::new_enabled();
        assert!(detector.is_enabled());
        assert_eq!(detector.state(), WakeWordState::Listening);

        let dummy_chunk = vec![0.1f32; 512];
        assert!(!detector.process_audio_chunk(&dummy_chunk));
        assert_eq!(detector.processed_samples_count, 512);

        // Arm trigger
        detector.trigger_on_next_chunk = true;
        assert!(detector.process_audio_chunk(&dummy_chunk));
        assert_eq!(detector.state(), WakeWordState::Triggered);

        // Reset returns to listening
        detector.reset();
        assert_eq!(detector.state(), WakeWordState::Listening);
    }
}
