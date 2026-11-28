//! Strongly-typed Gemini API client for Ruby Assistant.
//! Models: `gemini-3.8-flash` (generateContent, dictation, interactions), `gemini-3.8-live` (Live API).
//! Supports `thinkingConfig: { thinkingLevel: "low" }`.

pub mod chat_client;
pub mod dictation_client;
pub mod key_storage;
pub mod live_session;
pub mod openai_client;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use chat_client::{
    ChatClient, ChatMessage, ChatMessage as GeminiChatMessage, ChatRole,
    ChatRole as GeminiChatRole, ChatTurnResponse, GeminiChatClient, MockChatClient,
};
pub use dictation_client::{DictationClient, GeminiDictationClient, MockDictationClient};
pub use key_storage::{
    get_api_key_for_slot, get_dictation_api_key, get_gemini_api_key, set_api_key_for_slot,
    set_dictation_api_key, set_gemini_api_key, KeySlot,
};
pub use openai_client::OpenAiCompatDictationClient;

pub const MODEL_CHAT_FLASH: &str = "gemini-3.8-flash";
pub const MODEL_CHAT_FALLBACK: &str = "gemini-3.5-flash-lite";
pub const MODEL_LIVE_AUDIO: &str = "gemini-3.8-live";

/// Returns the appropriate `thinkingLevel` for short utility/dictation/routing Gemini calls.
/// `gemini-3.8-flash` does NOT support `"minimal"` and uses `"low"`;
/// `gemini-3.5-flash-lite` uses `"minimal"`. Never returns `"none"`.
pub fn thinking_level_for_model(model: &str) -> &'static str {
    let lower = model.trim().to_ascii_lowercase();
    if lower.contains("flash-lite") || lower.contains("3.5") {
        "minimal"
    } else {
        "low"
    }
}

/// Returns the appropriate `thinkingLevel` for primary/fallback chat turns.
/// `gemini-3.5-flash-lite` keeps `"minimal"`; `gemini-3.8-flash` respects `configured`
/// (`"low"`, `"medium"`, `"high"` — defaulting to `"high"`, never `"minimal"` or `"none"`).
pub fn thinking_level_for_chat(model: &str, configured: Option<&str>) -> &'static str {
    let lower = model.trim().to_ascii_lowercase();
    if lower.contains("flash-lite") || lower.contains("3.5") {
        return "minimal";
    }
    match configured.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("low") => "low",
        Some("medium") => "medium",
        _ => "high",
    }
}

/// Returns true when Gemini returns HTTP 400 `INVALID_ARGUMENT` mentioning `thinking`.
pub fn is_thinking_invalid_argument(status: u16, body: &str) -> bool {
    status == 400
        && body.contains("INVALID_ARGUMENT")
        && body.to_ascii_lowercase().contains("thinking")
}

#[derive(Debug, Error)]
pub enum GeminiError {
    #[error("Network error: {0}")]
    Network(String),
    #[error("API error: {0}")]
    Api(String),
    #[error("Authentication error: {0}")]
    Auth(String),
    #[error("Serialization error: {0}")]
    Serialization(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThinkingConfig {
    #[serde(rename = "thinkingLevel")]
    pub thinking_level: String, // "low", "medium", "high"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(rename = "thinkingConfig", skip_serializing_if = "Option::is_none")]
    pub thinking_config: Option<ThinkingConfig>,
}

#[async_trait]
pub trait LlmClient: Send + Sync {
    async fn generate_text(
        &self,
        prompt: &str,
        system_instruction: Option<&str>,
    ) -> Result<String, GeminiError>;
    async fn clean_dictation_audio(
        &self,
        audio_data: &[u8],
        mime_type: &str,
        foreground_app: &str,
    ) -> Result<String, GeminiError>;
}

/// Mock client for offline CI and integration testing.
pub struct MockLlmClient {
    pub canned_response: String,
}

impl MockLlmClient {
    pub fn new(canned_response: impl Into<String>) -> Self {
        Self {
            canned_response: canned_response.into(),
        }
    }
}

#[async_trait]
impl LlmClient for MockLlmClient {
    async fn generate_text(
        &self,
        _prompt: &str,
        _system_instruction: Option<&str>,
    ) -> Result<String, GeminiError> {
        Ok(self.canned_response.clone())
    }

    async fn clean_dictation_audio(
        &self,
        _audio_data: &[u8],
        _mime_type: &str,
        _foreground_app: &str,
    ) -> Result<String, GeminiError> {
        Ok(self.canned_response.clone())
    }
}
