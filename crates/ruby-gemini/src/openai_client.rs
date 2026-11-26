//! OpenAI-compatible Dictation Client (e.g. FreeLLMAPI proxy).
//! Third, last-resort fallback backend behind DictationClient.

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::Client;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::{debug, error, info, warn};

use crate::dictation_client::{
    calculate_audio_duration_secs, parse_dictation_transcript_json, redact_sensitive_content,
    sanity_check_transcription, TimeoutConfig, DICTATION_SYSTEM_PROMPT,
};
use crate::key_storage::{get_freellmapi_api_key, get_freellmapi_base_url};
use crate::DictationClient;
use crate::GeminiError;

pub const DEFAULT_FREELLMAPI_MODEL: &str = "auto";
pub const FREELLMAPI_CONNECT_TIMEOUT: Duration = Duration::from_millis(1000);

/// OpenAI-compatible dictation client supporting:
/// Path 1: `chat/completions` with `input_audio` { data: base64, format: "wav" }
/// Path 2: `POST /audio/transcriptions` then text-only `chat/completions` cleanup when audio is rejected (4xx).
pub struct OpenAiCompatDictationClient {
    client: Client,
    base_url: String,
    explicit_api_key: Option<String>,
    model: String,
    last_served_backend: Arc<Mutex<Option<String>>>,
    last_served_model: Arc<Mutex<Option<String>>>,
    timeout_config: TimeoutConfig,
}

impl Default for OpenAiCompatDictationClient {
    fn default() -> Self {
        Self::new(None, None, None)
    }
}

impl OpenAiCompatDictationClient {
    pub fn new(api_key: Option<String>, base_url: Option<String>, model: Option<String>) -> Self {
        Self::with_config(api_key, base_url, model, TimeoutConfig::default())
    }

    pub fn with_config(
        api_key: Option<String>,
        base_url: Option<String>,
        model: Option<String>,
        timeout_config: TimeoutConfig,
    ) -> Self {
        let client = Client::builder()
            .connect_timeout(FREELLMAPI_CONNECT_TIMEOUT)
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_default();

        let resolved_base_url = base_url
            .or_else(|| std::env::var("FREELLMAPI_BASE_URL").ok())
            .unwrap_or_else(get_freellmapi_base_url)
            .trim_end_matches('/')
            .to_string();

        let resolved_model = model
            .or_else(|| std::env::var("FREELLMAPI_MODEL").ok())
            .unwrap_or_else(|| DEFAULT_FREELLMAPI_MODEL.to_string());

        Self {
            client,
            base_url: resolved_base_url,
            explicit_api_key: api_key,
            model: resolved_model,
            last_served_backend: Arc::new(Mutex::new(None)),
            last_served_model: Arc::new(Mutex::new(None)),
            timeout_config,
        }
    }

    pub fn last_served_backend(&self) -> Option<String> {
        self.last_served_backend.lock().ok().and_then(|m| m.clone())
    }

    pub fn last_served_model(&self) -> Option<String> {
        self.last_served_model.lock().ok().and_then(|m| m.clone())
    }
}

#[async_trait]
impl DictationClient for OpenAiCompatDictationClient {
    fn last_served_backend(&self) -> Option<String> {
        self.last_served_backend.lock().ok().and_then(|m| m.clone())
    }

    async fn transcribe_and_cleanup(
        &self,
        wav_audio_bytes: &[u8],
        target_process_name: Option<&str>,
    ) -> Result<String, GeminiError> {
        let key = self
            .explicit_api_key
            .clone()
            .or_else(get_freellmapi_api_key)
            .ok_or_else(|| {
                GeminiError::Auth(
                    "FreeLLMAPI API key not found in keyring or FREELLMAPI_API_KEY".to_string(),
                )
            })?;

        if wav_audio_bytes.is_empty() {
            return Ok(String::new());
        }

        let audio_duration_secs = calculate_audio_duration_secs(wav_audio_bytes);
        let per_attempt_timeout = self
            .timeout_config
            .compute_fallback_timeout(audio_duration_secs);

        let app_context = match target_process_name {
            Some(proc) => format!("Active application: {}", proc),
            None => "Active application: generic text editor".to_string(),
        };

        let auth_header = format!("Bearer {}", key.trim());

        // ------------------------------------------------------------------
        // Path 1: chat/completions with input_audio { data: base64, format: "wav" }
        // ------------------------------------------------------------------
        let audio_b64 = BASE64.encode(wav_audio_bytes);
        let path1_url = format!("{}/chat/completions", self.base_url);

        let chat_audio_body = json!({
            "model": self.model,
            "messages": [
                {
                    "role": "system",
                    "content": DICTATION_SYSTEM_PROMPT
                },
                {
                    "role": "user",
                    "content": [
                        {
                            "type": "input_audio",
                            "input_audio": {
                                "data": audio_b64,
                                "format": "wav"
                            }
                        },
                        {
                            "type": "text",
                            "text": format!("{}\nTranscribe and clean up the speech in this audio clip.", app_context)
                        }
                    ]
                }
            ],
            "temperature": 0.1,
            "response_format": { "type": "json_object" }
        });

        debug!(
            "Attempting FreeLLMAPI Path 1 (chat/completions with input_audio) to {} (timeout: {:?})",
            path1_url, per_attempt_timeout
        );

        let send_path1 = self
            .client
            .post(&path1_url)
            .header("Authorization", &auth_header)
            .json(&chat_audio_body)
            .send();

        let path1_result = tokio::time::timeout(per_attempt_timeout, send_path1).await;

        match path1_result {
            Ok(Ok(response)) => {
                let status = response.status();
                let status_code = status.as_u16();
                if status.is_success() {
                    let res_json: serde_json::Value = response
                        .json()
                        .await
                        .map_err(|e| GeminiError::Serialization(e.to_string()))?;

                    let raw_text = res_json["choices"][0]["message"]["content"]
                        .as_str()
                        .unwrap_or("")
                        .trim()
                        .to_string();

                    let text =
                        validate_dictation_response(&raw_text, audio_duration_secs, "chat_audio")?;

                    if let Ok(mut lock) = self.last_served_backend.lock() {
                        *lock = Some("freellmapi:chat_audio".to_string());
                    }
                    if let Ok(mut lock) = self.last_served_model.lock() {
                        *lock = Some(
                            res_json["model"]
                                .as_str()
                                .unwrap_or(&self.model)
                                .to_string(),
                        );
                    }

                    info!("FreeLLMAPI Path 1 (chat_audio) succeeded");
                    return Ok(text);
                } else if status_code == 401 || status_code == 403 {
                    // Authentication or permission configuration error: surface immediately
                    let err_body = response.text().await.unwrap_or_default();
                    let sanitized = redact_sensitive_content(&err_body, Some(&key));
                    error!(
                        "FreeLLMAPI authentication error (status {}): {}",
                        status, sanitized
                    );
                    return Err(GeminiError::Auth(format!(
                        "Status {}: {}",
                        status, sanitized
                    )));
                } else if status_code == 429 {
                    // 429 follows rate-limit path: surface immediately, do NOT fall back to Path 2
                    let err_body = response.text().await.unwrap_or_default();
                    let sanitized = redact_sensitive_content(&err_body, Some(&key));
                    warn!("FreeLLMAPI rate limit (status 429): {}", sanitized);
                    return Err(GeminiError::Api(format!(
                        "Status 429 Rate Limit: {}",
                        sanitized
                    )));
                } else if status_code == 400 || status_code == 415 || status_code == 422 {
                    // Audio-unsupported responses: 400 Bad Request, 415 Unsupported Media Type, 422 Unprocessable Entity
                    // Proxy rejects input_audio -> fall back to Path 2 (audio/transcriptions + chat)
                    let err_body = response.text().await.unwrap_or_default();
                    warn!(
                        "FreeLLMAPI Path 1 rejected audio with status {} ('{}'). Falling back to Path 2 (transcribe + chat)",
                        status, redact_sensitive_content(&err_body, Some(&key))
                    );
                } else {
                    // Other client error or 5xx server error: surface error directly without Path 2
                    let err_body = response.text().await.unwrap_or_default();
                    let sanitized = redact_sensitive_content(&err_body, Some(&key));
                    error!("FreeLLMAPI Path 1 error (status {}): {}", status, sanitized);
                    return Err(GeminiError::Api(format!(
                        "Status {}: {}",
                        status, sanitized
                    )));
                }
            }
            Ok(Err(e)) => {
                let sanitized = redact_sensitive_content(&e.to_string(), Some(&key));
                error!("FreeLLMAPI Path 1 network/connect error: {}", sanitized);
                return Err(GeminiError::Network(sanitized));
            }
            Err(_) => {
                error!(
                    "FreeLLMAPI Path 1 timed out after {:?}",
                    per_attempt_timeout
                );
                return Err(GeminiError::Network(format!(
                    "FreeLLMAPI request timed out after {:?}",
                    per_attempt_timeout
                )));
            }
        }

        // ------------------------------------------------------------------
        // Path 2: POST /v1/audio/transcriptions -> text-only chat cleanup
        // ------------------------------------------------------------------
        let transcribe_url = format!("{}/audio/transcriptions", self.base_url);
        debug!(
            "Attempting FreeLLMAPI Path 2 (audio/transcriptions) to {}",
            transcribe_url
        );

        let part = reqwest::multipart::Part::bytes(wav_audio_bytes.to_vec())
            .file_name("audio.wav")
            .mime_str("audio/wav")
            .map_err(|e| GeminiError::Api(e.to_string()))?;

        let form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", self.model.clone());

        let send_transcribe = self
            .client
            .post(&transcribe_url)
            .header("Authorization", &auth_header)
            .multipart(form)
            .send();

        let transcribe_res = match tokio::time::timeout(per_attempt_timeout, send_transcribe).await
        {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                let sanitized = redact_sensitive_content(&e.to_string(), Some(&key));
                error!(
                    "FreeLLMAPI Path 2 transcription network error: {}",
                    sanitized
                );
                return Err(GeminiError::Network(sanitized));
            }
            Err(_) => {
                return Err(GeminiError::Network(format!(
                    "FreeLLMAPI transcription request timed out after {:?}",
                    per_attempt_timeout
                )));
            }
        };

        let tr_status = transcribe_res.status();
        if !tr_status.is_success() {
            let err_body = transcribe_res.text().await.unwrap_or_default();
            let sanitized = redact_sensitive_content(&err_body, Some(&key));
            error!(
                "FreeLLMAPI transcription API error (status {}): {}",
                tr_status, sanitized
            );
            return Err(GeminiError::Api(format!(
                "Status {}: {}",
                tr_status, sanitized
            )));
        }

        let tr_json: serde_json::Value = transcribe_res
            .json()
            .await
            .map_err(|e| GeminiError::Serialization(e.to_string()))?;

        let raw_transcription = tr_json["text"].as_str().unwrap_or("").trim().to_string();
        if raw_transcription.is_empty() {
            if let Ok(mut lock) = self.last_served_backend.lock() {
                *lock = Some("freellmapi:transcribe_then_chat".to_string());
            }
            return Ok(String::new());
        }

        // Path 2b: Text-only chat cleanup
        debug!("FreeLLMAPI Path 2b text cleanup for raw transcription");
        let text_cleanup_body = json!({
            "model": self.model,
            "messages": [
                {
                    "role": "system",
                    "content": DICTATION_SYSTEM_PROMPT
                },
                {
                    "role": "user",
                    "content": format!(
                        "{}\nRaw transcription:\n\"\"\"\n{}\n\"\"\"\nTranscribe and clean up according to instructions. Return ONLY valid JSON matching {{\"transcript\": \"...\"}}.",
                        app_context, raw_transcription
                    )
                }
            ],
            "temperature": 0.1,
            "response_format": { "type": "json_object" }
        });

        let send_cleanup = self
            .client
            .post(&path1_url)
            .header("Authorization", &auth_header)
            .json(&text_cleanup_body)
            .send();

        let cleanup_res = match tokio::time::timeout(per_attempt_timeout, send_cleanup).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                let sanitized = redact_sensitive_content(&e.to_string(), Some(&key));
                error!("FreeLLMAPI Path 2 cleanup network error: {}", sanitized);
                return Err(GeminiError::Network(sanitized));
            }
            Err(_) => {
                return Err(GeminiError::Network(format!(
                    "FreeLLMAPI cleanup request timed out after {:?}",
                    per_attempt_timeout
                )));
            }
        };

        let cl_status = cleanup_res.status();
        if !cl_status.is_success() {
            let err_body = cleanup_res.text().await.unwrap_or_default();
            let sanitized = redact_sensitive_content(&err_body, Some(&key));
            error!(
                "FreeLLMAPI cleanup API error (status {}): {}",
                cl_status, sanitized
            );
            return Err(GeminiError::Api(format!(
                "Status {}: {}",
                cl_status, sanitized
            )));
        }

        let cl_json: serde_json::Value = cleanup_res
            .json()
            .await
            .map_err(|e| GeminiError::Serialization(e.to_string()))?;

        let raw_text = cl_json["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();

        let clean_text =
            validate_dictation_response(&raw_text, audio_duration_secs, "transcribe_then_chat")?;

        if let Ok(mut lock) = self.last_served_backend.lock() {
            *lock = Some("freellmapi:transcribe_then_chat".to_string());
        }
        if let Ok(mut lock) = self.last_served_model.lock() {
            *lock = Some(cl_json["model"].as_str().unwrap_or(&self.model).to_string());
        }

        info!("FreeLLMAPI Path 2 (transcribe_then_chat) succeeded");
        Ok(clean_text)
    }
}

/// Parses structured JSON `{"transcript": "..."}` and validates against hallucination/over-length.
/// Never returns raw JSON or unvalidated text; logs length/reason only, never transcript text.
fn validate_dictation_response(
    raw_text: &str,
    audio_duration_secs: f64,
    path_label: &str,
) -> Result<String, GeminiError> {
    let parsed = parse_dictation_transcript_json(raw_text).map_err(|reason| {
        warn!(
            path = path_label,
            reason,
            raw_len = raw_text.len(),
            "freellmapi_dictation_structured_json_parse_failed: failing dictation"
        );
        GeminiError::Serialization(reason)
    })?;

    sanity_check_transcription(&parsed, audio_duration_secs).map_err(|reason| {
        warn!(
            path = path_label,
            reason,
            raw_len = parsed.len(),
            audio_secs = audio_duration_secs,
            "freellmapi_dictation_sanity_guard_rejected: failing dictation"
        );
        GeminiError::Api(reason)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn read_http_request(socket: &mut TcpStream) -> String {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let mut expected_total: Option<usize> = None;

        loop {
            match socket.read(&mut tmp).await {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    if expected_total.is_none() {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let header_str = String::from_utf8_lossy(&buf[..pos]);
                            let content_len = header_str
                                .lines()
                                .find_map(|line| {
                                    let lower = line.to_ascii_lowercase();
                                    lower
                                        .strip_prefix("content-length:")
                                        .and_then(|v| v.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            expected_total = Some(pos + 4 + content_len);
                        }
                    }
                    if let Some(total) = expected_total {
                        if buf.len() >= total {
                            break;
                        }
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&buf).to_string()
    }

    async fn write_json_response(socket: &mut TcpStream, status_line: &str, body: &str) {
        let resp = format!(
            "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            status_line,
            body.len(),
            body
        );
        let _ = socket.write_all(resp.as_bytes()).await;
    }

    #[tokio::test]
    async fn test_tier3_rejects_25_word_answer_for_3s_clip() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());

        let saw_json_response_format = Arc::new(Mutex::new(false));
        let saw_flag = Arc::clone(&saw_json_response_format);

        tokio::spawn(async move {
            loop {
                let (mut socket, _) = match listener.accept().await {
                    Ok(s) => s,
                    Err(_) => break,
                };
                let saw_flag = Arc::clone(&saw_flag);
                tokio::spawn(async move {
                    let req = read_http_request(&mut socket).await;
                    if req.contains(r#""response_format":{"type":"json_object"}"#)
                        || req.contains(r#""type":"json_object""#)
                    {
                        *saw_flag.lock().unwrap() = true;
                    }
                    let twenty_five_words = "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen twenty twenty-one twenty-two twenty-three twenty-four twenty-five";
                    let content =
                        serde_json::json!({ "transcript": twenty_five_words }).to_string();
                    let body = serde_json::json!({
                        "id": "chatcmpl-long",
                        "choices": [{ "message": { "role": "assistant", "content": content } }],
                        "model": "auto"
                    })
                    .to_string();
                    write_json_response(&mut socket, "200 OK", &body).await;
                });
            }
        });

        let client = OpenAiCompatDictationClient::new(
            Some("mock-key".to_string()),
            Some(base_url),
            Some("auto".to_string()),
        );

        // 3-second 16kHz 16-bit mono WAV: 44 header + 3 * 32000 bytes
        let wav = vec![0u8; 44 + 3 * 32_000];
        let res = client
            .transcribe_and_cleanup(&wav, Some("notepad.exe"))
            .await;

        assert!(
            res.is_err(),
            "25-word answer for 3s clip must be rejected with Err, got {:?}",
            res
        );
        assert!(
            *saw_json_response_format.lock().unwrap(),
            "Path 1 must send response_format json_object"
        );
    }

    #[tokio::test]
    async fn test_tier3_rejects_raw_or_malformed_json_never_pastes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());

        let mode = Arc::new(Mutex::new(0u8));
        let mode_clone = Arc::clone(&mode);
        let path2_saw_json_format = Arc::new(Mutex::new(false));
        let p2_flag = Arc::clone(&path2_saw_json_format);

        tokio::spawn(async move {
            loop {
                let (mut socket, _) = match listener.accept().await {
                    Ok(s) => s,
                    Err(_) => break,
                };
                let mode_clone = Arc::clone(&mode_clone);
                let p2_flag = Arc::clone(&p2_flag);
                tokio::spawn(async move {
                    let req = read_http_request(&mut socket).await;
                    let cur_mode = *mode_clone.lock().unwrap();
                    if cur_mode == 0 {
                        // Path 1 returns plain un-structured text (malformed JSON)
                        let body =
                            r#"{"choices":[{"message":{"content":"Here is the answer: 4"}}]}"#;
                        write_json_response(&mut socket, "200 OK", body).await;
                    } else if cur_mode == 1 {
                        // Path 1 returns JSON missing "transcript" key
                        let body = r#"{"choices":[{"message":{"content":"{\"answer\":\"4\"}"}}]}"#;
                        write_json_response(&mut socket, "200 OK", body).await;
                    } else {
                        // Path 2: Path 1 rejects audio (400), Path 2a transcribes, Path 2b returns malformed JSON
                        if req.contains("chat/completions") && req.contains("input_audio") {
                            let body = r#"{"error":{"message":"no audio"}}"#;
                            write_json_response(&mut socket, "400 Bad Request", body).await;
                        } else if req.contains("audio/transcriptions") {
                            let body = r#"{"text":"raw speech"}"#;
                            write_json_response(&mut socket, "200 OK", body).await;
                        } else if req.contains("chat/completions") {
                            if req.contains(r#""type":"json_object""#) {
                                *p2_flag.lock().unwrap() = true;
                            }
                            let body = r#"{"choices":[{"message":{"content":"not json at all"}}]}"#;
                            write_json_response(&mut socket, "200 OK", body).await;
                        }
                    }
                });
            }
        });

        let client = OpenAiCompatDictationClient::new(
            Some("mock-key".to_string()),
            Some(base_url),
            Some("auto".to_string()),
        );
        let wav = vec![0u8; 44 + 16_000];

        // Case 1: Path 1 returns plain text
        *mode.lock().unwrap() = 0;
        let r0 = client.transcribe_and_cleanup(&wav, None).await;
        assert!(r0.is_err(), "Malformed JSON must return Err, got {:?}", r0);

        // Case 2: Path 1 returns JSON without "transcript"
        *mode.lock().unwrap() = 1;
        let r1 = client.transcribe_and_cleanup(&wav, None).await;
        assert!(
            r1.is_err(),
            "JSON missing transcript field must return Err, got {:?}",
            r1
        );

        // Case 3: Path 2b returns malformed JSON, and Path 2b sent response_format json_object
        *mode.lock().unwrap() = 2;
        let r2 = client.transcribe_and_cleanup(&wav, None).await;
        assert!(
            r2.is_err(),
            "Path 2b malformed JSON must return Err, got {:?}",
            r2
        );
        assert!(
            *path2_saw_json_format.lock().unwrap(),
            "Path 2b must send response_format json_object"
        );
    }
}
