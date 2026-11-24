//! Milestone M8: Any-Model Provider Chain & Text Observation Pipeline.
//!
//! Replaces legacy per-task confirmation and strict slot restrictions with an ordered
//! fallback chain across all features (chat, dictation text cleanup, router, computer use, Mission Mode).
//!
//! Chain Order:
//! 1. Gemini primary key (gemini-3.8-flash)
//! 2. Other Gemini models (same key, e.g. gemini-3-flash-preview)
//! 3. Second Gemini key (if configured)
//! 4. FreeLLMAPI / OpenAI-compatible gateways
//! 5. (Dictation only) Offline Whisper if enabled
//!
//! Non-vision models receive screen observations converted to text:
//! (1) UI Automation tree -> (2) Windows built-in OCR -> (3) Tesseract
//! Formatted as `[12] button "Send" (x,y,w,h)` with password values strictly redacted.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use thiserror::Error;
use tracing::{info, warn};

pub const DEFAULT_PROVIDER_COOLDOWN_SECONDS: u64 = 60;
pub const MAX_TEXT_OBSERVATION_BYTES: usize = 32768; // 32 KB cap

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub supports_vision: bool,
    pub supports_audio: bool,
    pub supports_json_schema: bool,
    pub supports_tools: bool,
}

impl ProviderCapabilities {
    pub fn multimodal() -> Self {
        Self {
            supports_vision: true,
            supports_audio: true,
            supports_json_schema: true,
            supports_tools: true,
        }
    }

    pub fn vision_json() -> Self {
        Self {
            supports_vision: true,
            supports_audio: false,
            supports_json_schema: true,
            supports_tools: true,
        }
    }

    pub fn text_only() -> Self {
        Self {
            supports_vision: false,
            supports_audio: false,
            supports_json_schema: true,
            supports_tools: true,
        }
    }

    pub fn audio_only() -> Self {
        Self {
            supports_vision: false,
            supports_audio: true,
            supports_json_schema: false,
            supports_tools: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRequest {
    pub prompt: String,
    pub system_instruction: Option<String>,
    pub image_jpeg_bytes: Option<Vec<u8>>,
    pub audio_wav_bytes: Option<Vec<u8>>,
    pub json_schema: Option<serde_json::Value>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub text_observation: Option<String>,
}

impl ModelRequest {
    pub fn new_text(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            system_instruction: None,
            image_jpeg_bytes: None,
            audio_wav_bytes: None,
            json_schema: None,
            temperature: None,
            max_tokens: None,
            text_observation: None,
        }
    }

    pub fn with_image(mut self, jpeg_bytes: Vec<u8>) -> Self {
        self.image_jpeg_bytes = Some(jpeg_bytes);
        self
    }

    pub fn with_observation(mut self, observation: impl Into<String>) -> Self {
        self.text_observation = Some(observation.into());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelResponse {
    pub text: String,
    pub provider_id: String,
    pub model_name: String,
    pub used_fallback: bool,
}

#[derive(Debug, Clone, Error)]
pub enum ProviderError {
    #[error("HTTP 429 Rate limited: {0}")]
    RateLimited(String),
    #[error("HTTP {0} Server error: {1}")]
    ServerError(u16, String),
    #[error("Request timeout: {0}")]
    Timeout(String),
    #[error("Quota exceeded: {0}")]
    QuotaExceeded(String),
    #[error("Capability mismatch: {0}")]
    CapabilityMismatch(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Provider error: {0}")]
    Other(String),
}

impl ProviderError {
    pub fn is_cooldown_worthy(&self) -> bool {
        matches!(
            self,
            ProviderError::RateLimited(_)
                | ProviderError::QuotaExceeded(_)
                | ProviderError::ServerError(500..=599, _)
                | ProviderError::Timeout(_)
        )
    }
}

/// Abstract model provider interface enabling pluggable multimodal or text-only inference.
#[async_trait]
pub trait ModelProvider: Send + Sync {
    fn provider_id(&self) -> &str;
    fn model_name(&self) -> &str;
    fn capabilities(&self) -> ProviderCapabilities;
    async fn generate(&self, request: &ModelRequest) -> Result<ModelResponse, ProviderError>;
    fn is_healthy(&self) -> bool;
    fn record_error(&self, error: &ProviderError);
    fn record_success(&self);
}

/// Tracks health and exponential backoff cooldowns for a provider instance.
#[derive(Debug, Clone)]
pub struct ProviderHealthState {
    cooldown_until: Arc<Mutex<Option<Instant>>>,
    consecutive_errors: Arc<AtomicUsize>,
    base_cooldown: Duration,
}

impl Default for ProviderHealthState {
    fn default() -> Self {
        Self {
            cooldown_until: Arc::new(Mutex::new(None)),
            consecutive_errors: Arc::new(AtomicUsize::new(0)),
            base_cooldown: Duration::from_secs(DEFAULT_PROVIDER_COOLDOWN_SECONDS),
        }
    }
}

impl ProviderHealthState {
    pub fn new(base_cooldown: Duration) -> Self {
        Self {
            cooldown_until: Arc::new(Mutex::new(None)),
            consecutive_errors: Arc::new(AtomicUsize::new(0)),
            base_cooldown,
        }
    }

    pub fn is_healthy(&self) -> bool {
        let lock = self.cooldown_until.lock().unwrap();
        if let Some(until) = *lock {
            Instant::now() >= until
        } else {
            true
        }
    }

    pub fn record_error(&self, error: &ProviderError) {
        if error.is_cooldown_worthy() {
            let errs = self.consecutive_errors.fetch_add(1, Ordering::SeqCst) + 1;
            let multiplier = (1 << (errs.min(4) - 1)).max(1);
            let cooldown = self.base_cooldown * multiplier;
            *self.cooldown_until.lock().unwrap() = Some(Instant::now() + cooldown);
        }
    }

    pub fn record_success(&self) {
        self.consecutive_errors.store(0, Ordering::SeqCst);
        *self.cooldown_until.lock().unwrap() = None;
    }
}

/// Structured GUI element formatted for text-only model consumption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedElement {
    pub index: usize,
    pub control_type: String,
    pub name: String,
    pub bounds: (i32, i32, i32, i32),
    pub value: Option<String>,
    pub is_password: bool,
}

/// Formats indexed GUI elements as `[12] button "Send" (x,y,w,h)` with password redaction and size cap.
pub fn format_computer_use_elements_as_text(
    elements: &[IndexedElement],
    max_bytes: usize,
) -> String {
    let mut out = String::new();
    for el in elements {
        let (x, y, w, h) = el.bounds;
        let mut line = format!(
            "[{}] {} \"{}\" ({x},{y},{w},{h})",
            el.index, el.control_type, el.name
        );
        if el.is_password {
            line.push_str(" value=\"[REDACTED_PASSWORD]\"");
        } else if let Some(val) = &el.value {
            line.push_str(&format!(" value=\"{val}\""));
        }
        line.push('\n');

        if out.len() + line.len() > max_bytes {
            out.push_str("[... text observation capped]");
            break;
        }
        out.push_str(&line);
    }
    out
}

/// Ordered provider failover chain.
pub struct ProviderChain {
    providers: Vec<Arc<dyn ModelProvider>>,
    last_served: Arc<Mutex<Option<String>>>,
}

impl ProviderChain {
    pub fn new(providers: Vec<Arc<dyn ModelProvider>>) -> Self {
        Self {
            providers,
            last_served: Arc::new(Mutex::new(None)),
        }
    }

    pub fn last_served_backend(&self) -> Option<String> {
        self.last_served.lock().unwrap().clone()
    }

    pub async fn execute_with_failover(
        &self,
        request: &ModelRequest,
    ) -> Result<ModelResponse, ProviderError> {
        if self.providers.is_empty() {
            return Err(ProviderError::Other("Provider chain is empty".into()));
        }

        let mut last_err = ProviderError::Other("No eligible provider found in chain".into());

        for provider in &self.providers {
            if !provider.is_healthy() {
                warn!(
                    "Skipping provider {}/{} (currently in unhealthy cooldown)",
                    provider.provider_id(),
                    provider.model_name()
                );
                continue;
            }

            let caps = provider.capabilities();

            // Skip if audio is required but provider lacks audio support
            if request.audio_wav_bytes.is_some() && !caps.supports_audio {
                continue;
            }

            // Adapt vision request for text-only models
            let effective_request = if request.image_jpeg_bytes.is_some() && !caps.supports_vision {
                let obs_text = request
                    .text_observation
                    .as_deref()
                    .unwrap_or("[No text observation available]");
                let adapted_prompt = format!(
                    "{}\n\n[System note: Screen observation as text]:\n{}",
                    request.prompt, obs_text
                );
                let mut adapted = request.clone();
                adapted.prompt = adapted_prompt;
                // Crucial invariant: text-only models MUST receive zero image bytes!
                adapted.image_jpeg_bytes = None;
                adapted
            } else {
                request.clone()
            };

            match provider.generate(&effective_request).await {
                Ok(mut response) => {
                    provider.record_success();
                    let backend_id =
                        format!("{}/{}", provider.provider_id(), provider.model_name());
                    *self.last_served.lock().unwrap() = Some(backend_id.clone());
                    response.provider_id = provider.provider_id().to_string();
                    response.model_name = provider.model_name().to_string();
                    info!("Model request served by {}", backend_id);
                    return Ok(response);
                }
                Err(e) => {
                    warn!(
                        "Provider {}/{} failed: {:?}; failing over to next in chain",
                        provider.provider_id(),
                        provider.model_name(),
                        e
                    );
                    provider.record_error(&e);
                    last_err = e;
                }
            }
        }

        Err(last_err)
    }
}

/// In-memory mock provider for deterministic offline chain testing.
pub struct MockModelProvider {
    pub id: String,
    pub model: String,
    pub caps: ProviderCapabilities,
    pub health: ProviderHealthState,
    pub canned_responses: Mutex<Vec<Result<ModelResponse, ProviderError>>>,
    pub received_requests: Mutex<Vec<ModelRequest>>,
}

impl MockModelProvider {
    pub fn new(
        id: impl Into<String>,
        model: impl Into<String>,
        caps: ProviderCapabilities,
        responses: Vec<Result<ModelResponse, ProviderError>>,
    ) -> Self {
        Self {
            id: id.into(),
            model: model.into(),
            caps,
            health: ProviderHealthState::default(),
            canned_responses: Mutex::new(responses),
            received_requests: Mutex::new(Vec::new()),
        }
    }
}

#[async_trait]
impl ModelProvider for MockModelProvider {
    fn provider_id(&self) -> &str {
        &self.id
    }

    fn model_name(&self) -> &str {
        &self.model
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.caps
    }

    async fn generate(&self, request: &ModelRequest) -> Result<ModelResponse, ProviderError> {
        self.received_requests.lock().unwrap().push(request.clone());
        let mut list = self.canned_responses.lock().unwrap();
        if list.is_empty() {
            Ok(ModelResponse {
                text: "default-mock-response".into(),
                provider_id: self.id.clone(),
                model_name: self.model.clone(),
                used_fallback: false,
            })
        } else {
            list.remove(0)
        }
    }

    fn is_healthy(&self) -> bool {
        self.health.is_healthy()
    }

    fn record_error(&self, error: &ProviderError) {
        self.health.record_error(error);
    }

    fn record_success(&self) {
        self.health.record_success();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_failover_order() {
        // P1 fails with 500, P2 succeeds
        let p1 = Arc::new(MockModelProvider::new(
            "gemini-primary",
            "gemini-3.8-flash",
            ProviderCapabilities::multimodal(),
            vec![Err(ProviderError::ServerError(500, "Unavailable".into()))],
        ));
        let p2 = Arc::new(MockModelProvider::new(
            "gemini-primary",
            "gemini-3-flash-preview",
            ProviderCapabilities::multimodal(),
            vec![Ok(ModelResponse {
                text: "Success from secondary".into(),
                provider_id: "gemini-primary".into(),
                model_name: "gemini-3-flash-preview".into(),
                used_fallback: true,
            })],
        ));

        let chain = ProviderChain::new(vec![p1, p2]);
        let resp = chain
            .execute_with_failover(&ModelRequest::new_text("Hello"))
            .await
            .expect("Chain should succeed via failover");

        assert_eq!(resp.model_name, "gemini-3-flash-preview");
        assert_eq!(
            chain.last_served_backend().as_deref(),
            Some("gemini-primary/gemini-3-flash-preview")
        );
    }

    #[tokio::test]
    async fn test_cooldown_skips_failed_provider() {
        let p1 = Arc::new(MockModelProvider::new(
            "gemini-key1",
            "gemini-3.8-flash",
            ProviderCapabilities::multimodal(),
            vec![
                Err(ProviderError::QuotaExceeded("Quota 429".into())),
                Ok(ModelResponse {
                    text: "Should not be called while in cooldown".into(),
                    provider_id: "gemini-key1".into(),
                    model_name: "gemini-3.8-flash".into(),
                    used_fallback: false,
                }),
            ],
        ));
        let p2 = Arc::new(MockModelProvider::new(
            "gemini-key2",
            "gemini-3.8-flash",
            ProviderCapabilities::multimodal(),
            vec![
                Ok(ModelResponse {
                    text: "Key2 initial".into(),
                    provider_id: "gemini-key2".into(),
                    model_name: "gemini-3.8-flash".into(),
                    used_fallback: true,
                }),
                Ok(ModelResponse {
                    text: "Key2 subsequent".into(),
                    provider_id: "gemini-key2".into(),
                    model_name: "gemini-3.8-flash".into(),
                    used_fallback: true,
                }),
            ],
        ));

        let chain = ProviderChain::new(vec![
            Arc::clone(&p1) as Arc<dyn ModelProvider>,
            Arc::clone(&p2) as Arc<dyn ModelProvider>,
        ]);

        // First call triggers quota error on P1, falls back to P2
        let r1 = chain
            .execute_with_failover(&ModelRequest::new_text("Call 1"))
            .await
            .unwrap();
        assert_eq!(r1.provider_id, "gemini-key2");

        // Second call must skip P1 completely because P1 is in cooldown!
        assert!(
            !p1.is_healthy(),
            "P1 must report unhealthy due to quota error cooldown"
        );
        let r2 = chain
            .execute_with_failover(&ModelRequest::new_text("Call 2"))
            .await
            .unwrap();
        assert_eq!(r2.provider_id, "gemini-key2");
        assert_eq!(
            p1.received_requests.lock().unwrap().len(),
            1,
            "P1 must NOT have received second request!"
        );
    }

    #[tokio::test]
    async fn test_capability_skipping() {
        let text_provider = Arc::new(MockModelProvider::new(
            "text-gw",
            "gpt-4o-mini",
            ProviderCapabilities::text_only(),
            vec![Ok(ModelResponse {
                text: "text only response".into(),
                provider_id: "text-gw".into(),
                model_name: "gpt-4o-mini".into(),
                used_fallback: false,
            })],
        ));
        let audio_provider = Arc::new(MockModelProvider::new(
            "whisper-local",
            "whisper-base",
            ProviderCapabilities::audio_only(),
            vec![Ok(ModelResponse {
                text: "transcribed speech".into(),
                provider_id: "whisper-local".into(),
                model_name: "whisper-base".into(),
                used_fallback: false,
            })],
        ));

        let chain = ProviderChain::new(vec![text_provider, audio_provider]);
        let audio_req = ModelRequest {
            prompt: "Transcribe".into(),
            system_instruction: None,
            image_jpeg_bytes: None,
            audio_wav_bytes: Some(vec![1, 2, 3]),
            json_schema: None,
            temperature: None,
            max_tokens: None,
            text_observation: None,
        };

        // Audio request must skip text_provider and be served by audio_provider
        let res = chain.execute_with_failover(&audio_req).await.unwrap();
        assert_eq!(res.provider_id, "whisper-local");
    }

    #[tokio::test]
    async fn test_vision_to_text_conversion_and_zero_image_bytes_to_text_provider() {
        let text_provider = Arc::new(MockModelProvider::new(
            "freellmapi",
            "deepseek-chat",
            ProviderCapabilities::text_only(),
            vec![Ok(ModelResponse {
                text: r#"{"action":"click","x":100,"y":200}"#.into(),
                provider_id: "freellmapi".into(),
                model_name: "deepseek-chat".into(),
                used_fallback: true,
            })],
        ));

        let chain = ProviderChain::new(vec![Arc::clone(&text_provider) as Arc<dyn ModelProvider>]);

        let req = ModelRequest::new_text("Click Send button")
            .with_image(vec![0xFF, 0xD8, 0xFF, 0xE0]) // JPEG bytes
            .with_observation("[12] button \"Send\" (100,200,80,30)");

        let res = chain.execute_with_failover(&req).await.unwrap();
        assert_eq!(res.provider_id, "freellmapi");

        // Assert that the text-only provider received ZERO image bytes!
        let received = text_provider.received_requests.lock().unwrap();
        assert_eq!(received.len(), 1);
        assert!(
            received[0].image_jpeg_bytes.is_none(),
            "Crucial invariant: text-only provider must receive zero image bytes!"
        );
        assert!(
            received[0]
                .prompt
                .contains("[12] button \"Send\" (100,200,80,30)"),
            "Prompt must contain converted text observation"
        );
    }

    #[test]
    fn test_format_computer_use_elements_as_text_and_redaction() {
        let elements = vec![
            IndexedElement {
                index: 1,
                control_type: "Window".into(),
                name: "Login Window".into(),
                bounds: (0, 0, 800, 600),
                value: None,
                is_password: false,
            },
            IndexedElement {
                index: 2,
                control_type: "Edit".into(),
                name: "Username".into(),
                bounds: (100, 150, 200, 30),
                value: Some("syed@example.com".into()),
                is_password: false,
            },
            IndexedElement {
                index: 3,
                control_type: "Edit".into(),
                name: "Password".into(),
                bounds: (100, 200, 200, 30),
                value: Some("SuperSecret123!".into()),
                is_password: true, // MUST BE REDACTED
            },
            IndexedElement {
                index: 4,
                control_type: "Button".into(),
                name: "Send".into(),
                bounds: (100, 250, 80, 30),
                value: None,
                is_password: false,
            },
        ];

        let formatted = format_computer_use_elements_as_text(&elements, 4096);
        assert!(formatted.contains(r#"[4] Button "Send" (100,250,80,30)"#));
        assert!(formatted.contains(r#"value="syed@example.com""#));
        assert!(
            !formatted.contains("SuperSecret123!"),
            "Password must never appear in formatted text!"
        );
        assert!(formatted.contains(r#"value="[REDACTED_PASSWORD]""#));
    }
}
