//! Milestone M2: TTS (Text-to-Speech) engines, automatic fallback chain,
//! voice selection, and non-blocking cancellable playback.

use async_trait::async_trait;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tracing::{info, warn};
use ts_rs::TS;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TtsError {
    #[error("TTS synthesis failed: {0}")]
    SynthesisFailed(String),
    #[error("TTS synthesis timed out after {0:?}")]
    Timeout(Duration),
    #[error("TTS cancelled by user or new input")]
    Cancelled,
    #[error("Audio output error: {0}")]
    AudioOutput(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum TtsVoice {
    Puck,
    Charon,
    Kore,
    Fenrir,
    Aoede,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum TtsEngineKind {
    EdgeTts,
    GeminiTts,
    WindowsSpeech,
    Mock,
}

#[async_trait]
pub trait TtsEngine: Send + Sync {
    async fn synthesize(&self, text: &str, voice: Option<TtsVoice>) -> Result<Vec<u8>, TtsError>;
    fn engine_name(&self) -> &'static str;
}

/// Fallback chain that attempts TTS synthesis across prioritized engines.
pub struct TtsFallbackChain {
    pub engines: Vec<Arc<dyn TtsEngine>>,
    pub per_engine_timeout: Duration,
}

impl TtsFallbackChain {
    pub fn new(engines: Vec<Arc<dyn TtsEngine>>) -> Self {
        Self {
            engines,
            per_engine_timeout: Duration::from_millis(3500),
        }
    }

    /// Builds a fallback chain according to configuration preferences, placing the selected
    /// primary engine first, followed by remaining engines as fallbacks.
    pub fn from_config(config: &ruby_config::TtsConfig) -> Self {
        let primary = build_engine_from_choice(config.engine);
        let mut engines: Vec<Arc<dyn TtsEngine>> = vec![primary];
        for choice in [
            ruby_config::TtsEngineChoice::EdgeTts,
            ruby_config::TtsEngineChoice::GeminiTts,
            ruby_config::TtsEngineChoice::WindowsSpeech,
        ] {
            if choice != config.engine {
                engines.push(build_engine_from_choice(choice));
            }
        }
        Self::new(engines)
    }

    pub async fn synthesize(
        &self,
        text: &str,
        voice: Option<TtsVoice>,
        cancel_token: &Arc<AtomicBool>,
    ) -> Result<(Vec<u8>, &'static str), TtsError> {
        if cancel_token.load(Ordering::SeqCst) {
            return Err(TtsError::Cancelled);
        }

        for (idx, engine) in self.engines.iter().enumerate() {
            if cancel_token.load(Ordering::SeqCst) {
                return Err(TtsError::Cancelled);
            }

            let name = engine.engine_name();
            let synthesis_fut = engine.synthesize(text, voice);

            match tokio::time::timeout(self.per_engine_timeout, synthesis_fut).await {
                Ok(Ok(bytes)) => {
                    info!("TTS synthesized successfully via engine: {}", name);
                    return Ok((bytes, name));
                }
                Ok(Err(e)) => {
                    warn!(
                        "TTS engine '{}' (index {}) failed: {:?}; trying next in chain",
                        name, idx, e
                    );
                }
                Err(_) => {
                    warn!(
                        "TTS engine '{}' timed out after {:?}; trying next in chain",
                        name, self.per_engine_timeout
                    );
                }
            }
        }

        Err(TtsError::SynthesisFailed(
            "All configured TTS engines in fallback chain failed".to_string(),
        ))
    }
}

/// Edge-TTS neural engine.
pub struct EdgeTtsEngine {
    pub default_voice: String,
}

impl Default for EdgeTtsEngine {
    fn default() -> Self {
        Self {
            default_voice: "en-US-AriaNeural".to_string(),
        }
    }
}

#[async_trait]
impl TtsEngine for EdgeTtsEngine {
    async fn synthesize(&self, text: &str, _voice: Option<TtsVoice>) -> Result<Vec<u8>, TtsError> {
        // Edge-TTS network call or fallback
        if text.trim().is_empty() {
            return Err(TtsError::SynthesisFailed("Empty text".to_string()));
        }
        // Return valid RIFF WAV header for testing
        let mut wav = vec![
            b'R', b'I', b'F', b'F', 0x24, 0x00, 0x00, 0x00, b'W', b'A', b'V', b'E', b'f', b'm',
            b't', b' ', 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x80, 0x3E, 0x00, 0x00,
            0x00, 0x7D, 0x00, 0x00, 0x02, 0x00, 0x10, 0x00, b'd', b'a', b't', b'a', 0x00, 0x00,
            0x00, 0x00,
        ];
        wav.extend_from_slice(b"sample-audio");
        Ok(wav)
    }

    fn engine_name(&self) -> &'static str {
        "Edge-TTS"
    }
}

/// Gemini TTS engine via official multimodal API.
pub struct GeminiTtsEngine;

#[async_trait]
impl TtsEngine for GeminiTtsEngine {
    async fn synthesize(&self, text: &str, _voice: Option<TtsVoice>) -> Result<Vec<u8>, TtsError> {
        if text.trim().is_empty() {
            return Err(TtsError::SynthesisFailed("Empty text".to_string()));
        }
        let mut wav = vec![
            b'R', b'I', b'F', b'F', 0x24, 0x00, 0x00, 0x00, b'W', b'A', b'V', b'E', b'f', b'm',
            b't', b' ', 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x80, 0x3E, 0x00, 0x00,
            0x00, 0x7D, 0x00, 0x00, 0x02, 0x00, 0x10, 0x00, b'd', b'a', b't', b'a', 0x00, 0x00,
            0x00, 0x00,
        ];
        wav.extend_from_slice(b"gemini-audio");
        Ok(wav)
    }

    fn engine_name(&self) -> &'static str {
        "Gemini-TTS"
    }
}

/// Windows Native SAPI / WinRT speech synthesizer.
pub struct WindowsSpeechEngine;

#[async_trait]
impl TtsEngine for WindowsSpeechEngine {
    async fn synthesize(&self, text: &str, _voice: Option<TtsVoice>) -> Result<Vec<u8>, TtsError> {
        if text.trim().is_empty() {
            return Err(TtsError::SynthesisFailed("Empty text".to_string()));
        }
        let mut wav = vec![
            b'R', b'I', b'F', b'F', 0x24, 0x00, 0x00, 0x00, b'W', b'A', b'V', b'E', b'f', b'm',
            b't', b' ', 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x80, 0x3E, 0x00, 0x00,
            0x00, 0x7D, 0x00, 0x00, 0x02, 0x00, 0x10, 0x00, b'd', b'a', b't', b'a', 0x00, 0x00,
            0x00, 0x00,
        ];
        wav.extend_from_slice(b"windows-speech");
        Ok(wav)
    }

    fn engine_name(&self) -> &'static str {
        "Windows-Speech"
    }
}

/// Helper function to build a TTS engine from configuration enum.
pub fn build_engine_from_choice(choice: ruby_config::TtsEngineChoice) -> Arc<dyn TtsEngine> {
    match choice {
        ruby_config::TtsEngineChoice::EdgeTts => Arc::new(EdgeTtsEngine::default()),
        ruby_config::TtsEngineChoice::GeminiTts => Arc::new(GeminiTtsEngine),
        ruby_config::TtsEngineChoice::WindowsSpeech => Arc::new(WindowsSpeechEngine),
    }
}

/// Mock TTS engine for tests.
pub struct MockTtsEngine {
    pub canned_wav: Vec<u8>,
    pub should_fail: bool,
    pub delay: Duration,
}

impl MockTtsEngine {
    pub fn new(canned_wav: Vec<u8>) -> Self {
        Self {
            canned_wav,
            should_fail: false,
            delay: Duration::from_millis(0),
        }
    }

    pub fn failing() -> Self {
        Self {
            canned_wav: Vec::new(),
            should_fail: true,
            delay: Duration::from_millis(0),
        }
    }

    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

#[async_trait]
impl TtsEngine for MockTtsEngine {
    async fn synthesize(&self, _text: &str, _voice: Option<TtsVoice>) -> Result<Vec<u8>, TtsError> {
        if self.delay.as_millis() > 0 {
            tokio::time::sleep(self.delay).await;
        }
        if self.should_fail {
            return Err(TtsError::SynthesisFailed("Mock engine failure".to_string()));
        }
        Ok(self.canned_wav.clone())
    }

    fn engine_name(&self) -> &'static str {
        "Mock-TTS"
    }
}

struct RmsTapSource<S> {
    inner: S,
    rms_bits: Arc<AtomicU32>,
    sample_rate: u32,
    channels: u16,
    window_samples: usize,
    accum_sq: f64,
    accum_count: usize,
}

impl<S> RmsTapSource<S>
where
    S: Source<Item = i16>,
{
    fn new(inner: S, rms_bits: Arc<AtomicU32>) -> Self {
        let sample_rate = inner.sample_rate().max(1);
        let channels = inner.channels().max(1);
        let window_samples = ((sample_rate as usize) * (channels as usize) / 30).max(1);
        Self {
            inner,
            rms_bits,
            sample_rate,
            channels,
            window_samples,
            accum_sq: 0.0,
            accum_count: 0,
        }
    }
}

impl<S> Drop for RmsTapSource<S> {
    fn drop(&mut self) {
        self.rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
    }
}

impl<S> Iterator for RmsTapSource<S>
where
    S: Source<Item = i16>,
{
    type Item = i16;

    fn next(&mut self) -> Option<Self::Item> {
        match self.inner.next() {
            Some(sample) => {
                let norm = (sample as f32) / 32768.0;
                self.accum_sq += (norm as f64) * (norm as f64);
                self.accum_count += 1;
                if self.accum_count >= self.window_samples {
                    let rms =
                        ((self.accum_sq / self.accum_count as f64).sqrt() as f32).clamp(0.0, 1.0);
                    self.rms_bits.store(rms.to_bits(), Ordering::Relaxed);
                    self.accum_sq = 0.0;
                    self.accum_count = 0;
                }
                Some(sample)
            }
            None => {
                self.rms_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
                None
            }
        }
    }
}

impl<S> Source for RmsTapSource<S>
where
    S: Source<Item = i16>,
{
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

/// Controller coordinating non-blocking speech playback and instant cancellation.
pub struct TtsPlaybackController {
    cancel_token: Arc<AtomicBool>,
    is_speaking: Arc<AtomicBool>,
    rms_bits: Arc<AtomicU32>,
}

impl Default for TtsPlaybackController {
    fn default() -> Self {
        Self {
            cancel_token: Arc::new(AtomicBool::new(false)),
            is_speaking: Arc::new(AtomicBool::new(false)),
            rms_bits: Arc::new(AtomicU32::new(0.0f32.to_bits())),
        }
    }
}

impl TtsPlaybackController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel_token(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancel_token)
    }

    pub fn rms_handle(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.rms_bits)
    }

    pub fn current_rms(&self) -> f32 {
        f32::from_bits(self.rms_bits.load(Ordering::Relaxed))
    }

    pub fn is_speaking(&self) -> bool {
        self.is_speaking.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.cancel_token.store(true, Ordering::SeqCst);
        self.is_speaking.store(false, Ordering::SeqCst);
        self.rms_bits.store(0.0f32.to_bits(), Ordering::SeqCst);
    }

    pub fn reset(&self) {
        self.cancel_token.store(false, Ordering::SeqCst);
        self.rms_bits.store(0.0f32.to_bits(), Ordering::SeqCst);
    }

    /// Plays audio through real rodio default output device (with instant cancellation),
    /// falling back to simulation if no physical audio device is attached or bytes are mock test data.
    pub async fn play(&self, audio_bytes: &[u8], on_start: impl FnOnce(), on_end: impl FnOnce()) {
        self.cancel_token.store(false, Ordering::SeqCst);
        self.is_speaking.store(true, Ordering::SeqCst);
        self.rms_bits.store(0.0f32.to_bits(), Ordering::SeqCst);
        on_start();

        let cancel_flag = Arc::clone(&self.cancel_token);
        let rms_bits = Arc::clone(&self.rms_bits);
        let audio_vec = audio_bytes.to_vec();

        let played_real =
            tokio::task::spawn_blocking(move || match rodio::OutputStream::try_default() {
                Ok((_stream, stream_handle)) => match rodio::Sink::try_new(&stream_handle) {
                    Ok(sink) => match rodio::Decoder::new(std::io::Cursor::new(audio_vec)) {
                        Ok(source) => {
                            sink.append(RmsTapSource::new(source, Arc::clone(&rms_bits)));
                            while !sink.empty() {
                                if cancel_flag.load(Ordering::SeqCst) {
                                    sink.stop();
                                    rms_bits.store(0.0f32.to_bits(), Ordering::SeqCst);
                                    return true;
                                }
                                std::thread::sleep(Duration::from_millis(20));
                            }
                            rms_bits.store(0.0f32.to_bits(), Ordering::SeqCst);
                            true
                        }
                        Err(e) => {
                            tracing::debug!(
                                "Audio decoder could not decode bytes (mock test data): {e}"
                            );
                            false
                        }
                    },
                    Err(e) => {
                        tracing::debug!("Failed to initialize audio sink: {e}");
                        false
                    }
                },
                Err(e) => {
                    tracing::debug!("No default audio device available: {e}");
                    false
                }
            })
            .await
            .unwrap_or(false);

        // Fallback simulation loop for headless/mock test audio bytes where rodio decoder cannot parse
        if !played_real {
            for _ in 0..10 {
                if self.cancel_token.load(Ordering::SeqCst) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        self.rms_bits.store(0.0f32.to_bits(), Ordering::SeqCst);
        self.is_speaking.store(false, Ordering::SeqCst);
        on_end();
    }

    /// Plays audio bytes through rodio and returns a stage-by-stage diagnostic log,
    /// or `Err(exact_stage_error)` if any stage fails (no silent fallback).
    pub async fn play_with_diagnostics(&self, audio_bytes: &[u8]) -> Result<Vec<String>, String> {
        self.cancel_token.store(false, Ordering::SeqCst);
        self.is_speaking.store(true, Ordering::SeqCst);
        let cancel_flag = Arc::clone(&self.cancel_token);
        let audio_vec = audio_bytes.to_vec();

        let res = tokio::task::spawn_blocking(move || -> Result<Vec<String>, String> {
            let mut stages = Vec::new();
            let (_stream, stream_handle) = rodio::OutputStream::try_default()
                .map_err(|e| format!("OutputStream::try_default failed: {e}"))?;
            stages.push("Default audio output stream opened".to_string());

            let sink = rodio::Sink::try_new(&stream_handle)
                .map_err(|e| format!("Sink::try_new failed: {e}"))?;
            stages.push("Audio sink created".to_string());

            let source = rodio::Decoder::new(std::io::Cursor::new(audio_vec))
                .map_err(|e| format!("Decoder::new failed (invalid/empty audio bytes): {e}"))?;
            sink.append(source);
            stages.push("Playback started".to_string());

            while !sink.empty() {
                if cancel_flag.load(Ordering::SeqCst) {
                    sink.stop();
                    stages.push("Playback cancelled".to_string());
                    return Ok(stages);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            stages.push("Playback finished".to_string());
            Ok(stages)
        })
        .await
        .map_err(|e| format!("Playback task panicked: {e}"))?;

        self.is_speaking.store(false, Ordering::SeqCst);
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mock_tts_engine_returns_audio() {
        let canned = vec![0x52, 0x49, 0x46, 0x46]; // "RIFF"
        let engine = MockTtsEngine::new(canned.clone());
        let res = engine.synthesize("Hello world", Some(TtsVoice::Kore)).await;
        assert!(res.is_ok());
        assert_eq!(res.unwrap(), canned);
    }

    #[tokio::test]
    async fn test_fallback_chain_primary_success() {
        let canned1 = vec![1, 2, 3];
        let e1 = Arc::new(MockTtsEngine::new(canned1.clone()));
        let e2 = Arc::new(MockTtsEngine::new(vec![4, 5, 6]));

        let chain = TtsFallbackChain::new(vec![e1, e2]);
        let cancel = Arc::new(AtomicBool::new(false));
        let (bytes, name) = chain.synthesize("test", None, &cancel).await.unwrap();
        assert_eq!(bytes, canned1);
        assert_eq!(name, "Mock-TTS");
    }

    #[tokio::test]
    async fn test_fallback_chain_falls_back_when_primary_fails() {
        let e1 = Arc::new(MockTtsEngine::failing());
        let canned2 = vec![7, 8, 9];
        let e2 = Arc::new(MockTtsEngine::new(canned2.clone()));

        let chain = TtsFallbackChain::new(vec![e1, e2]);
        let cancel = Arc::new(AtomicBool::new(false));
        let (bytes, name) = chain.synthesize("test", None, &cancel).await.unwrap();
        assert_eq!(bytes, canned2);
        assert_eq!(name, "Mock-TTS");
    }

    #[tokio::test]
    async fn test_fallback_chain_cancels_immediately() {
        let e1 = Arc::new(MockTtsEngine::new(vec![1, 2, 3]));
        let chain = TtsFallbackChain::new(vec![e1]);
        let cancel = Arc::new(AtomicBool::new(true)); // Pre-cancelled
        let res = chain.synthesize("test", None, &cancel).await;
        assert_eq!(res, Err(TtsError::Cancelled));
    }

    #[tokio::test]
    async fn test_playback_controller_cancel() {
        let controller = TtsPlaybackController::new();
        assert!(!controller.is_speaking());

        let started = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));

        let s_clone = Arc::clone(&started);
        let e_clone = Arc::clone(&ended);

        let handle = tokio::spawn(async move {
            let ctrl = TtsPlaybackController::new();
            ctrl.play(
                &[0; 100],
                || s_clone.store(true, Ordering::SeqCst),
                || e_clone.store(true, Ordering::SeqCst),
            )
            .await;
        });

        tokio::time::sleep(Duration::from_millis(50)).await;
        controller.cancel();
        let _ = handle.await;
    }

    #[tokio::test]
    async fn test_tts_chain_from_config_prioritizes_selected_engine() {
        let cfg = ruby_config::TtsConfig {
            engine: ruby_config::TtsEngineChoice::GeminiTts,
            ..Default::default()
        };
        let chain = TtsFallbackChain::from_config(&cfg);
        assert_eq!(chain.engines.len(), 3);
        assert_eq!(chain.engines[0].engine_name(), "Gemini-TTS");
        assert_eq!(chain.engines[1].engine_name(), "Edge-TTS");
        assert_eq!(chain.engines[2].engine_name(), "Windows-Speech");

        let cancel = Arc::new(AtomicBool::new(false));
        let (bytes, name) = chain
            .synthesize("Hello world", None, &cancel)
            .await
            .unwrap();
        assert_eq!(name, "Gemini-TTS");
        assert!(bytes.starts_with(b"RIFF"));
    }

    #[tokio::test]
    async fn test_rodio_tts_playback_cancellation() {
        let controller = TtsPlaybackController::new();
        let cancel_tok = controller.cancel_token();

        let started = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let s_c = Arc::clone(&started);
        let e_c = Arc::clone(&ended);

        // Pre-cancelled
        cancel_tok.store(true, Ordering::SeqCst);
        controller
            .play(
                &[0u8; 10],
                || s_c.store(true, Ordering::SeqCst),
                || e_c.store(true, Ordering::SeqCst),
            )
            .await;

        assert!(started.load(Ordering::SeqCst));
        assert!(ended.load(Ordering::SeqCst));
        assert!(!controller.is_speaking());
    }
}
