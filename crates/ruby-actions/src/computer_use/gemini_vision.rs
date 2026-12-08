//! Gemini Vision Computer Use Client with Primary -> Fallback Routing and FreeLLMAPI Protection.
//! Implements multimodal reasoning over screen captures.
//!
//! Enforces:
//! 1. Primary: gemini-3.8-flash (fast, high-resolution visual grounding)
//! 2. Fallback: gemini-3-flash-preview
//! 3. Third-party FreeLLMAPI fallback:
//!    - OFF unless allow_third_party_fallback == true
//!    - Per-task explicit confirmation requirement stating screenshots leave the machine
//!    - If not explicitly confirmed, returns Err and refuses third-party call.

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tracing::{info, warn};

use super::action::ComputerAction;
use super::agent_loop::{ComputerUseModelClient, StepRecord};
use super::executor::ScreenCapture;
use super::uia::Observation;

pub struct GeminiVisionComputerUseModelClient {
    pub primary_model: String,
    pub fallback_model: String,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub allow_third_party_fallback: bool,
    pub freellmapi_base_url: String,
    pub freellmapi_api_key: Option<String>,
    pub third_party_export_confirmed: Arc<AtomicBool>,
    pub client: reqwest::Client,
}

impl GeminiVisionComputerUseModelClient {
    pub fn new(
        primary_model: impl Into<String>,
        fallback_model: impl Into<String>,
        api_key: Option<String>,
        allow_third_party: bool,
    ) -> Self {
        let freellmapi_api_key = std::env::var("FREELLMAPI_API_KEY").ok();
        let freellmapi_base_url = std::env::var("FREELLMAPI_BASE_URL")
            .unwrap_or_else(|_| "http://localhost:3001/v1".to_string());

        Self {
            primary_model: primary_model.into(),
            fallback_model: fallback_model.into(),
            api_key,
            base_url: None,
            allow_third_party_fallback: allow_third_party,
            freellmapi_base_url,
            freellmapi_api_key,
            third_party_export_confirmed: Arc::new(AtomicBool::new(false)),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .build()
                .unwrap_or_default(),
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    pub fn confirm_third_party_export(&self) {
        self.third_party_export_confirmed
            .store(true, Ordering::SeqCst);
    }

    pub fn parse_action_response(response_text: &str) -> Result<ComputerAction, String> {
        let trimmed = response_text.trim();
        let clean = if let Some(stripped) = trimmed.strip_prefix("```json") {
            stripped.strip_suffix("```").unwrap_or(stripped).trim()
        } else if let Some(stripped) = trimmed.strip_prefix("```") {
            stripped.strip_suffix("```").unwrap_or(stripped).trim()
        } else {
            trimmed
        };

        if let Ok(act) = serde_json::from_str::<ComputerAction>(clean) {
            return Ok(act);
        }

        // Try extracting JSON object {...}
        if let (Some(s), Some(e)) = (clean.find('{'), clean.rfind('}')) {
            if s < e {
                if let Ok(act) = serde_json::from_str::<ComputerAction>(&clean[s..=e]) {
                    return Ok(act);
                }
            }
        }

        Err(format!(
            "Could not parse ComputerAction from response: {trimmed}"
        ))
    }

    async fn execute_gemini_or_fallback(
        &self,
        gemini_payload: &serde_json::Value,
        openai_messages: &[serde_json::Value],
    ) -> Result<ComputerAction, String> {
        // 1. Try Primary model
        if let Some(key) = &self.api_key {
            let base = self
                .base_url
                .clone()
                .unwrap_or_else(|| "https://generativelanguage.googleapis.com/v1beta".to_string());
            let url = format!("{base}/models/{}:generateContent", self.primary_model);

            let primary_res = self
                .client
                .post(&url)
                .header("x-goog-api-key", key)
                .json(gemini_payload)
                .send()
                .await;
            match primary_res {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(body) = resp.json::<serde_json::Value>().await {
                        let text = ruby_gemini::chat_client::extract_non_thought_text(&body);
                        if !text.trim().is_empty() {
                            return Self::parse_action_response(&text);
                        }
                    }
                }
                Ok(resp) => {
                    warn!(
                        "Primary model ({}) returned error status {}",
                        self.primary_model,
                        resp.status()
                    );
                }
                Err(e) => {
                    warn!(
                        "Primary model ({}) network error: {}",
                        self.primary_model, e
                    );
                }
            }

            // 2. Try Fallback model
            info!("Falling back to secondary model: {}", self.fallback_model);
            let fallback_url = format!("{base}/models/{}:generateContent", self.fallback_model);
            let fallback_res = self
                .client
                .post(&fallback_url)
                .header("x-goog-api-key", key)
                .json(gemini_payload)
                .send()
                .await;
            match fallback_res {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(body) = resp.json::<serde_json::Value>().await {
                        let text = ruby_gemini::chat_client::extract_non_thought_text(&body);
                        if !text.trim().is_empty() {
                            return Self::parse_action_response(&text);
                        }
                    }
                }
                Ok(resp) => {
                    warn!(
                        "Fallback model ({}) returned error status {}",
                        self.fallback_model,
                        resp.status()
                    );
                }
                Err(e) => {
                    warn!(
                        "Fallback model ({}) network error: {}",
                        self.fallback_model, e
                    );
                }
            }
        }

        // 3. Third-party FreeLLMAPI Fallback
        if self.allow_third_party_fallback {
            if !self.third_party_export_confirmed.load(Ordering::SeqCst) {
                return Err(
                    "Third-party FreeLLMAPI fallback requires explicit per-task confirmation: \
                    screenshots and screen content will leave your machine to third-party endpoint."
                        .to_string(),
                );
            }

            info!(
                "Routing Computer Use vision request to third-party FreeLLMAPI: {}",
                self.freellmapi_base_url
            );
            let openai_payload = json!({
                "model": "auto",
                "messages": openai_messages,
                "response_format": { "type": "json_object" }
            });

            let mut req = self
                .client
                .post(format!("{}/chat/completions", self.freellmapi_base_url))
                .json(&openai_payload);

            if let Some(k) = &self.freellmapi_api_key {
                req = req.header("Authorization", format!("Bearer {k}"));
            }

            match req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(body) = resp.json::<serde_json::Value>().await {
                        if let Some(text) = body["choices"][0]["message"]["content"].as_str() {
                            return Self::parse_action_response(text);
                        }
                    }
                    Err("Failed to parse FreeLLMAPI response".into())
                }
                Ok(resp) => Err(format!(
                    "FreeLLMAPI returned error status: {}",
                    resp.status()
                )),
                Err(e) => Err(format!("FreeLLMAPI network error: {e}")),
            }
        } else {
            Err(
                "All primary and secondary Gemini models failed, and allow_third_party_fallback is false"
                    .to_string(),
            )
        }
    }
}

fn format_history_summary(step_history: &[StepRecord]) -> String {
    if step_history.is_empty() {
        "No previous steps taken.".to_string()
    } else {
        let last_3: Vec<String> = step_history
            .iter()
            .rev()
            .take(3)
            .map(|s| {
                format!(
                    "Step {}: {} [{}] -> {}",
                    s.step, s.action_type, s.observation_mode, s.status
                )
            })
            .collect();
        format!("Recent steps:\n{}", last_3.join("\n"))
    }
}

#[async_trait]
impl ComputerUseModelClient for GeminiVisionComputerUseModelClient {
    async fn propose_action(
        &self,
        goal: &str,
        step: usize,
        step_history: &[StepRecord],
        screen: &ScreenCapture,
    ) -> Result<ComputerAction, String> {
        let b64_jpeg = BASE64.encode(&screen.jpeg_bytes);

        let system_instruction = format!(
            "You are Ruby's autonomous Computer Use agent operating on a {w}x{h} display. \
            Goal: \"{goal}\". Current step: {step}. \
            Return ONLY a valid single JSON action representing the next action. \
            Supported actions: click(x, y, button), double_click(x, y), move(x, y), drag(start_x, start_y, end_x, end_y), \
            type_text(text, press_enter), press_key(key), hotkey(keys), wait(ms), finish(result), fail(reason).",
            w = screen.width,
            h = screen.height,
        );

        let history_summary = format_history_summary(step_history);
        let prompt_text =
            format!("{system_instruction}\n\n{history_summary}\n\nWhat is your next action?");

        let gemini_payload = json!({
            "contents": [
                {
                    "parts": [
                        { "text": prompt_text },
                        {
                            "inline_data": {
                                "mime_type": "image/jpeg",
                                "data": b64_jpeg
                            }
                        }
                    ]
                }
            ],
            "generationConfig": {
                "response_mime_type": "application/json"
            }
        });

        let openai_messages = vec![json!({
            "role": "user",
            "content": [
                { "type": "text", "text": prompt_text },
                { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64_jpeg}") } }
            ]
        })];

        self.execute_gemini_or_fallback(&gemini_payload, &openai_messages)
            .await
    }

    async fn propose_action_with_observation(
        &self,
        goal: &str,
        step: usize,
        step_history: &[StepRecord],
        observation: &Observation,
    ) -> Result<ComputerAction, String> {
        match observation {
            Observation::Screenshot(screen) => {
                self.propose_action(goal, step, step_history, screen).await
            }
            Observation::Uia(uia) => {
                let system_instruction = format!(
                    "You are Ruby's autonomous Computer Use agent operating via Windows UI Automation.\n\
                    Window Title: \"{win}\"\n\
                    Process: \"{proc}\"\n\
                    Goal: \"{goal}\". Current step: {step}.\n\n\
                    Active Window Control Tree:\n{tree}\n\n\
                    Return ONLY a valid single JSON action representing the next action.\n\
                    Supported actions: click(x, y, button), double_click(x, y), move(x, y), drag(start_x, start_y, end_x, end_y), \
                    type_text(text, press_enter), press_key(key), hotkey(keys), wait(ms), finish(result), fail(reason).",
                    win = uia.window_title,
                    proc = uia.process_name,
                    tree = uia.formatted_tree,
                );

                let history_summary = format_history_summary(step_history);
                let prompt_text = format!(
                    "{system_instruction}\n\n{history_summary}\n\nWhat is your next action?"
                );

                let gemini_payload = json!({
                    "contents": [
                        {
                            "parts": [
                                { "text": prompt_text }
                            ]
                        }
                    ],
                    "generationConfig": {
                        "response_mime_type": "application/json"
                    }
                });

                let openai_messages = vec![json!({
                    "role": "user",
                    "content": prompt_text
                })];

                self.execute_gemini_or_fallback(&gemini_payload, &openai_messages)
                    .await
            }
            Observation::Hybrid { uia, screenshot } => {
                let b64_jpeg = BASE64.encode(&screenshot.jpeg_bytes);
                let system_instruction = format!(
                    "You are Ruby's autonomous Computer Use agent operating on a {w}x{h} display with UI Automation context.\n\
                    Window Title: \"{win}\"\n\
                    Process: \"{proc}\"\n\
                    Goal: \"{goal}\". Current step: {step}.\n\n\
                    Active Window Control Tree:\n{tree}\n\n\
                    Return ONLY a valid single JSON action representing the next action.\n\
                    Supported actions: click(x, y, button), double_click(x, y), move(x, y), drag(start_x, start_y, end_x, end_y), \
                    type_text(text, press_enter), press_key(key), hotkey(keys), wait(ms), finish(result), fail(reason).",
                    w = screenshot.width,
                    h = screenshot.height,
                    win = uia.window_title,
                    proc = uia.process_name,
                    tree = uia.formatted_tree,
                );

                let history_summary = format_history_summary(step_history);
                let prompt_text = format!(
                    "{system_instruction}\n\n{history_summary}\n\nWhat is your next action?"
                );

                let gemini_payload = json!({
                    "contents": [
                        {
                            "parts": [
                                { "text": prompt_text },
                                {
                                    "inline_data": {
                                        "mime_type": "image/jpeg",
                                        "data": b64_jpeg
                                    }
                                }
                            ]
                        }
                    ],
                    "generationConfig": {
                        "response_mime_type": "application/json"
                    }
                });

                let openai_messages = vec![json!({
                    "role": "user",
                    "content": [
                        { "type": "text", "text": prompt_text },
                        { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64_jpeg}") } }
                    ]
                })];

                self.execute_gemini_or_fallback(&gemini_payload, &openai_messages)
                    .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_action_json_clean_and_fenced() {
        let raw_json = r#"{"action":"click","x":500,"y":300,"button":"Left"}"#;
        let act = GeminiVisionComputerUseModelClient::parse_action_response(raw_json).unwrap();
        assert_eq!(act.action_type_str(), "click");

        let fenced = format!("```json\n{raw_json}\n```");
        let act2 = GeminiVisionComputerUseModelClient::parse_action_response(&fenced).unwrap();
        assert_eq!(act2.action_type_str(), "click");
    }

    #[tokio::test]
    async fn test_third_party_fallback_blocked_without_explicit_confirmation() {
        let client = GeminiVisionComputerUseModelClient::new(
            "gemini-3.8-flash",
            "gemini-3-flash-preview",
            None, // No Gemini key, triggering fallback immediately
            true, // allow_third_party_fallback is true
        );

        let screen = ScreenCapture {
            width: 1920,
            height: 1080,
            jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xE0],
        };

        let res = client.propose_action("Test goal", 1, &[], &screen).await;

        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(err.contains("requires explicit per-task confirmation"));
        assert!(err.contains("screenshots and screen content will leave your machine"));
    }

    #[tokio::test]
    async fn test_third_party_fallback_refused_when_allow_fallback_is_false() {
        let client = GeminiVisionComputerUseModelClient::new(
            "gemini-3.8-flash",
            "gemini-3-flash-preview",
            None,
            false, // allow_third_party_fallback is false
        );

        let screen = ScreenCapture {
            width: 1920,
            height: 1080,
            jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xE0],
        };

        let res = client.propose_action("Test goal", 1, &[], &screen).await;

        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(err.contains("allow_third_party_fallback is false"));
    }

    #[tokio::test]
    async fn test_gemini_vision_uia_observation_and_header_auth() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server_url = format!("http://127.0.0.1:{port}");

        let server_task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            let req_str = String::from_utf8_lossy(&buf[..n]).to_string();

            // Verify header authentication and no key in request line
            assert!(req_str.contains("x-goog-api-key: test-secret-key-12345"));
            assert!(!req_str.split("\r\n").next().unwrap().contains("?key="));
            // Verify UIA tree text was included in payload
            assert!(req_str.contains("Active Window Control Tree"));
            assert!(req_str.contains("Untitled - Notepad"));

            let mock_gemini_response = json!({
                "candidates": [
                    {
                        "content": {
                            "parts": [
                                { "text": r#"{"action":"click","x":120,"y":240,"button":"Left"}"# }
                            ]
                        }
                    }
                ]
            });
            let body = serde_json::to_string(&mock_gemini_response).unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });

        let client = GeminiVisionComputerUseModelClient::new(
            "gemini-3.8-flash",
            "gemini-3-flash-preview",
            Some("test-secret-key-12345".to_string()),
            false,
        )
        .with_base_url(&server_url);

        let uia_obs = crate::computer_use::uia::UiaTreeObservation::new(
            "Untitled - Notepad".into(),
            "notepad.exe".into(),
            crate::computer_use::uia::UiaNode::new("Notepad Root", "Window"),
        );
        let obs = Observation::Uia(uia_obs);

        let action = client
            .propose_action_with_observation("Click file menu", 1, &[], &obs)
            .await
            .unwrap();

        server_task.await.unwrap();
        assert_eq!(action.action_type_str(), "click");
        assert_eq!(action.coordinates(), Some((120, 240)));
    }

    #[tokio::test]
    async fn test_gemini_vision_skips_thought_parts() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server_url = format!("http://127.0.0.1:{}", port);

        let server_task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = socket.read(&mut buf).await.unwrap();
            let mock_gemini_response = json!({
                "candidates": [{
                    "content": {
                        "parts": [
                            { "thought": true, "text": "Internal reasoning trace: maybe click 0,0" },
                            { "text": r#"{"action":"click","x":450,"y":320,"button":"Left"}"# }
                        ]
                    }
                }]
            });
            let body = serde_json::to_string(&mock_gemini_response).unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        });

        let client = GeminiVisionComputerUseModelClient::new(
            "gemini-3.8-flash",
            "gemini-3-flash-preview",
            Some("test-secret-key-12345".to_string()),
            false,
        )
        .with_base_url(&server_url);

        let uia_obs = crate::computer_use::uia::UiaTreeObservation::new(
            "Untitled - Notepad".into(),
            "notepad.exe".into(),
            crate::computer_use::uia::UiaNode::new("Notepad Root", "Window"),
        );
        let action = client
            .propose_action_with_observation("Click button", 1, &[], &Observation::Uia(uia_obs))
            .await
            .unwrap();
        server_task.await.unwrap();
        assert_eq!(action.action_type_str(), "click");
        assert_eq!(action.coordinates(), Some((450, 320)));
    }
}
