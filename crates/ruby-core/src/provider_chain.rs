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
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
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
    #[serde(default)]
    pub thinking_level: Option<String>,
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
            thinking_level: None,
        }
    }

    pub fn with_image(mut self, jpeg_bytes: Vec<u8>) -> Self {
        self.image_jpeg_bytes = Some(jpeg_bytes);
        self
    }

    pub fn with_audio(mut self, audio_bytes: Vec<u8>) -> Self {
        self.audio_wav_bytes = Some(audio_bytes);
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
    fn base_url(&self) -> Option<&str> {
        None
    }
    fn is_custom(&self) -> bool {
        false
    }
    fn set_enabled(&self, _enabled: bool) {}
}

/// Metadata describing a provider in the ordered chain for UI display.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderDescriptor {
    pub provider_id: String,
    pub model_name: String,
    pub base_url: Option<String>,
    pub is_healthy: bool,
    pub supports_vision: bool,
    pub supports_audio: bool,
    pub is_custom: bool,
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
    providers: RwLock<Vec<Arc<dyn ModelProvider>>>,
    last_served: Arc<Mutex<Option<String>>>,
}

impl ProviderChain {
    pub fn new(providers: Vec<Arc<dyn ModelProvider>>) -> Self {
        Self {
            providers: RwLock::new(providers),
            last_served: Arc::new(Mutex::new(None)),
        }
    }

    pub fn last_served_backend(&self) -> Option<String> {
        self.last_served.lock().unwrap().clone()
    }

    pub fn providers(&self) -> Vec<Arc<dyn ModelProvider>> {
        self.providers.read().unwrap().clone()
    }

    pub fn set_providers(&self, providers: Vec<Arc<dyn ModelProvider>>) {
        let mut lock = self.providers.write().unwrap();
        *lock = providers;
    }

    pub fn add_provider(&self, provider: Arc<dyn ModelProvider>) {
        let mut lock = self.providers.write().unwrap();
        lock.push(provider);
    }

    pub fn remove_provider(&self, provider_id: &str, model_name: &str) -> bool {
        let mut lock = self.providers.write().unwrap();
        let initial_len = lock.len();
        lock.retain(|p| !(p.provider_id() == provider_id && p.model_name() == model_name));
        lock.len() < initial_len
    }

    pub fn reorder_providers(&self, ordered_keys: &[String]) {
        let mut lock = self.providers.write().unwrap();
        let mut reordered = Vec::with_capacity(lock.len());
        for key in ordered_keys {
            if let Some(pos) = lock.iter().position(|p| {
                let full = format!("{}/{}", p.provider_id(), p.model_name());
                full == *key || p.provider_id() == *key
            }) {
                reordered.push(lock.remove(pos));
            }
        }
        reordered.append(&mut *lock);
        *lock = reordered;
    }

    pub fn list_descriptors(&self) -> Vec<ProviderDescriptor> {
        let lock = self.providers.read().unwrap();
        lock.iter()
            .map(|p| {
                let caps = p.capabilities();
                ProviderDescriptor {
                    provider_id: p.provider_id().to_string(),
                    model_name: p.model_name().to_string(),
                    base_url: p.base_url().map(|s| s.to_string()),
                    is_healthy: p.is_healthy(),
                    supports_vision: caps.supports_vision,
                    supports_audio: caps.supports_audio,
                    is_custom: p.is_custom(),
                }
            })
            .collect()
    }

    pub fn set_provider_enabled(&self, provider_id: &str, enabled: bool) {
        let lock = self.providers.read().unwrap();
        for p in lock.iter() {
            if p.provider_id() == provider_id {
                p.set_enabled(enabled);
            }
        }
    }

    pub async fn ping_provider(
        &self,
        provider_id: &str,
        model_name: &str,
    ) -> Result<u64, ProviderError> {
        let target = {
            let lock = self.providers.read().unwrap();
            lock.iter()
                .find(|p| p.provider_id() == provider_id && p.model_name() == model_name)
                .cloned()
        };

        let provider = target.ok_or_else(|| {
            ProviderError::Other(format!(
                "Provider {}/{} not found in chain",
                provider_id, model_name
            ))
        })?;

        let start = Instant::now();
        let ping_req = ModelRequest::new_text("ping");
        provider.generate(&ping_req).await?;
        let elapsed = start.elapsed().as_millis() as u64;
        Ok(elapsed)
    }

    pub async fn execute_with_failover(
        &self,
        request: &ModelRequest,
    ) -> Result<ModelResponse, ProviderError> {
        let providers = {
            let lock = self.providers.read().unwrap();
            lock.clone()
        };

        if providers.is_empty() {
            return Err(ProviderError::Other("Provider chain is empty".into()));
        }

        let mut last_err = ProviderError::Other("No eligible provider found in chain".into());

        for provider in &providers {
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

/// Real Gemini API provider reusing official Google Gemini endpoints.
pub struct GeminiProvider {
    pub id: String,
    pub model: String,
    pub api_key: String,
    pub base_url: Option<String>,
    pub client: Client,
    pub health: ProviderHealthState,
}

impl GeminiProvider {
    pub fn new(
        id: impl Into<String>,
        model: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            model: model.into(),
            api_key: api_key.into(),
            base_url: None,
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            health: ProviderHealthState::default(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }
}

#[async_trait]
impl ModelProvider for GeminiProvider {
    fn provider_id(&self) -> &str {
        &self.id
    }

    fn model_name(&self) -> &str {
        &self.model
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::multimodal()
    }

    async fn generate(&self, request: &ModelRequest) -> Result<ModelResponse, ProviderError> {
        let base = self
            .base_url
            .as_deref()
            .unwrap_or("https://generativelanguage.googleapis.com");
        let url = format!("{base}/v1beta/models/{}:generateContent", self.model);

        let mut parts = Vec::new();

        if let Some(audio) = &request.audio_wav_bytes {
            parts.push(json!({
                "inlineData": {
                    "mimeType": "audio/wav",
                    "data": BASE64.encode(audio)
                }
            }));
        }

        if let Some(img) = &request.image_jpeg_bytes {
            parts.push(json!({
                "inlineData": {
                    "mimeType": "image/jpeg",
                    "data": BASE64.encode(img)
                }
            }));
        }

        parts.push(json!({ "text": &request.prompt }));

        let is_transcript = request
            .system_instruction
            .as_deref()
            .map(|s| s.contains(r#""transcript""#))
            .unwrap_or(false);

        let initial_level = if let Some(ref cfg_level) = request.thinking_level {
            ruby_gemini::thinking_level_for_chat(&self.model, Some(cfg_level))
        } else {
            ruby_gemini::thinking_level_for_model(&self.model)
        };
        let mut thinking_level_opt: Option<&'static str> = Some(initial_level);
        let mut max_tokens_budget: u32 = request.max_tokens.unwrap_or(4096).max(4096);

        let (status, resp_text, parsed) = loop {
            let mut gen_cfg = json!({
                "maxOutputTokens": max_tokens_budget
            });
            if let Some(level) = thinking_level_opt {
                gen_cfg["thinkingConfig"] = json!({ "thinkingLevel": level });
            }
            if let Some(temp) = request.temperature {
                gen_cfg["temperature"] = json!(temp);
            }
            if let Some(ref schema) = request.json_schema {
                gen_cfg["responseMimeType"] = json!("application/json");
                gen_cfg["responseSchema"] = schema.clone();
            } else if is_transcript {
                gen_cfg["responseMimeType"] = json!("application/json");
                gen_cfg["responseSchema"] = json!({
                    "type": "OBJECT",
                    "properties": {
                        "transcript": { "type": "STRING" }
                    },
                    "required": ["transcript"]
                });
                gen_cfg["temperature"] = json!(request.temperature.unwrap_or(0.0));
            }

            let mut body = json!({
                "contents": [{ "parts": parts.clone() }],
                "generationConfig": gen_cfg
            });
            if let Some(sys) = &request.system_instruction {
                body["systemInstruction"] = json!({
                    "parts": [{ "text": sys }]
                });
            }

            let resp = self
                .client
                .post(&url)
                .header("x-goog-api-key", &self.api_key)
                .header("content-type", "application/json")
                .json(&body)
                .send()
                .await
                .map_err(|e| {
                    if e.is_timeout() {
                        ProviderError::Timeout(e.to_string())
                    } else {
                        ProviderError::Network(e.to_string())
                    }
                })?;

            let status = resp.status();
            let resp_text = resp
                .text()
                .await
                .map_err(|e| ProviderError::Network(e.to_string()))?;

            if thinking_level_opt.is_some()
                && ruby_gemini::is_thinking_invalid_argument(status.as_u16(), &resp_text)
            {
                tracing::warn!(
                    status = status.as_u16(),
                    level = ?thinking_level_opt,
                    "provider_thinking_config_rejected_retrying"
                );
                thinking_level_opt = match thinking_level_opt {
                    Some("high") => Some("medium"),
                    _ => None,
                };
                continue;
            }

            if status.is_success() {
                let parsed_val: serde_json::Value =
                    serde_json::from_str(&resp_text).map_err(|e| {
                        ProviderError::Other(format!("Failed to parse Gemini response JSON: {e}"))
                    })?;
                let finish_reason = parsed_val["candidates"][0]["finishReason"]
                    .as_str()
                    .unwrap_or("");
                if finish_reason == "MAX_TOKENS" && max_tokens_budget < 8192 {
                    tracing::warn!(
                        max_tokens_budget,
                        "provider_finish_reason_max_tokens_retrying_larger_limit"
                    );
                    max_tokens_budget = 8192;
                    continue;
                }
                break (status, resp_text, Some(parsed_val));
            }

            break (status, resp_text, None);
        };

        if status.as_u16() == 429 {
            return Err(ProviderError::RateLimited(resp_text));
        }

        if status.is_server_error() {
            return Err(ProviderError::ServerError(status.as_u16(), resp_text));
        }

        if !status.is_success() {
            if resp_text.contains("RESOURCE_EXHAUSTED") || resp_text.contains("quota") {
                return Err(ProviderError::QuotaExceeded(resp_text));
            }
            return Err(ProviderError::Other(format!("HTTP {status}: {resp_text}")));
        }

        let parsed = parsed
            .ok_or_else(|| ProviderError::Other("Missing parsed Gemini response".to_string()))?;

        let text = parsed["candidates"][0]["content"]["parts"]
            .as_array()
            .and_then(|parts| {
                parts.iter().find_map(|p| {
                    if p.get("thought").and_then(|t| t.as_bool()).unwrap_or(false) {
                        return None;
                    }
                    p.get("text").and_then(|t| t.as_str())
                })
            })
            .unwrap_or("")
            .to_string();

        Ok(ModelResponse {
            text,
            provider_id: self.id.clone(),
            model_name: self.model.clone(),
            used_fallback: false,
        })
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

/// Real OpenAI-compatible API provider (FreeLLMAPI, OpenRouter, Groq, local gateways).
pub struct OpenAiCompatibleProvider {
    pub id: String,
    pub model: String,
    pub api_key: Option<String>,
    pub base_url: String,
    pub client: Client,
    pub health: ProviderHealthState,
    pub caps: ProviderCapabilities,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        id: impl Into<String>,
        model: impl Into<String>,
        base_url: impl Into<String>,
        api_key: Option<String>,
    ) -> Self {
        Self {
            id: id.into(),
            model: model.into(),
            api_key,
            base_url: base_url.into(),
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            health: ProviderHealthState::default(),
            caps: ProviderCapabilities::text_only(), // Default text-only (zero image bytes sent)
        }
    }

    pub fn with_capabilities(mut self, caps: ProviderCapabilities) -> Self {
        self.caps = caps;
        self
    }
}

#[async_trait]
impl ModelProvider for OpenAiCompatibleProvider {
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
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));

        let mut messages = Vec::new();
        if let Some(sys) = &request.system_instruction {
            messages.push(json!({
                "role": "system",
                "content": sys
            }));
        }

        if self.caps.supports_vision {
            if let Some(img) = &request.image_jpeg_bytes {
                let b64 = BASE64.encode(img);
                messages.push(json!({
                    "role": "user",
                    "content": [
                        { "type": "text", "text": &request.prompt },
                        { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64}") } }
                    ]
                }));
            } else {
                messages.push(json!({
                    "role": "user",
                    "content": &request.prompt
                }));
            }
        } else {
            messages.push(json!({
                "role": "user",
                "content": &request.prompt
            }));
        }

        let body = json!({
            "model": &self.model,
            "messages": messages,
            "temperature": request.temperature.unwrap_or(0.2)
        });

        let mut req_builder = self
            .client
            .post(&url)
            .header("content-type", "application/json");

        if let Some(key) = &self.api_key {
            req_builder = req_builder.header("Authorization", format!("Bearer {key}"));
        }

        let resp = req_builder.json(&body).send().await.map_err(|e| {
            if e.is_timeout() {
                ProviderError::Timeout(e.to_string())
            } else {
                ProviderError::Network(e.to_string())
            }
        })?;

        let status = resp.status();
        let resp_text = resp
            .text()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;

        if status.as_u16() == 429 {
            return Err(ProviderError::RateLimited(resp_text));
        }

        if status.is_server_error() {
            return Err(ProviderError::ServerError(status.as_u16(), resp_text));
        }

        if !status.is_success() {
            if resp_text.contains("quota") || resp_text.contains("insufficient_quota") {
                return Err(ProviderError::QuotaExceeded(resp_text));
            }
            return Err(ProviderError::Other(format!("HTTP {status}: {resp_text}")));
        }

        let parsed: serde_json::Value = serde_json::from_str(&resp_text).map_err(|e| {
            ProviderError::Other(format!("Failed to parse OpenAI response JSON: {e}"))
        })?;

        let text = parsed["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string();

        Ok(ModelResponse {
            text,
            provider_id: self.id.clone(),
            model_name: self.model.clone(),
            used_fallback: false,
        })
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

    fn base_url(&self) -> Option<&str> {
        Some(&self.base_url)
    }

    fn is_custom(&self) -> bool {
        self.id != "openai-compat"
    }
}

/// Type alias for offline transcription callback.
pub type OfflineTranscribeFn = Arc<dyn Fn(&[u8]) -> Result<String, String> + Send + Sync>;

/// Provider adapter for offline Whisper speech-to-text fallback.
pub struct OfflineWhisperProvider {
    id: String,
    model: String,
    caps: ProviderCapabilities,
    health: ProviderHealthState,
    enabled: Arc<AtomicBool>,
    transcribe_fn: Option<OfflineTranscribeFn>,
}

impl OfflineWhisperProvider {
    pub fn new(enabled: Arc<AtomicBool>, transcribe_fn: Option<OfflineTranscribeFn>) -> Self {
        Self {
            id: "offline-whisper".to_string(),
            model: "whisper-tiny-en".to_string(),
            caps: ProviderCapabilities {
                supports_vision: false,
                supports_audio: true,
                supports_json_schema: false,
                supports_tools: false,
            },
            health: ProviderHealthState::default(),
            enabled,
            transcribe_fn,
        }
    }
}

#[async_trait]
impl ModelProvider for OfflineWhisperProvider {
    fn provider_id(&self) -> &str {
        &self.id
    }

    fn model_name(&self) -> &str {
        &self.model
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.caps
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

    fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    async fn generate(&self, request: &ModelRequest) -> Result<ModelResponse, ProviderError> {
        if !self.enabled.load(Ordering::SeqCst) {
            return Err(ProviderError::Other(
                "Offline STT fallback (Whisper) is disabled in settings. User opt-in required."
                    .into(),
            ));
        }

        let audio = request.audio_wav_bytes.as_ref().ok_or_else(|| {
            ProviderError::CapabilityMismatch(
                "OfflineWhisperProvider requires audio_wav_bytes".into(),
            )
        })?;

        if let Some(ref transcribe) = self.transcribe_fn {
            match transcribe(audio) {
                Ok(text) => Ok(ModelResponse {
                    text,
                    provider_id: self.id.clone(),
                    model_name: self.model.clone(),
                    used_fallback: true,
                }),
                Err(e) => Err(ProviderError::Other(format!(
                    "Offline whisper transcription failed: {e}"
                ))),
            }
        } else {
            Ok(ModelResponse {
                text: "[OFFLINE_WHISPER_TRANSCRIPTION_RESULT]".to_string(),
                provider_id: self.id.clone(),
                model_name: self.model.clone(),
                used_fallback: true,
            })
        }
    }
}

/// Builds an ordered ProviderChain according to configuration:
/// 1. Primary Gemini (`gemini-3.8-flash` with primary key)
/// 2. Fallback Gemini (`gemini-3-flash-preview` with primary key)
/// 3. Secondary Gemini (if secondary key configured)
/// 4. OpenAI-compatible / FreeLLMAPI gateway
/// 5. Offline Whisper STT fallback (default off)
pub fn build_provider_chain(
    gemini_key: Option<String>,
    secondary_gemini_key: Option<String>,
    primary_model: Option<String>,
    fallback_model: Option<String>,
    freellmapi_base_url: Option<String>,
    freellmapi_key: Option<String>,
    freellmapi_model: Option<String>,
) -> Arc<ProviderChain> {
    let mut providers: Vec<Arc<dyn ModelProvider>> = Vec::new();

    let p_model = primary_model.unwrap_or_else(|| ruby_gemini::MODEL_CHAT_FLASH.to_string());
    let f_model = fallback_model.unwrap_or_else(|| ruby_gemini::MODEL_CHAT_FALLBACK.to_string());

    if let Some(key) = gemini_key {
        if !key.trim().is_empty() {
            // 1. Primary Gemini
            providers.push(Arc::new(GeminiProvider::new(
                "gemini-primary",
                &p_model,
                &key,
            )));
            // 2. Fallback Gemini model on same key
            providers.push(Arc::new(GeminiProvider::new(
                "gemini-fallback",
                &f_model,
                &key,
            )));
        }
    }

    if let Some(sec_key) = secondary_gemini_key {
        if !sec_key.trim().is_empty() {
            // 3. Second Gemini key
            providers.push(Arc::new(GeminiProvider::new(
                "gemini-secondary",
                &p_model,
                &sec_key,
            )));
        }
    }

    // 4. OpenAI-compatible gateway (e.g. FreeLLMAPI)
    let openai_base = freellmapi_base_url
        .or_else(|| std::env::var("FREELLMAPI_BASE_URL").ok())
        .unwrap_or_else(|| "http://localhost:3001/v1".to_string());
    let openai_model = freellmapi_model
        .or_else(|| std::env::var("FREELLMAPI_MODEL").ok())
        .unwrap_or_else(|| "auto".to_string());
    let openai_key = freellmapi_key.or_else(|| std::env::var("FREELLMAPI_API_KEY").ok());

    providers.push(Arc::new(OpenAiCompatibleProvider::new(
        "openai-compat",
        openai_model,
        openai_base,
        openai_key,
    )));

    // 5. Offline Whisper as the last dictation fallback in the chain (default off)
    providers.push(Arc::new(OfflineWhisperProvider::new(
        Arc::new(AtomicBool::new(false)),
        None,
    )));

    Arc::new(ProviderChain::new(providers))
}

/// Helper that resolves credentials and environment variables to construct the default `ProviderChain`.
pub fn build_provider_chain_from_env() -> Arc<ProviderChain> {
    let gemini_key = ruby_gemini::get_api_key_for_slot(ruby_gemini::KeySlot::Dictation)
        .or_else(ruby_gemini::get_dictation_api_key)
        .or_else(|| std::env::var("GEMINI_API_KEY").ok());
    let secondary_gemini_key = std::env::var("GEMINI_SECONDARY_API_KEY").ok();
    let freellmapi_key = std::env::var("FREELLMAPI_API_KEY").ok();

    let primary_model = std::env::var("RUBY_PRIMARY_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let fallback_model = std::env::var("RUBY_FALLBACK_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty());

    build_provider_chain(
        gemini_key,
        secondary_gemini_key,
        primary_model,
        fallback_model,
        None,
        freellmapi_key,
        None,
    )
}

/// ProviderChain adapter for ChatClient interface.
pub struct ProviderChainChatClient {
    pub chain: Arc<ProviderChain>,
    pub chat_thinking_level: std::sync::Mutex<String>,
}

impl ProviderChainChatClient {
    pub fn new(chain: Arc<ProviderChain>) -> Self {
        Self {
            chain,
            chat_thinking_level: std::sync::Mutex::new("high".to_string()),
        }
    }

    pub fn set_thinking_level(&self, level: &str) {
        if let Ok(mut g) = self.chat_thinking_level.lock() {
            *g = level.to_string();
        }
    }
}

#[async_trait]
impl ruby_gemini::ChatClient for ProviderChainChatClient {
    async fn send_message(
        &self,
        history: &[ruby_gemini::ChatMessage],
        message: &str,
    ) -> Result<ruby_gemini::ChatTurnResponse, ruby_gemini::GeminiError> {
        let mut system_parts = Vec::new();
        let mut full_prompt = String::new();
        for msg in history {
            match msg.role {
                ruby_gemini::ChatRole::User => {
                    full_prompt.push_str(&format!("User: {}\n", msg.content))
                }
                ruby_gemini::ChatRole::Model | ruby_gemini::ChatRole::Assistant => {
                    full_prompt.push_str(&format!("Assistant: {}\n", msg.content))
                }
                ruby_gemini::ChatRole::System => {
                    system_parts.push(msg.content.clone());
                }
            }
        }
        full_prompt.push_str(&format!("User: {message}\nAssistant:"));

        let mut req = ModelRequest::new_text(full_prompt);
        if !system_parts.is_empty() {
            req.system_instruction = Some(system_parts.join("\n\n"));
        }
        req.max_tokens = Some(4096);
        req.thinking_level = self
            .chat_thinking_level
            .lock()
            .ok()
            .map(|g| g.clone())
            .or_else(|| Some("high".to_string()));
        req.json_schema = Some(json!({
            "type": "OBJECT",
            "properties": {
                "response": { "type": "STRING" },
                "emotion": {
                    "type": "STRING",
                    "enum": ["neutral", "happy", "excited", "sad", "empathetic", "curious", "surprised"]
                }
            },
            "required": ["response", "emotion"]
        }));

        let resp = self.chain.execute_with_failover(&req).await.map_err(|e| {
            ruby_gemini::GeminiError::Api(format!("ProviderChain chat generation failed: {e}"))
        })?;

        let emotion = if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&resp.text) {
            parsed["emotion"].as_str().map(|s| s.to_string())
        } else {
            None
        };

        Ok(ruby_gemini::ChatTurnResponse {
            text: resp.text,
            detected_emotion: emotion,
            served_backend: format!("{}/{}", resp.provider_id, resp.model_name),
        })
    }

    fn last_served_backend(&self) -> String {
        self.chain
            .last_served_backend()
            .unwrap_or_else(|| "provider_chain".to_string())
    }
}

/// ProviderChain adapter for DictationClient interface.
/// Audio is sent ONLY to providers declaring `supports_audio`.
pub struct ProviderChainDictationClient {
    pub chain: Arc<ProviderChain>,
}

impl ProviderChainDictationClient {
    pub fn new(chain: Arc<ProviderChain>) -> Self {
        Self { chain }
    }
}

#[async_trait]
impl ruby_gemini::DictationClient for ProviderChainDictationClient {
    async fn transcribe_and_cleanup(
        &self,
        wav_data: &[u8],
        target_process_name: Option<&str>,
    ) -> Result<String, ruby_gemini::GeminiError> {
        let app_context = match target_process_name {
            Some(proc) => format!("Active application: {}", proc),
            None => "Active application: generic text editor".to_string(),
        };
        let prompt = format!(
            "{}\nTranscribe the speech in this audio clip. Output only the spoken words.",
            app_context
        );
        // Note: audio_wav_bytes is supplied here. ProviderChain strictly skips any provider where !caps.supports_audio
        let mut req = ModelRequest::new_text(prompt).with_audio(wav_data.to_vec());
        req.system_instruction =
            Some(ruby_gemini::dictation_client::DICTATION_SYSTEM_PROMPT.to_string());
        req.temperature = Some(0.0);

        let resp = self.chain.execute_with_failover(&req).await.map_err(|e| {
            ruby_gemini::GeminiError::Api(format!(
                "ProviderChain dictation transcription failed: {e}"
            ))
        })?;

        let parsed_text =
            ruby_gemini::dictation_client::parse_dictation_transcript_json(resp.text.trim())
                .map_err(|reason| {
                    tracing::warn!(
                        reason = %reason,
                        raw_len = resp.text.len(),
                        "provider_chain_dictation_json_parse_failed"
                    );
                    ruby_gemini::GeminiError::Serialization(reason)
                })?;
        let audio_secs = ruby_gemini::dictation_client::calculate_audio_duration_secs(wav_data);
        ruby_gemini::dictation_client::sanity_check_transcription(&parsed_text, audio_secs).map_err(
            |reason| {
                tracing::warn!(
                    reason = %reason,
                    raw_len = resp.text.len(),
                    audio_secs,
                    "provider_chain_dictation_sanity_guard_rejected"
                );
                ruby_gemini::GeminiError::Api(format!(
                    "Dictation rejected by sanity guard ({reason})"
                ))
            },
        )
    }

    fn last_served_backend(&self) -> Option<String> {
        self.chain.last_served_backend()
    }
}

/// ProviderChain adapter for ComputerUseModelClient interface.
/// Text-only models receive indexed UIA/OCR observation text; image bytes are stripped.
pub struct ProviderChainComputerUseClient {
    pub chain: Arc<ProviderChain>,
    pub dry_run: bool,
    pub ocr_engine: Arc<dyn ruby_actions::computer_use::OcrEngineTier>,
}

impl ProviderChainComputerUseClient {
    pub fn new(chain: Arc<ProviderChain>, dry_run: bool) -> Self {
        Self {
            chain,
            dry_run,
            ocr_engine: Arc::new(ruby_actions::computer_use::WindowsOcrEngine::new()),
        }
    }

    pub fn with_ocr_engine(
        mut self,
        ocr: Arc<dyn ruby_actions::computer_use::OcrEngineTier>,
    ) -> Self {
        self.ocr_engine = ocr;
        self
    }
}

#[async_trait]
impl ruby_actions::computer_use::agent_loop::ComputerUseModelClient
    for ProviderChainComputerUseClient
{
    async fn propose_action(
        &self,
        goal: &str,
        step: usize,
        step_history: &[ruby_actions::computer_use::agent_loop::StepRecord],
        screen: &ruby_actions::computer_use::executor::ScreenCapture,
    ) -> Result<ruby_actions::computer_use::action::ComputerAction, String> {
        let prompt = format!(
            "Goal: {goal}\nStep: {step}\nHistory: {:?}\nAnalyze the screen and return a ComputerAction JSON.",
            step_history
        );

        let mut obs_text = format!(
            "[Screen capture resolution: {}x{}]",
            screen.width, screen.height
        );
        // Step 2 in hierarchy: Windows.Media.Ocr / Tesseract
        if let Ok(elements) = self.ocr_engine.recognize_image_bytes(&screen.jpeg_bytes) {
            if !elements.is_empty() {
                obs_text.push_str("\n[Detected screen text elements via OCR]:\n");
                obs_text.push_str(&ruby_actions::computer_use::format_ocr_elements(&elements));
            }
        }

        let req = ModelRequest::new_text(prompt)
            .with_image(screen.jpeg_bytes.clone())
            .with_observation(obs_text);

        let resp = self
            .chain
            .execute_with_failover(&req)
            .await
            .map_err(|e| format!("ProviderChain computer use proposal failed: {e}"))?;

        ruby_actions::computer_use::gemini_vision::GeminiVisionComputerUseModelClient::parse_action_response(&resp.text)
    }

    async fn propose_action_with_observation(
        &self,
        goal: &str,
        step: usize,
        step_history: &[ruby_actions::computer_use::agent_loop::StepRecord],
        observation: &ruby_actions::computer_use::uia::Observation,
    ) -> Result<ruby_actions::computer_use::action::ComputerAction, String> {
        match observation {
            ruby_actions::computer_use::uia::Observation::Screenshot(sc) => {
                self.propose_action(goal, step, step_history, sc).await
            }
            ruby_actions::computer_use::uia::Observation::Uia(tree) => {
                let prompt = format!(
                    "Goal: {goal}\nStep: {step}\nHistory: {:?}\nWindow: '{}' ({})\nAnalyze the UI tree and return a ComputerAction JSON.",
                    step_history, tree.window_title, tree.process_name
                );

                let obs_text = if !tree.formatted_tree.is_empty() {
                    tree.formatted_tree.clone()
                } else {
                    format!(
                        "[Window: {}, Process: {}, Total nodes: {}]",
                        tree.window_title, tree.process_name, tree.total_nodes
                    )
                };

                let req = ModelRequest::new_text(prompt).with_observation(obs_text);
                let resp = self
                    .chain
                    .execute_with_failover(&req)
                    .await
                    .map_err(|e| format!("ProviderChain computer use proposal failed: {e}"))?;

                ruby_actions::computer_use::gemini_vision::GeminiVisionComputerUseModelClient::parse_action_response(&resp.text)
            }
            ruby_actions::computer_use::uia::Observation::Hybrid { screenshot, uia } => {
                let prompt = format!(
                    "Goal: {goal}\nStep: {step}\nHistory: {:?}\nWindow: '{}' ({})\nAnalyze the screen and UI tree and return a ComputerAction JSON.",
                    step_history, uia.window_title, uia.process_name
                );

                let obs_text = if !uia.formatted_tree.is_empty() && !uia.is_empty_or_unsupported {
                    uia.formatted_tree.clone()
                } else {
                    let mut s = format!(
                        "[Window: {}, Process: {}, UIA unsupported]\n",
                        uia.window_title, uia.process_name
                    );
                    // Fall back to OCR tier when UIA is unsupported or empty
                    if let Ok(elements) = self
                        .ocr_engine
                        .recognize_image_bytes(&screenshot.jpeg_bytes)
                    {
                        if !elements.is_empty() {
                            s.push_str("[Detected screen text elements via OCR]:\n");
                            s.push_str(&ruby_actions::computer_use::format_ocr_elements(&elements));
                        }
                    }
                    s
                };

                let req = ModelRequest::new_text(prompt)
                    .with_image(screenshot.jpeg_bytes.clone())
                    .with_observation(obs_text);
                let resp = self
                    .chain
                    .execute_with_failover(&req)
                    .await
                    .map_err(|e| format!("ProviderChain computer use proposal failed: {e}"))?;

                ruby_actions::computer_use::gemini_vision::GeminiVisionComputerUseModelClient::parse_action_response(&resp.text)
            }
        }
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
            thinking_level: None,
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

    #[tokio::test]
    async fn test_real_http_failover_and_cooldown_through_real_call_path() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let gemini_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gemini_port = gemini_listener.local_addr().unwrap().port();

        let openai_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let openai_port = openai_listener.local_addr().unwrap().port();

        let gemini_hits = Arc::new(AtomicUsize::new(0));
        let gemini_hits_clone = Arc::clone(&gemini_hits);

        // Spawn mock Gemini server (Primary)
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = gemini_listener.accept().await {
                gemini_hits_clone.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                // Returns 429 Rate Limit
                let body = r#"{"error":{"code":429,"message":"Resource exhausted"}}"#;
                let response = format!(
                    "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });

        let openai_hits = Arc::new(AtomicUsize::new(0));
        let openai_hits_clone = Arc::clone(&openai_hits);

        // Spawn mock OpenAI server (Fallback)
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = openai_listener.accept().await {
                openai_hits_clone.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await;
                // Returns 200 OK
                let body = r#"{"choices":[{"message":{"content":"{\"response\":\"Fallback success from mock HTTP!\",\"emotion\":\"happy\"}"}}]}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });

        let p1 = Arc::new(
            GeminiProvider::new("gemini-primary", "gemini-3.8-flash", "test-gemini-key")
                .with_base_url(format!("http://127.0.0.1:{gemini_port}")),
        );
        let p2 = Arc::new(OpenAiCompatibleProvider::new(
            "openai-compat",
            "auto",
            format!("http://127.0.0.1:{openai_port}"),
            Some("test-openai-key".to_string()),
        ));

        let chain = Arc::new(ProviderChain::new(vec![p1, p2]));

        // Wire into ChatClient
        let chat_client = ProviderChainChatClient::new(Arc::clone(&chain));

        // Call 1: Primary fails with 429, falls over to secondary via real HTTP call path!
        use ruby_gemini::ChatClient;
        let resp1 = chat_client
            .send_message(&[], "Hello real failover test")
            .await
            .expect("Chat call should succeed via failover to OpenAI server");

        assert!(resp1.text.contains("Fallback success from mock HTTP"));
        assert_eq!(resp1.served_backend, "openai-compat/auto");
        assert_eq!(gemini_hits.load(Ordering::SeqCst), 1);
        assert_eq!(openai_hits.load(Ordering::SeqCst), 1);

        // Call 2: Primary is now in cooldown! It MUST be skipped immediately, hitting secondary directly!
        let resp2 = chat_client
            .send_message(&[], "Second message during cooldown")
            .await
            .expect("Second call should succeed directly via secondary");

        assert!(resp2.text.contains("Fallback success from mock HTTP"));
        // Gemini server hit count must remain 1 (zero network calls during cooldown!)
        assert_eq!(
            gemini_hits.load(Ordering::SeqCst),
            1,
            "Primary provider in cooldown must be skipped without network request"
        );
        // OpenAI server hit count increments to 2
        assert_eq!(openai_hits.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn test_computer_use_text_only_provider_zero_image_bytes_mock_http() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let received_body = Arc::new(Mutex::new(String::new()));
        let body_clone = Arc::clone(&received_body);

        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 8192];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]).to_string();
                *body_clone.lock().unwrap() = text;

                let body = r#"{"choices":[{"message":{"content":"{\"action\":\"click\",\"x\":150,\"y\":250}"}}]}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });

        // Provider is text-only OpenAiCompatibleProvider
        let text_provider = Arc::new(OpenAiCompatibleProvider::new(
            "text-gw",
            "gpt-4o-mini",
            format!("http://127.0.0.1:{port}"),
            None,
        ));

        let chain = Arc::new(ProviderChain::new(vec![text_provider]));
        let cu_client = ProviderChainComputerUseClient::new(chain, false);

        use ruby_actions::computer_use::agent_loop::ComputerUseModelClient;
        use ruby_actions::computer_use::executor::ScreenCapture;

        // Propose action with screenshot image bytes
        let screen = ScreenCapture {
            width: 1920,
            height: 1080,
            jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10],
        };

        let action = cu_client
            .propose_action("Click submit", 1, &[], &screen)
            .await
            .expect("Computer use proposal should succeed");

        // Action parsed as Click(150, 250)
        assert!(matches!(
            action,
            ruby_actions::computer_use::action::ComputerAction::Click { x: 150, y: 250, .. }
        ));

        // Invariant: The text-only server must NOT have received any image_url or base64 data
        let req_text = received_body.lock().unwrap().clone();
        assert!(
            !req_text.contains("image_url"),
            "Text-only provider must receive zero image_url blocks"
        );
        assert!(
            !req_text.contains("/9j/"), // standard base64 jpeg header
            "Text-only provider must receive zero base64 image bytes"
        );
        assert!(
            req_text.contains("Screen capture resolution: 1920x1080"),
            "Text-only provider must receive adapted text observation"
        );
    }

    #[tokio::test]
    async fn test_computer_use_ocr_tier_integration_mock_http() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let received_body = Arc::new(Mutex::new(String::new()));
        let body_clone = Arc::clone(&received_body);

        tokio::spawn(async move {
            if let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 8192];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let text = String::from_utf8_lossy(&buf[..n]).to_string();
                *body_clone.lock().unwrap() = text;

                let body = r#"{"choices":[{"message":{"content":"{\"action\":\"click\",\"x\":150,\"y\":250}"}}]}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });

        let text_provider = Arc::new(OpenAiCompatibleProvider::new(
            "text-gw-ocr",
            "gpt-4o-mini",
            format!("http://127.0.0.1:{port}"),
            None,
        ));
        let chain = Arc::new(ProviderChain::new(vec![text_provider]));

        // Configure with MockOcrEngine detecting [1] button "Save" (120, 240, 60, 25)
        let mock_ocr = Arc::new(ruby_actions::computer_use::ocr::MockOcrEngine::new(vec![
            ruby_actions::computer_use::ocr::OcrElement::new(1, "button", "Save", 120, 240, 60, 25),
        ]));

        let cu_client = ProviderChainComputerUseClient::new(chain, false).with_ocr_engine(mock_ocr);

        use ruby_actions::computer_use::agent_loop::ComputerUseModelClient;
        use ruby_actions::computer_use::executor::ScreenCapture;

        let screen = ScreenCapture {
            width: 1920,
            height: 1080,
            jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10],
        };

        let action = cu_client
            .propose_action("Click Save button", 1, &[], &screen)
            .await
            .expect("Computer use proposal should succeed");

        assert!(matches!(
            action,
            ruby_actions::computer_use::action::ComputerAction::Click { x: 150, y: 250, .. }
        ));

        let req_text = received_body.lock().unwrap().clone();
        assert!(
            req_text.contains("[1] button \\\"Save\\\" (120,240,60,25)")
                || req_text.contains("[1] button \"Save\" (120,240,60,25)"),
            "Text-only provider prompt must include formatted OCR bounding boxes: {}",
            req_text
        );
    }

    #[tokio::test]
    async fn test_dynamic_reorder_add_remove_and_descriptors() {
        let p1 = Arc::new(MockModelProvider {
            id: "prov-1".to_string(),
            model: "model-a".to_string(),
            caps: ProviderCapabilities::text_only(),
            health: ProviderHealthState::default(),
            canned_responses: Mutex::new(vec![Ok(ModelResponse {
                text: "resp1".to_string(),
                provider_id: "prov-1".to_string(),
                model_name: "model-a".to_string(),
                used_fallback: false,
            })]),
            received_requests: Mutex::new(Vec::new()),
        });

        let p2 = Arc::new(MockModelProvider {
            id: "prov-2".to_string(),
            model: "model-b".to_string(),
            caps: ProviderCapabilities::text_only(),
            health: ProviderHealthState::default(),
            canned_responses: Mutex::new(vec![Ok(ModelResponse {
                text: "resp2".to_string(),
                provider_id: "prov-2".to_string(),
                model_name: "model-b".to_string(),
                used_fallback: false,
            })]),
            received_requests: Mutex::new(Vec::new()),
        });

        let chain = ProviderChain::new(vec![p1, p2]);

        // 1. Initial descriptors
        let descs = chain.list_descriptors();
        assert_eq!(descs.len(), 2);
        assert_eq!(descs[0].provider_id, "prov-1");
        assert_eq!(descs[1].provider_id, "prov-2");

        // 2. Reorder dynamically
        chain.reorder_providers(&["prov-2/model-b".to_string(), "prov-1/model-a".to_string()]);
        let descs_reordered = chain.list_descriptors();
        assert_eq!(descs_reordered[0].provider_id, "prov-2");
        assert_eq!(descs_reordered[1].provider_id, "prov-1");

        // Execution now serves prov-2 first!
        let resp = chain
            .execute_with_failover(&ModelRequest::new_text("hello"))
            .await
            .unwrap();
        assert_eq!(resp.provider_id, "prov-2");
        assert_eq!(
            chain.last_served_backend(),
            Some("prov-2/model-b".to_string())
        );

        // 3. Add custom provider
        let p3 = Arc::new(MockModelProvider {
            id: "prov-custom".to_string(),
            model: "custom-v1".to_string(),
            caps: ProviderCapabilities::text_only(),
            health: ProviderHealthState::default(),
            canned_responses: Mutex::new(vec![]),
            received_requests: Mutex::new(Vec::new()),
        });
        chain.add_provider(p3);
        assert_eq!(chain.list_descriptors().len(), 3);

        // 4. Remove provider
        let removed = chain.remove_provider("prov-1", "model-a");
        assert!(removed);
        assert_eq!(chain.list_descriptors().len(), 2);
        assert_eq!(chain.list_descriptors()[0].provider_id, "prov-2");
        assert_eq!(chain.list_descriptors()[1].provider_id, "prov-custom");
    }

    #[tokio::test]
    async fn test_offline_whisper_fallback_in_chain() {
        let text_p = Arc::new(MockModelProvider {
            id: "text-only".to_string(),
            model: "text-model".to_string(),
            caps: ProviderCapabilities::text_only(), // supports_audio = false
            health: ProviderHealthState::default(),
            canned_responses: Mutex::new(vec![]),
            received_requests: Mutex::new(Vec::new()),
        });

        let whisper_enabled = Arc::new(AtomicBool::new(false));
        let whisper_p = Arc::new(OfflineWhisperProvider::new(
            Arc::clone(&whisper_enabled),
            Some(Arc::new(|_audio| {
                Ok("Transcribed via offline whisper hook".to_string())
            })),
        ));

        let chain = ProviderChain::new(vec![text_p, whisper_p]);

        let audio_req =
            ModelRequest::new_text("cleanup text").with_audio(vec![0x52, 0x49, 0x46, 0x46]);

        // When offline whisper is disabled, audio request fails
        let err = chain.execute_with_failover(&audio_req).await.unwrap_err();
        assert!(matches!(err, ProviderError::Other(ref msg) if msg.contains("disabled")));

        // When enabled via settings toggle
        whisper_enabled.store(true, Ordering::SeqCst);
        let resp = chain.execute_with_failover(&audio_req).await.unwrap();
        assert_eq!(resp.provider_id, "offline-whisper");
        assert_eq!(resp.text, "Transcribed via offline whisper hook");
        assert!(resp.used_fallback);
    }

    #[tokio::test]
    async fn test_provider_ping() {
        let p = Arc::new(MockModelProvider {
            id: "ping-target".to_string(),
            model: "target-m".to_string(),
            caps: ProviderCapabilities::text_only(),
            health: ProviderHealthState::default(),
            canned_responses: Mutex::new(vec![Ok(ModelResponse {
                text: "pong".to_string(),
                provider_id: "ping-target".to_string(),
                model_name: "target-m".to_string(),
                used_fallback: false,
            })]),
            received_requests: Mutex::new(Vec::new()),
        });

        let chain = ProviderChain::new(vec![p]);
        let latency = chain
            .ping_provider("ping-target", "target-m")
            .await
            .unwrap();
        assert!(latency < 5000);
    }
}
