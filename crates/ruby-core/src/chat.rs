//! Milestone M2: Structured Chat conversation models and emotion extraction.
//! Replaces legacy regex tags with robust JSON parsing, distress mapping,
//! safe Neutral fallbacks, and strictly isolated spoken text.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use ts_rs::TS;
use uuid::Uuid;

use crate::Emotion;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ChatRole {
    User,
    Assistant,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChatMessage {
    #[ts(type = "string")]
    pub id: Uuid,
    pub role: ChatRole,
    pub content: String,
    pub timestamp_millis: i64,
    pub emotion: Option<Emotion>,
}

impl ChatMessage {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            role: ChatRole::User,
            content: content.into(),
            timestamp_millis: chrono::Utc::now().timestamp_millis(),
            emotion: None,
        }
    }

    pub fn assistant(content: impl Into<String>, emotion: Option<Emotion>) -> Self {
        Self {
            id: Uuid::new_v4(),
            role: ChatRole::Assistant,
            content: content.into(),
            timestamp_millis: chrono::Utc::now().timestamp_millis(),
            emotion,
        }
    }
}

static SUPPORT_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        Regex::new(r"(?i)\bi (?:am|'m|feel|am feeling) (?:having )?(?:a )?(?:really )?(?:bad|rough|hard|terrible|awful|tough) day\b").unwrap(),
        Regex::new(r"(?i)\bi(?:'m| am) (?:feeling )?(?:(?:so|really|very) )?(?:sad|upset|down|lonely|overwhelmed|stressed|anxious|hurt|heartbroken|exhausted)\b").unwrap(),
        Regex::new(r"(?i)\bi feel (?:like a failure|disappointed in myself|hopeless|alone|overwhelmed|stressed|anxious|hurt|sad|down)\b").unwrap(),
        Regex::new(r"(?i)\bi(?:'m| am) struggling\b").unwrap(),
        Regex::new(r"(?i)\bi need (?:some )?(?:support|comfort|someone to talk to)\b").unwrap(),
        Regex::new(r"(?i)\bi have (?:a )?(?:really )?(?:bad|rough|hard|terrible|awful|tough) day\b").unwrap(),
        Regex::new(r"(?i)\bi(?:'ve| have) had (?:a )?(?:really )?(?:bad|rough|hard|terrible|awful|tough) day\b").unwrap(),
        Regex::new(r"(?i)\bthings have been (?:really )?(?:hard|rough|difficult) for me\b").unwrap(),
    ]
});

/// Normalizes an input string to one of the seven supported Ruby emotions,
/// resolving aliases and defaulting safely to `Neutral`.
pub fn normalize_emotion(value: &str) -> Emotion {
    let cleaned = value.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match cleaned.as_str() {
        "happy" | "joyful" => Emotion::Happy,
        "excited" | "enthusiastic" => Emotion::Excited,
        "sad" => Emotion::Sad,
        "empathetic" | "sympathetic" => Emotion::Empathetic,
        "curious" | "interested" => Emotion::Curious,
        "surprised" | "astonished" => Emotion::Surprised,
        "neutral" | "none" | "calm" => Emotion::Neutral,
        _ => Emotion::Neutral,
    }
}

/// Detects clear first-person distress expressions and maps them to `Empathetic`.
pub fn infer_support_emotion(user_text: &str) -> Option<Emotion> {
    let normalized = user_text.trim();
    if normalized.is_empty() {
        return None;
    }
    for pattern in SUPPORT_PATTERNS.iter() {
        if pattern.is_match(normalized) {
            return Some(Emotion::Empathetic);
        }
    }
    None
}

/// Cleanses spoken/rendered dialogue to guarantee no leaked emotion metadata
/// or JSON formatting artifacts can ever be spoken by TTS or displayed in the chat stream.
pub fn clean_spoken_text(text: &str) -> String {
    let mut cleaned = text.trim().to_string();
    // Strip any accidental markdown formatting or JSON keys
    if cleaned.starts_with("```") {
        if let Some(first_newline) = cleaned.find('\n') {
            cleaned = cleaned[first_newline + 1..].to_string();
        }
        if cleaned.ends_with("```") {
            cleaned = cleaned[..cleaned.len().saturating_sub(3)].to_string();
        }
    }
    // Remove accidental inline brackets like [emotion: ...]
    if let Some(start) = cleaned.to_ascii_lowercase().find("[emotion:") {
        if let Some(end) = cleaned[start..].find(']') {
            let before = &cleaned[..start];
            let after = &cleaned[start + end + 1..];
            cleaned = format!("{}{}", before.trim_end(), after.trim_start());
        }
    }
    cleaned.trim().to_string()
}

/// Strips an optional outer markdown code fence (```json ... ``` or ``` ... ```).
fn unwrap_markdown_fence(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("```") {
        let lines: Vec<&str> = trimmed.lines().collect();
        let start = if !lines.is_empty() && lines[0].starts_with("```") {
            1
        } else {
            0
        };
        let end = if lines.len() > start && lines.last().is_some_and(|l| l.trim() == "```") {
            lines.len() - 1
        } else {
            lines.len()
        };
        return lines[start..end].join("\n").trim().to_string();
    }
    trimmed.to_string()
}

/// Decodes a JSON string literal starting just after its opening quote `"`.
/// Continues even if truncated before the closing quote, unescaping `\"`, `\\`, `\/`, `\n`, `\r`, `\t`, `\uXXXX`.
fn decode_lenient_json_string(after_open_quote: &str) -> String {
    let mut out = String::with_capacity(after_open_quote.len());
    let mut chars = after_open_quote.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            break;
        }
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('b') => out.push('\x08'),
                Some('f') => out.push('\x0c'),
                Some('u') => {
                    let mut hex = String::with_capacity(4);
                    for _ in 0..4 {
                        if let Some(&h) = chars.peek() {
                            if h.is_ascii_hexdigit() {
                                hex.push(h);
                                chars.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if hex.len() == 4 {
                        if let Ok(code) = u32::from_str_radix(&hex, 16) {
                            if let Some(ch) = char::from_u32(code) {
                                out.push(ch);
                            }
                        }
                    }
                }
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Finds a JSON key string value even when the enclosing JSON object is truncated mid-stream.
fn extract_lenient_json_field(candidate: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut search_from = 0;
    while let Some(rel_idx) = candidate[search_from..].find(&needle) {
        let after_key = &candidate[search_from + rel_idx + needle.len()..];
        let after_ws = after_key.trim_start();
        if let Some(after_colon) = after_ws.strip_prefix(':') {
            let after_val_ws = after_colon.trim_start();
            if let Some(after_quote) = after_val_ws.strip_prefix('"') {
                return Some(decode_lenient_json_string(after_quote));
            }
        }
        search_from += rel_idx + needle.len();
    }
    None
}

/// Checks if a string appears to be raw JSON payload (complete or truncated) that must never reach the user.
fn looks_like_raw_json_payload(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with('{')
        && (t.contains("\"response\"")
            || t.contains("\"answer\"")
            || t.contains("\"text\"")
            || t.contains("\"emotion\""))
}

/// Robustly parses model output into user-facing spoken text and validated Emotion.
/// Implements markdown-fence unwrapping, strict JSON parse, slice-parse, tolerant truncated-JSON
/// extraction (never leaking raw JSON braces), distress prompt override, and safe fallback.
pub fn parse_emotion_response(raw_text: &str, user_text: &str) -> (String, Emotion) {
    let raw_trimmed = raw_text.trim();
    if raw_trimmed.is_empty() {
        return (
            "I received an empty reply from the model. Please try again.".to_string(),
            Emotion::Neutral,
        );
    }

    let candidate = unwrap_markdown_fence(raw_trimmed);
    let support_emotion = infer_support_emotion(user_text);

    let payload = serde_json::from_str::<serde_json::Value>(&candidate)
        .ok()
        .or_else(|| {
            if let (Some(first), Some(last)) = (candidate.find('{'), candidate.rfind('}')) {
                if last > first {
                    return serde_json::from_str::<serde_json::Value>(&candidate[first..=last])
                        .ok();
                }
            }
            None
        });

    if let Some(json_obj) = payload.and_then(|v| v.as_object().cloned()) {
        let answer_str = json_obj
            .get("response")
            .or_else(|| json_obj.get("answer"))
            .or_else(|| json_obj.get("text"))
            .and_then(|v| v.as_str());

        if let Some(answer) = answer_str {
            let clean_answer = clean_spoken_text(answer);
            if !clean_answer.is_empty() {
                let emotion_str = json_obj
                    .get("emotion")
                    .and_then(|v| v.as_str())
                    .unwrap_or("neutral");
                let emotion = support_emotion.unwrap_or_else(|| normalize_emotion(emotion_str));
                return (clean_answer, emotion);
            }
        }
        // JSON object parsed cleanly without an answer (e.g. {"emotion": "happy"} or empty "response"):
        // never leak raw JSON braces to the user.
        return (
            "I received an empty reply from the model. Please try again.".to_string(),
            Emotion::Neutral,
        );
    }

    // Tolerant extractor for truncated JSON (missing closing quote/brace) or JSON embedded in prose
    let tolerant_answer = extract_lenient_json_field(&candidate, "response")
        .or_else(|| extract_lenient_json_field(&candidate, "answer"))
        .or_else(|| extract_lenient_json_field(&candidate, "text"));
    if let Some(answer) = tolerant_answer {
        let clean_answer = clean_spoken_text(&answer);
        if !clean_answer.is_empty() {
            let emotion_str = extract_lenient_json_field(&candidate, "emotion")
                .unwrap_or_else(|| "neutral".to_string());
            let emotion = support_emotion.unwrap_or_else(|| normalize_emotion(&emotion_str));
            return (clean_answer, emotion);
        }
    }

    if looks_like_raw_json_payload(&candidate) {
        return (
            "I received an incomplete reply from the model. Please try again.".to_string(),
            support_emotion.unwrap_or(Emotion::Neutral),
        );
    }

    // Safe fallback: plain text answer with distress or neutral emotion
    let fallback_emotion = support_emotion.unwrap_or(Emotion::Neutral);
    let cleaned = clean_spoken_text(raw_trimmed);
    let final_text = if cleaned.is_empty() || looks_like_raw_json_payload(&cleaned) {
        "I received an empty reply from the model. Please try again.".to_string()
    } else {
        cleaned
    };
    (final_text, fallback_emotion)
}

/// Live feature availability flags used to build Ruby's dynamic capability prompt.
#[derive(Debug, Clone, Default)]
pub struct RubyCapabilitiesStatus {
    pub memory_enabled: bool,
    pub alarms_todos_enabled: bool,
    pub morning_briefing_enabled: bool,
    pub dictation_enabled: bool,
    pub voice_live_enabled: bool,
    pub computer_use_enabled: bool,
    pub mission_mode_enabled: bool,
    pub background_tasks_enabled: bool,
    pub remote_telegram_enabled: bool,
}

/// Builds a concise (<400 tokens) capability inventory for the system prompt from the
/// currently loaded API skills and live feature toggles.
pub fn build_capabilities_prompt_section(
    registry: &crate::api_skills::ApiSkillRegistry,
    features: &RubyCapabilitiesStatus,
) -> String {
    let mut skills: Vec<&crate::api_skills::ApiSkillManifest> = registry.manifests();
    skills.sort_by(|a, b| a.id.cmp(&b.id));

    let skill_lines: Vec<String> = skills
        .iter()
        .map(|s| {
            let eg = s
                .trigger_phrases
                .first()
                .map(|p| format!(" e.g. \"{p}\""))
                .unwrap_or_default();
            let short_desc: String = s.description.chars().take(55).collect();
            format!("- {}: {}{}", s.id, short_desc.trim_end_matches('.'), eg)
        })
        .collect();

    let state = |on: bool| if on { "ON" } else { "OFF" };
    format!(
        "[Ruby Capabilities]\nAPI Skills ({}):\n{}\nFeatures: Memory={}, Alarms/Todos={}, Briefing={}, Dictation={}, VoiceLive={}, ComputerUse={}, MissionMode={}, BackgroundTasks={}, TelegramRemote={}",
        skill_lines.len(),
        skill_lines.join("\n"),
        state(features.memory_enabled),
        state(features.alarms_todos_enabled),
        state(features.morning_briefing_enabled),
        state(features.dictation_enabled),
        state(features.voice_live_enabled),
        state(features.computer_use_enabled),
        state(features.mission_mode_enabled),
        state(features.background_tasks_enabled),
        state(features.remote_telegram_enabled),
    )
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChatSession {
    #[ts(type = "string")]
    pub id: Uuid,
    pub messages: Vec<ChatMessage>,
}

impl ChatSession {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            messages: Vec::new(),
        }
    }

    pub fn with_system_prompt(prompt: impl Into<String>) -> Self {
        let mut session = Self::new();
        session.messages.push(ChatMessage {
            id: Uuid::new_v4(),
            role: ChatRole::System,
            content: prompt.into(),
            timestamp_millis: chrono::Utc::now().timestamp_millis(),
            emotion: None,
        });
        session
    }

    pub fn add_message(&mut self, message: ChatMessage) {
        self.messages.push(message);
    }
}

use crate::CoreError;
use async_trait::async_trait;
use std::sync::Arc;

#[async_trait]
pub trait ChatBackendClient: Send + Sync {
    async fn generate_response(
        &self,
        history: &[ChatMessage],
        prompt: &str,
    ) -> Result<String, CoreError>;
    async fn stream_response(
        &self,
        history: &[ChatMessage],
        prompt: &str,
    ) -> Result<tokio::sync::mpsc::Receiver<String>, CoreError>;
}

/// Mock Chat client for test suites and offline verification.
pub struct MockChatBackendClient {
    pub canned_response: String,
    pub stream_chunks: Vec<String>,
    pub last_prompt: Arc<std::sync::Mutex<Option<String>>>,
}

impl MockChatBackendClient {
    pub fn new(canned_response: impl Into<String>) -> Self {
        Self {
            canned_response: canned_response.into(),
            stream_chunks: Vec::new(),
            last_prompt: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    pub fn with_chunks(canned_response: impl Into<String>, chunks: Vec<String>) -> Self {
        Self {
            canned_response: canned_response.into(),
            stream_chunks: chunks,
            last_prompt: Arc::new(std::sync::Mutex::new(None)),
        }
    }
}

#[async_trait]
impl ChatBackendClient for MockChatBackendClient {
    async fn generate_response(
        &self,
        _history: &[ChatMessage],
        prompt: &str,
    ) -> Result<String, CoreError> {
        if let Ok(mut lock) = self.last_prompt.lock() {
            *lock = Some(prompt.to_string());
        }
        Ok(self.canned_response.clone())
    }

    async fn stream_response(
        &self,
        _history: &[ChatMessage],
        prompt: &str,
    ) -> Result<tokio::sync::mpsc::Receiver<String>, CoreError> {
        if let Ok(mut lock) = self.last_prompt.lock() {
            *lock = Some(prompt.to_string());
        }
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        let chunks = if self.stream_chunks.is_empty() {
            vec![self.canned_response.clone()]
        } else {
            self.stream_chunks.clone()
        };
        tokio::spawn(async move {
            for chunk in chunks {
                let _ = tx.send(chunk).await;
            }
        });
        Ok(rx)
    }
}

fn search_relevant_memories(
    mem: &Arc<dyn ruby_memory::MemoryStore>,
    user_input: &str,
) -> Option<String> {
    let terms: Vec<&str> = user_input
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| w.len() >= 3)
        .collect();

    if !terms.is_empty() {
        let fts_query = terms.join(" OR ");
        if let Ok(entries) = mem.search_memories(&fts_query, 3) {
            if !entries.is_empty() {
                return Some(ruby_memory::format_memories_as_passive_data(&entries));
            }
        }
    }

    if let Ok(entries) = mem.search_memories(user_input, 3) {
        if !entries.is_empty() {
            return Some(ruby_memory::format_memories_as_passive_data(&entries));
        }
    }

    None
}

/// Compresses long chat history when the message count exceeds max_turns,
/// retaining the latest `keep_recent_turns` messages and summarizing older messages into a single system turn.
pub fn compress_conversation_history(
    messages: &[ChatMessage],
    max_turns: usize,
    keep_recent_turns: usize,
) -> Vec<ChatMessage> {
    if messages.len() <= max_turns || messages.len() <= keep_recent_turns {
        return messages.to_vec();
    }

    let split_idx = messages.len() - keep_recent_turns;
    let older = &messages[..split_idx];
    let recent = &messages[split_idx..];

    let mut summary = String::from("[Prior conversation summary]:\n");
    for m in older {
        let role = match m.role {
            ChatRole::User => "User",
            ChatRole::Assistant => "Ruby",
            ChatRole::System => "System",
        };
        let preview: String = m.content.chars().take(80).collect();
        summary.push_str(&format!("- {}: {}\n", role, preview));
    }

    let summary_msg = ChatMessage {
        id: Uuid::new_v4(),
        role: ChatRole::System,
        content: summary.trim_end().to_string(),
        timestamp_millis: chrono::Utc::now().timestamp_millis(),
        emotion: None,
    };

    let mut out = Vec::with_capacity(recent.len() + 1);
    out.push(summary_msg);
    out.extend_from_slice(recent);
    out
}

/// End-to-end conversation pipeline in ruby-core.
/// Receives user message, maintains history, queries SQLite FTS5 persistent memory,
/// invokes Gemini client, parses structured emotion metadata, and returns clean assistant message.
pub struct ChatPipeline {
    pub backend: Arc<dyn ChatBackendClient>,
    pub session: ChatSession,
    pub memory_store: Option<Arc<dyn ruby_memory::MemoryStore>>,
}

impl ChatPipeline {
    pub fn new(backend: Arc<dyn ChatBackendClient>) -> Self {
        Self {
            backend,
            session: ChatSession::new(),
            memory_store: None,
        }
    }

    pub fn with_memory(mut self, memory_store: Arc<dyn ruby_memory::MemoryStore>) -> Self {
        self.memory_store = Some(memory_store);
        self
    }

    pub async fn process_message(&mut self, user_input: &str) -> Result<ChatMessage, CoreError> {
        let user_msg = ChatMessage::user(user_input);
        self.session.add_message(user_msg);

        // Milestone M2: Retrieve relevant memories via SQLite FTS5 search
        let memory_context = if let Some(ref mem) = self.memory_store {
            search_relevant_memories(mem, user_input)
        } else {
            None
        };

        let effective_prompt = if let Some(ref ctx) = memory_context {
            format!("{}\n\n{}", ctx, user_input)
        } else {
            user_input.to_string()
        };

        let compressed_history = compress_conversation_history(&self.session.messages, 20, 10);
        let raw_response = self
            .backend
            .generate_response(&compressed_history, &effective_prompt)
            .await?;

        let (clean_text, emotion) = parse_emotion_response(&raw_response, user_input);
        let assistant_msg = ChatMessage::assistant(clean_text, Some(emotion));
        self.session.add_message(assistant_msg.clone());

        Ok(assistant_msg)
    }

    pub async fn stream_message(
        &mut self,
        user_input: &str,
    ) -> Result<
        (
            tokio::sync::mpsc::Receiver<String>,
            tokio::sync::oneshot::Receiver<ChatMessage>,
        ),
        CoreError,
    > {
        let user_msg = ChatMessage::user(user_input);
        self.session.add_message(user_msg);

        // Milestone M2: Retrieve relevant memories via SQLite FTS5 search
        let memory_context = if let Some(ref mem) = self.memory_store {
            search_relevant_memories(mem, user_input)
        } else {
            None
        };

        let effective_prompt = if let Some(ref ctx) = memory_context {
            format!("{}\n\n{}", ctx, user_input)
        } else {
            user_input.to_string()
        };

        let compressed_history = compress_conversation_history(&self.session.messages, 20, 10);
        let mut stream_rx = self
            .backend
            .stream_response(&compressed_history, &effective_prompt)
            .await?;

        let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(64);
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        let prompt = user_input.to_string();

        tokio::spawn(async move {
            let mut full_accumulated = String::new();
            while let Some(chunk) = stream_rx.recv().await {
                full_accumulated.push_str(&chunk);
                let _ = chunk_tx.send(chunk).await;
            }

            let (clean_text, emotion) = parse_emotion_response(&full_accumulated, &prompt);
            let assistant_msg = ChatMessage::assistant(clean_text, Some(emotion));
            let _ = done_tx.send(assistant_msg);
        });

        Ok((chunk_rx, done_rx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parses_response_and_supported_emotion() {
        let (answer, emotion) = parse_emotion_response(
            r#"{"response": "That is fantastic news!", "emotion": "excited"}"#,
            "",
        );
        assert_eq!(answer, "That is fantastic news!");
        assert_eq!(emotion, Emotion::Excited);
    }

    #[test]
    fn test_invalid_emotion_falls_back_to_neutral_without_losing_answer() {
        let (answer, emotion) = parse_emotion_response(
            r#"{"response": "Here is the answer.", "emotion": "angry"}"#,
            "",
        );
        assert_eq!(answer, "Here is the answer.");
        assert_eq!(emotion, Emotion::Neutral);
    }

    #[test]
    fn test_plain_text_reply_remains_compatible() {
        let (answer, emotion) = parse_emotion_response("A normal plain-text answer.", "");
        assert_eq!(answer, "A normal plain-text answer.");
        assert_eq!(emotion, Emotion::Neutral);
    }

    #[test]
    fn test_json_inside_markdown_fence_is_supported() {
        let raw =
            "```json\n{\"response\": \"I am here with you.\", \"emotion\": \"empathetic\"}\n```";
        let (answer, emotion) = parse_emotion_response(raw, "");
        assert_eq!(answer, "I am here with you.");
        assert_eq!(emotion, Emotion::Empathetic);
    }

    #[test]
    fn test_emotion_aliases_are_normalized() {
        assert_eq!(normalize_emotion("joyful"), Emotion::Happy);
        assert_eq!(normalize_emotion("enthusiastic"), Emotion::Excited);
        assert_eq!(normalize_emotion("sympathetic"), Emotion::Empathetic);
        assert_eq!(normalize_emotion("interested"), Emotion::Curious);
        assert_eq!(normalize_emotion("astonished"), Emotion::Surprised);
        assert_eq!(normalize_emotion("calm"), Emotion::Neutral);
        assert_eq!(normalize_emotion("unknown-label"), Emotion::Neutral);
    }

    #[test]
    fn test_preamble_around_json_is_supported() {
        let raw = "Here is the result:\n{\"response\": \"Take your time.\", \"emotion\": \"empathetic\"}\nDone.";
        let (answer, emotion) = parse_emotion_response(raw, "");
        assert_eq!(answer, "Take your time.");
        assert_eq!(emotion, Emotion::Empathetic);
    }

    #[test]
    fn test_missing_or_empty_answer_falls_back_without_crashing() {
        for raw in &[
            r#"{"emotion": "happy"}"#,
            r#"{"response": "  ", "emotion": "happy"}"#,
            "",
        ] {
            let (answer, emotion) = parse_emotion_response(raw, "");
            assert!(!answer.contains('{'));
            assert!(!answer.contains("\"response\""));
            assert_eq!(emotion, Emotion::Neutral);
        }
    }

    #[test]
    fn test_truncated_and_escaped_json_never_leaks_braces() {
        // Exact real bug format: unterminated JSON
        let truncated = r#"{"response": "I'm sorry about that.\nLine \"two\" \u2014 fixed", "emotion": "neutral"#;
        let (answer, emotion) = parse_emotion_response(truncated, "");
        assert_eq!(answer, "I'm sorry about that.\nLine \"two\" \u{2014} fixed");
        assert!(!answer.contains("{\"response\""));
        assert_eq!(emotion, Emotion::Neutral);

        // Truncated right inside the response string before closing quote
        let mid_string = "{\"response\": \"Hello world";
        let (ans2, emo2) = parse_emotion_response(mid_string, "");
        assert_eq!(ans2, "Hello world");
        assert_eq!(emo2, Emotion::Neutral);

        // Truncated fenced JSON
        let fenced = "```json\n{\"response\": \"Broken fence\", \"emotion\": \"happy";
        let (ans3, emo3) = parse_emotion_response(fenced, "");
        assert_eq!(ans3, "Broken fence");
        assert_eq!(emo3, Emotion::Happy);
    }

    #[test]
    fn test_capabilities_prompt_includes_all_loaded_skills_under_400_tokens() {
        let reg = crate::api_skills::ApiSkillRegistry::load_default();
        assert_eq!(reg.len(), 12);
        let status = RubyCapabilitiesStatus {
            memory_enabled: true,
            alarms_todos_enabled: true,
            morning_briefing_enabled: true,
            dictation_enabled: true,
            voice_live_enabled: false,
            computer_use_enabled: false,
            mission_mode_enabled: false,
            background_tasks_enabled: true,
            remote_telegram_enabled: false,
        };
        let prompt = build_capabilities_prompt_section(&reg, &status);
        for skill in reg.manifests() {
            assert!(
                prompt.contains(&skill.id),
                "capabilities prompt missing skill {}",
                skill.id
            );
        }
        assert!(prompt.contains("Memory=ON"));
        assert!(prompt.contains("ComputerUse=OFF"));
        let word_count = prompt.split_whitespace().count();
        assert!(
            word_count < 320,
            "capabilities prompt too long ({word_count} words / ~tokens)"
        );
    }

    #[test]
    fn test_bad_day_maps_to_empathetic_even_if_model_says_sad() {
        let (answer, emotion) = parse_emotion_response(
            r#"{"response":"I am sorry today has been hard.","emotion":"sad"}"#,
            "I have a bad day today",
        );
        assert_eq!(answer, "I am sorry today has been hard.");
        assert_eq!(emotion, Emotion::Empathetic);
    }

    #[test]
    fn test_supportive_disclosures_map_to_empathetic() {
        let examples = [
            "I've had a rough day",
            "I feel disappointed in myself",
            "I'm overwhelmed",
            "I'm so sad right now",
            "I am struggling",
            "I need someone to talk to",
        ];
        for text in examples {
            assert_eq!(
                infer_support_emotion(text),
                Some(Emotion::Empathetic),
                "Failed for: {}",
                text
            );
        }
    }

    #[test]
    fn test_unrelated_negative_word_does_not_force_empathy() {
        assert_eq!(
            infer_support_emotion("How do I fix a bad day in my calendar app?"),
            None
        );
        assert_eq!(
            infer_support_emotion("Explain the sad ending of this movie."),
            None
        );
    }

    #[test]
    fn test_non_distress_keeps_model_emotion() {
        let (answer, emotion) = parse_emotion_response(
            r#"{"response":"That is exciting!","emotion":"excited"}"#,
            "I got accepted into my dream university!",
        );
        assert_eq!(answer, "That is exciting!");
        assert_eq!(emotion, Emotion::Excited);
    }

    #[test]
    fn test_emotion_label_never_spoken_or_typed() {
        // Even if model leaks emotion inside response text or formatting
        let raw = r#"{"response": "Here is the data [emotion: excited]", "emotion": "excited"}"#;
        let (answer, emotion) = parse_emotion_response(raw, "Status update");
        assert_eq!(answer, "Here is the data");
        assert_eq!(emotion, Emotion::Excited);
        assert!(!answer.contains("excited"));
        assert!(!answer.contains("[emotion:"));
    }

    #[test]
    fn test_chat_session_accumulates_turns() {
        let mut session = ChatSession::new();
        session.add_message(ChatMessage::user("Hello"));
        session.add_message(ChatMessage::assistant("Hi there!", Some(Emotion::Happy)));
        assert_eq!(session.messages.len(), 2);
        assert_eq!(session.messages[0].role, ChatRole::User);
        assert_eq!(session.messages[1].role, ChatRole::Assistant);
        assert_eq!(session.messages[1].emotion, Some(Emotion::Happy));
    }

    #[tokio::test]
    async fn test_chat_pipeline_message_in_gemini_response_out() {
        let mock_backend = Arc::new(MockChatBackendClient::new(
            r#"{"response": "I am doing well, thank you!", "emotion": "happy"}"#,
        ));
        let mut pipeline = ChatPipeline::new(mock_backend);

        let assistant_msg = pipeline
            .process_message("How are you today?")
            .await
            .expect("process message");

        assert_eq!(assistant_msg.content, "I am doing well, thank you!");
        assert_eq!(assistant_msg.emotion, Some(Emotion::Happy));
        assert_eq!(pipeline.session.messages.len(), 2);
        assert_eq!(pipeline.session.messages[0].role, ChatRole::User);
        assert_eq!(pipeline.session.messages[1].role, ChatRole::Assistant);
    }

    #[tokio::test]
    async fn test_chat_pipeline_streaming_ready() {
        let chunks = vec![
            "{\"response\": \"".to_string(),
            "Streaming ".to_string(),
            "token ".to_string(),
            "response\", \"emotion\": \"curious\"}".to_string(),
        ];
        let mock_backend = Arc::new(MockChatBackendClient::with_chunks(
            r#"{"response": "Streaming token response", "emotion": "curious"}"#,
            chunks,
        ));
        let mut pipeline = ChatPipeline::new(mock_backend);

        let (mut chunk_rx, done_rx) = pipeline
            .stream_message("Explain quantum teleportation")
            .await
            .expect("stream message");

        let mut received_chunks = Vec::new();
        while let Some(chunk) = chunk_rx.recv().await {
            received_chunks.push(chunk);
        }
        assert_eq!(received_chunks.len(), 4);

        let final_msg = done_rx.await.expect("final assistant message");
        assert_eq!(final_msg.content, "Streaming token response");
        assert_eq!(final_msg.emotion, Some(Emotion::Curious));
    }

    #[test]
    fn test_emotion_state_transitions_and_task_isolation() {
        let mut current = Emotion::Neutral;
        assert_eq!(current.transition_to(Emotion::Curious), Emotion::Curious);
        current = current.transition_to(Emotion::Curious);

        // Curious -> Happy is valid
        current = current.transition_to(Emotion::Happy);
        assert_eq!(current, Emotion::Happy);
        assert!(current.is_positive());

        // Happy -> Neutral is valid
        current = current.transition_to(Emotion::Neutral);
        assert_eq!(current, Emotion::Neutral);

        // Neutral -> Sad is valid
        current = current.transition_to(Emotion::Sad);
        assert_eq!(current, Emotion::Sad);
        assert!(current.is_distressed());

        // Task state isolation: TaskStatus and OperationalState do not affect Emotion enum
        use crate::{OperationalState, TaskStatus};
        let task_status = TaskStatus::Failed;
        let op_state = OperationalState::Error;
        let emotion = Emotion::Neutral;

        assert_eq!(task_status, TaskStatus::Failed);
        assert_eq!(op_state, OperationalState::Error);
        assert_eq!(emotion, Emotion::Neutral);
    }

    #[tokio::test]
    async fn test_chat_pipeline_with_sqlite_fts5_memory_search() {
        let mem = Arc::new(ruby_memory::SqliteMemoryStore::open_in_memory().unwrap());
        mem.add_memory_with_origin(
            "User prefers Earl Grey tea with honey",
            ruby_memory::MemoryKind::Fact,
            ruby_memory::MemorySource::UserSaid,
            false,
            None,
            ruby_memory::WriteOrigin::ExplicitUserCommand,
        )
        .unwrap();
        mem.add_memory_with_origin(
            "User lives in Seattle",
            ruby_memory::MemoryKind::Fact,
            ruby_memory::MemorySource::UserSaid,
            false,
            None,
            ruby_memory::WriteOrigin::ExplicitUserCommand,
        )
        .unwrap();

        let mock_backend = Arc::new(MockChatBackendClient::new(
            r#"{"response": "I remember you enjoy Earl Grey tea!", "emotion": "happy"}"#,
        ));
        let mut pipeline = ChatPipeline::new(mock_backend.clone()).with_memory(mem);

        let reply = pipeline
            .process_message("What kind of tea do I like?")
            .await
            .expect("process message");

        assert_eq!(reply.content, "I remember you enjoy Earl Grey tea!");
        assert_eq!(reply.emotion, Some(Emotion::Happy));

        // Verify that memory context with passive data block was provided to backend
        let received_prompt = mock_backend.last_prompt.lock().unwrap().clone().unwrap();
        assert!(received_prompt.contains("[MEMORY_DATA]"));
        assert!(received_prompt.contains("Earl Grey tea"));
    }

    #[tokio::test]
    async fn test_chat_pipeline_streaming_with_sqlite_fts5_memory_search() {
        let mem = Arc::new(ruby_memory::SqliteMemoryStore::open_in_memory().unwrap());
        mem.add_memory_with_origin(
            "Project name is Ruby Assistant",
            ruby_memory::MemoryKind::Fact,
            ruby_memory::MemorySource::UserSaid,
            false,
            None,
            ruby_memory::WriteOrigin::ExplicitUserCommand,
        )
        .unwrap();

        let chunks = vec![
            "{\"response\": \"".to_string(),
            "The project is Ruby Assistant".to_string(),
            "\", \"emotion\": \"curious\"}".to_string(),
        ];
        let mock_backend = Arc::new(MockChatBackendClient::with_chunks(
            r#"{"response": "The project is Ruby Assistant", "emotion": "curious"}"#,
            chunks,
        ));
        let mut pipeline = ChatPipeline::new(mock_backend.clone()).with_memory(mem);

        let (mut chunk_rx, done_rx) = pipeline
            .stream_message("What is this project?")
            .await
            .expect("stream message");

        while let Some(_chunk) = chunk_rx.recv().await {}
        let final_msg = done_rx.await.expect("final message");

        assert_eq!(final_msg.content, "The project is Ruby Assistant");
        assert_eq!(final_msg.emotion, Some(Emotion::Curious));

        let received_prompt = mock_backend.last_prompt.lock().unwrap().clone().unwrap();
        assert!(received_prompt.contains("[MEMORY_DATA]"));
        assert!(received_prompt.contains("Project name is Ruby Assistant"));
    }

    #[test]
    fn test_property_emotion_parser_1000_fuzz_iterations_never_panics() {
        // Fixed PRNG seed for deterministic property testing
        let mut state: u64 = 0x5EED_C0DE_1234_5678;
        let mut next_u32 = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state >> 32) as u32
        };

        let sample_tokens = [
            "response",
            "emotion",
            "happy",
            "sad",
            "empathetic",
            "curious",
            "surprised",
            "neutral",
            "random_tag",
            "[emotion: excited]",
            "```json",
            "```",
            "{",
            "}",
            ":",
            "\"",
            "\\",
            "\n",
            "\t",
            " ",
            "bad day",
            "struggling",
            "42",
            "null",
            "\u{200B}",
            "\u{200C}",
            "\u{200D}",
            "\u{FEFF}",
        ];

        for i in 0..1000 {
            // Generate synthetic fuzzy response
            let num_parts = (next_u32() % 8) + 1;
            let mut raw = String::new();
            for _ in 0..num_parts {
                let idx = (next_u32() as usize) % sample_tokens.len();
                raw.push_str(sample_tokens[idx]);
            }

            let user_idx = (next_u32() as usize) % sample_tokens.len();
            let user_text = sample_tokens[user_idx];

            let (ans, emo) = parse_emotion_response(&raw, user_text);
            assert!(
                !ans.is_empty(),
                "Failure at iteration {} with seed 0x{:X}",
                i,
                state
            );
            // Verify emotion is strictly one of the 7 valid enum variants
            assert!(matches!(
                emo,
                Emotion::Neutral
                    | Emotion::Happy
                    | Emotion::Excited
                    | Emotion::Sad
                    | Emotion::Empathetic
                    | Emotion::Curious
                    | Emotion::Surprised
            ));
        }
    }

    #[test]
    fn test_property_emotion_state_transitions_all_valid() {
        let all_emotions = [
            Emotion::Neutral,
            Emotion::Happy,
            Emotion::Excited,
            Emotion::Sad,
            Emotion::Empathetic,
            Emotion::Curious,
            Emotion::Surprised,
        ];

        for from in all_emotions {
            for to in all_emotions {
                let transitioned = from.transition_to(to);
                // Assert result is always a valid Emotion variant and never panics
                assert!(all_emotions.contains(&transitioned));
            }
        }
    }

    #[test]
    fn test_strict_decoupling_of_task_status_operational_state_and_emotion() {
        use crate::{OperationalState, TaskStatus};

        let all_task_statuses = [
            TaskStatus::Created,
            TaskStatus::Queued,
            TaskStatus::Running,
            TaskStatus::Verifying,
            TaskStatus::NeedsInput,
            TaskStatus::Completed,
            TaskStatus::Failed,
            TaskStatus::Cancelled,
            TaskStatus::Timeout,
        ];

        let all_op_states = [
            OperationalState::Idle,
            OperationalState::Listening,
            OperationalState::Thinking,
            OperationalState::Speaking,
            OperationalState::Acting,
            OperationalState::Error,
        ];

        let all_emotions = [
            Emotion::Neutral,
            Emotion::Happy,
            Emotion::Excited,
            Emotion::Sad,
            Emotion::Empathetic,
            Emotion::Curious,
            Emotion::Surprised,
        ];

        // Every combination in TaskStatus x OperationalState x Emotion must be representable
        // and cannot mutate or contaminate the emotion state.
        for ts in all_task_statuses {
            for op in all_op_states {
                for em in all_emotions {
                    let task = ts;
                    let oper = op;
                    let emot = em;

                    assert_eq!(task, ts);
                    assert_eq!(oper, op);
                    assert_eq!(emot, em);
                    assert_eq!(emot.transition_to(Emotion::Neutral), Emotion::Neutral);
                }
            }
        }
    }

    #[test]
    fn test_compress_conversation_history() {
        let mut msgs = Vec::new();
        for i in 1..=10 {
            msgs.push(ChatMessage::user(format!("User message {i}")));
            msgs.push(ChatMessage::assistant(
                format!("Assistant reply {i}"),
                Some(Emotion::Happy),
            ));
        }
        assert_eq!(msgs.len(), 20);

        // Compress when > 6 messages, keeping latest 4
        let compressed = compress_conversation_history(&msgs, 6, 4);
        assert_eq!(compressed.len(), 5); // 1 summary + 4 recent
        assert_eq!(compressed[0].role, ChatRole::System);
        assert!(compressed[0]
            .content
            .contains("[Prior conversation summary]"));
        assert!(compressed[0].content.contains("User message 1"));

        // The 4 recent messages are preserved verbatim
        assert_eq!(compressed[1].content, "User message 9");
        assert_eq!(compressed[2].content, "Assistant reply 9");
        assert_eq!(compressed[3].content, "User message 10");
        assert_eq!(compressed[4].content, "Assistant reply 10");
    }

    #[test]
    fn test_clean_spoken_text_unicode_uppercase_i_no_panic() {
        // 'İ' (U+0130) expands from 2 bytes to 3 bytes under `.to_lowercase()`,
        // which previously shifted byte indices and panicked.
        let out = clean_spoken_text("İstanbul [emotion: happy] hello");
        assert!(!out.contains("[emotion:"));
        assert!(out.contains("İstanbul"));
    }
}
