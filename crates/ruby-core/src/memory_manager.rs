//! Memory Manager: Proposed Memories (Part B), Hybrid Meaning Recall & Embeddings (Part C),
//! Conversation Summaries & Private Chat (Part D), and Write-Origin/Privacy Enforcement (Part F).

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

use ruby_gemini::{ChatClient, ChatMessage, ChatRole};
use ruby_memory::{
    validate_memory_text, MemoryEntry, MemoryKind, MemoryProposal, MemorySource, MemoryStore,
    SqliteMemoryStore,
};

use crate::logging::RedactedJsonLogger;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemorySettings {
    pub proposals_enabled: bool,
    pub max_proposals_per_day: usize,
    pub pause_for_session: bool,
    pub summaries_enabled: bool,
    pub summary_retention_days: i64,
    pub recall_token_budget: usize,
    pub embeddings_enabled: bool,
}

impl Default for MemorySettings {
    fn default() -> Self {
        Self {
            proposals_enabled: true,
            max_proposals_per_day: 5,
            pause_for_session: false,
            summaries_enabled: true,
            summary_retention_days: 90,
            recall_token_budget: 400,
            embeddings_enabled: true,
        }
    }
}

/// Part F1: Strict write-origin guard (re-exported from `ruby_memory`).
pub use ruby_memory::{is_allowed_memory_write, WriteOrigin};

/// Part F3: Never log memory text — log IDs, counts, and timings only.
pub fn log_memory_event(
    logger: &RedactedJsonLogger,
    op: &str,
    ids: &[i64],
    count: usize,
    elapsed_ms: u64,
) {
    logger.log(
        "INFO",
        "memory_privacy",
        &format!("op={op} ids={ids:?} count={count} elapsed_ms={elapsed_ms}"),
    );
}

#[derive(Debug, Clone, Deserialize)]
struct ExtractedCandidate {
    text: String,
    kind: Option<String>,
}

/// Part B1 & B3: Extracts up to 2 memory candidates strictly from the USER's message
/// (never from model replies, emails, web pages, or tool output). Never saves automatically.
pub async fn extract_and_propose_from_user_message(
    user_message: &str,
    client: &dyn ChatClient,
    store: &SqliteMemoryStore,
    settings: &MemorySettings,
    now_utc: DateTime<Utc>,
) -> Result<Vec<MemoryProposal>, String> {
    if !settings.proposals_enabled || settings.pause_for_session {
        return Ok(Vec::new());
    }
    let trimmed = user_message.trim();
    if trimmed.len() < 8 {
        return Ok(Vec::new());
    }
    let lower = trimmed.to_ascii_lowercase();
    let small_talk = [
        "hi",
        "hello",
        "hey",
        "thanks",
        "thank you",
        "ok",
        "okay",
        "bye",
    ];
    if small_talk.contains(&lower.as_str()) {
        return Ok(Vec::new());
    }
    if validate_memory_text(trimmed).is_err() {
        return Ok(Vec::new());
    }
    if store.is_suppressed(trimmed).unwrap_or(false) {
        return Ok(Vec::new());
    }

    let day_start = (now_utc - Duration::hours(24)).to_rfc3339();
    let existing_today = store.count_proposals_since(&day_start).unwrap_or(0);
    let remaining_today = settings
        .max_proposals_per_day
        .saturating_sub(existing_today);
    if remaining_today == 0 {
        return Ok(Vec::new());
    }

    let sys = "Extract at most 2 durable personal facts/preferences/projects/routines from the USER message ONLY. \
        Skip small talk, questions, and one-off commands. \
        Return ONLY valid JSON array: [{\"text\": \"...\", \"kind\": \"preference|fact|person|project|routine|other\"}]. \
        If nothing worth remembering, return [].";
    let history = vec![
        ChatMessage {
            role: ChatRole::System,
            content: sys.to_string(),
        },
        ChatMessage {
            role: ChatRole::User,
            content: trimmed.to_string(),
        },
    ];
    let resp = match client.send_message(&history, trimmed).await {
        Ok(r) => r,
        Err(_) => return Ok(Vec::new()),
    };

    let json_slice = extract_json_array(&resp.text);
    let parsed: Vec<ExtractedCandidate> = match serde_json::from_str(json_slice) {
        Ok(v) => v,
        Err(_) => return Ok(Vec::new()),
    };

    let existing = store.get_recent_memories(100).unwrap_or_default();
    let mut created = Vec::new();
    for cand in parsed.into_iter().take(2.min(remaining_today)) {
        let c_text = cand.text.trim();
        if c_text.is_empty() || validate_memory_text(c_text).is_err() {
            continue;
        }
        if store.is_suppressed(c_text).unwrap_or(false) {
            continue;
        }

        if existing.iter().any(|m| m.text.eq_ignore_ascii_case(c_text)) {
            continue;
        }
        let contradict = find_contradicting_memory(c_text, &existing);

        let proposal = MemoryProposal {
            id: uuid::Uuid::new_v4().to_string(),
            text: c_text.to_string(),
            kind: MemoryKind::parse_str(cand.kind.as_deref().unwrap_or("fact")),
            source: MemorySource::ProposedAccepted,
            supersedes_id: contradict.as_ref().map(|m| m.id),
            supersedes_text: contradict.map(|m| m.text),
            created_at: now_utc.to_rfc3339(),
            expires_at: (now_utc + Duration::hours(24)).to_rfc3339(),
            status: "pending".to_string(),
        };
        if store.insert_proposal(&proposal).is_ok() {
            created.push(proposal);
        }
    }
    Ok(created)
}

fn extract_json_array(raw: &str) -> &str {
    if let (Some(s), Some(e)) = (raw.find('['), raw.rfind(']')) {
        if e >= s {
            return &raw[s..=e];
        }
    }
    "[]"
}

fn find_contradicting_memory(candidate: &str, existing: &[MemoryEntry]) -> Option<MemoryEntry> {
    let cand_lower = candidate.to_ascii_lowercase();
    let prefixes = [
        "i live in ",
        "my name is ",
        "i work at ",
        "my favourite drink is ",
        "my favorite drink is ",
        "i prefer ",
    ];
    for pref in prefixes {
        if cand_lower.starts_with(pref) {
            if let Some(m) = existing
                .iter()
                .find(|e| e.text.to_ascii_lowercase().starts_with(pref))
            {
                return Some(m.clone());
            }
        }
    }
    None
}

/// Part B5: Explicit memory commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExplicitMemoryCommand {
    Remember(String),
    ForgetLast,
    ForgetTopic(String),
    RecallTopic(String),
}

pub fn parse_explicit_memory_command(input: &str) -> Option<ExplicitMemoryCommand> {
    let trimmed = input.trim();
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("remember that ") {
        let orig = trimmed[trimmed.len() - rest.len()..].trim();
        if !orig.is_empty() {
            return Some(ExplicitMemoryCommand::Remember(orig.to_string()));
        }
    }
    if lower == "forget that" || lower == "forget that." {
        return Some(ExplicitMemoryCommand::ForgetLast);
    }
    if let Some(rest) = lower.strip_prefix("forget everything about ") {
        let topic = trimmed[trimmed.len() - rest.len()..].trim();
        if !topic.is_empty() {
            return Some(ExplicitMemoryCommand::ForgetTopic(topic.to_string()));
        }
    }
    if let Some(rest) = lower.strip_prefix("what do you remember about ") {
        let topic = trimmed[trimmed.len() - rest.len()..]
            .trim()
            .trim_end_matches('?');
        if !topic.is_empty() {
            return Some(ExplicitMemoryCommand::RecallTopic(topic.to_string()));
        }
    }
    None
}

#[async_trait]
pub trait EmbeddingProvider: Send + Sync {
    fn model_name(&self) -> &str;
    async fn embed_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String>;
}

pub struct GeminiEmbeddingProvider {
    pub api_key: String,
    pub model: String,
    client: reqwest::Client,
}

impl GeminiEmbeddingProvider {
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            model: "text-embedding-004".to_string(),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(6))
                .build()
                .unwrap_or_default(),
        }
    }
}

#[async_trait]
impl EmbeddingProvider for GeminiEmbeddingProvider {
    fn model_name(&self) -> &str {
        &self.model
    }

    async fn embed_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        if self.api_key.trim().is_empty() {
            return Err("No Gemini API key configured for embeddings".to_string());
        }
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:batchEmbedContents?key={}",
            self.model, self.api_key
        );
        let requests: Vec<serde_json::Value> = texts
            .iter()
            .map(|t| {
                serde_json::json!({
                    "model": format!("models/{}", self.model),
                    "content": { "parts": [{ "text": t }] }
                })
            })
            .collect();
        let resp = self
            .client
            .post(&url)
            .json(&serde_json::json!({ "requests": requests }))
            .send()
            .await
            .map_err(|e| format!("Embedding request failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Embedding HTTP {}", resp.status()));
        }
        let body: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let embs = body["embeddings"]
            .as_array()
            .ok_or_else(|| "Missing embeddings array".to_string())?;
        let mut out = Vec::with_capacity(embs.len());
        for item in embs {
            let vals = item["values"]
                .as_array()
                .ok_or_else(|| "Missing embedding values".to_string())?;
            let vec: Vec<f32> = vals
                .iter()
                .filter_map(|v| v.as_f64().map(|f| f as f32))
                .collect();
            out.push(vec);
        }
        Ok(out)
    }
}

pub fn text_sha256(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub async fn embed_with_cache(
    store: &SqliteMemoryStore,
    provider: &dyn EmbeddingProvider,
    text: &str,
) -> Option<Vec<f32>> {
    let hash = text_sha256(text);
    let model = provider.model_name();
    if let Ok(Some(cached)) = store.get_cached_embedding(&hash, model) {
        return Some(cached);
    }
    if let Ok(mut batch) = provider.embed_batch(&[text.to_string()]).await {
        if let Some(vec) = batch.pop() {
            let _ = store.put_cached_embedding(&hash, model, &vec);
            return Some(vec);
        }
    }
    None
}

pub async fn backfill_embeddings_batch(
    store: &SqliteMemoryStore,
    provider: &dyn EmbeddingProvider,
    batch_size: usize,
) -> usize {
    let model = provider.model_name();
    let todo = store
        .list_memories_needing_embedding(model, batch_size)
        .unwrap_or_default();
    if todo.is_empty() {
        return 0;
    }
    let texts: Vec<String> = todo.iter().map(|(_, t)| t.clone()).collect();
    let Ok(vecs) = provider.embed_batch(&texts).await else {
        return 0;
    };
    let mut updated = 0usize;
    for ((id, text), vec) in todo.into_iter().zip(vecs) {
        let _ = store.put_cached_embedding(&text_sha256(&text), model, &vec);
        if store.set_memory_embedding(id, model, &vec).is_ok() {
            updated += 1;
        }
    }
    updated
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// Part C1 & C3: Hybrid FTS5 + embedding similarity + recency + pin boost.
pub async fn hybrid_recall_memories(
    store: &SqliteMemoryStore,
    embedder: Option<&dyn EmbeddingProvider>,
    query: &str,
    max_items: usize,
    token_budget: usize,
) -> Vec<MemoryEntry> {
    let limit = max_items.clamp(1, 5);
    let mut scores: HashMap<i64, (MemoryEntry, f32)> = HashMap::new();

    let words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(|w| w.to_string())
        .collect();
    if !words.is_empty() {
        let fts_q = words.join(" OR ");
        if let Ok(hits) = store.search_memories(&fts_q, 15) {
            for (rank_idx, m) in hits.into_iter().enumerate() {
                let kw_score = 1.0 / (1.0 + rank_idx as f32);
                scores.insert(m.id, (m, kw_score));
            }
        }
    }

    if let Some(emb) = embedder {
        if let Some(q_vec) = embed_with_cache(store, emb, query).await {
            if let Ok(all_active) = store.list_active_with_embeddings(200) {
                for (m, m_vec_opt) in all_active {
                    if let Some(m_vec) = m_vec_opt {
                        let sim = cosine_similarity(&q_vec, &m_vec).max(0.0);
                        if sim > 0.25 {
                            scores
                                .entry(m.id)
                                .and_modify(|(_, s)| *s += sim * 1.5)
                                .or_insert((m, sim * 1.5));
                        }
                    }
                }
            }
        }
    }

    let mut ranked: Vec<(MemoryEntry, f32)> = scores
        .into_values()
        .map(|(m, mut s)| {
            if m.pinned {
                s += 0.75;
            }
            if m.use_count > 0 {
                s += (m.use_count.min(10) as f32) * 0.02;
            }
            (m, s)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let char_budget = token_budget.saturating_mul(4).max(160);
    let mut used_chars = 0usize;
    let mut selected = Vec::new();
    for (m, _) in ranked.into_iter().take(limit) {
        let len = m.text.len() + 48;
        if !selected.is_empty() && used_chars + len > char_budget {
            break;
        }
        used_chars += len;
        selected.push(m);
    }

    let ids: Vec<i64> = selected.iter().map(|m| m.id).collect();
    let _ = store.mark_memories_used(&ids);
    selected
}

pub async fn generate_and_store_session_summary(
    transcript: &[(String, String)],
    private_chat: bool,
    touched_denylist: bool,
    settings: &MemorySettings,
    client: &dyn ChatClient,
    store: &SqliteMemoryStore,
    now_utc: DateTime<Utc>,
) -> Result<Option<i64>, String> {
    if private_chat || touched_denylist || !settings.summaries_enabled || transcript.is_empty() {
        return Ok(None);
    }

    let formatted: String = transcript
        .iter()
        .take(30)
        .map(|(r, t)| format!("{r}: {t}"))
        .collect::<Vec<_>>()
        .join("\n");

    let sys = "Summarize this conversation in 3 to 6 concise lines covering topics, decisions, and open items. Do not include secrets or passwords.";
    let history = vec![
        ChatMessage {
            role: ChatRole::System,
            content: sys.to_string(),
        },
        ChatMessage {
            role: ChatRole::User,
            content: formatted.clone(),
        },
    ];
    let resp = client
        .send_message(&history, &formatted)
        .await
        .map_err(|e| format!("Summary generation failed: {e}"))?;

    let summary_text = format!(
        "Session summary ({}):\n{}",
        now_utc.format("%Y-%m-%d"),
        resp.text.trim()
    );
    if validate_memory_text(&summary_text).is_err() {
        return Ok(None);
    }
    let id = store
        .add_memory_with_origin(
            &summary_text,
            MemoryKind::Other,
            MemorySource::ChatSummary,
            false,
            None,
            WriteOrigin::ChatSummary,
        )
        .map_err(|e| e.to_string())?;

    let cutoff = (now_utc - Duration::days(settings.summary_retention_days)).to_rfc3339();
    let _ = store.rollup_old_summaries(&cutoff);
    Ok(Some(id))
}

pub fn recall_summaries_by_query(
    store: &SqliteMemoryStore,
    query: &str,
    now_utc: DateTime<Utc>,
) -> Vec<MemoryEntry> {
    let all = store
        .list_memories_filtered(None, Some(MemorySource::ChatSummary), false, false, 50)
        .unwrap_or_default();
    let q = query.to_ascii_lowercase();
    if q.contains("yesterday") {
        let yday = (now_utc - Duration::days(1)).format("%Y-%m-%d").to_string();
        let hits: Vec<MemoryEntry> = all
            .iter()
            .filter(|m| m.created_at.starts_with(&yday) || m.text.contains(&yday))
            .cloned()
            .collect();
        if !hits.is_empty() {
            return hits;
        }
    }
    all.into_iter().take(5).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruby_gemini::{ChatTurnResponse, GeminiError};
    use tempfile::tempdir;

    struct FakeChat {
        reply: String,
    }

    #[async_trait]
    impl ChatClient for FakeChat {
        async fn send_message(
            &self,
            _history: &[ChatMessage],
            _user_msg: &str,
        ) -> Result<ChatTurnResponse, GeminiError> {
            Ok(ChatTurnResponse {
                text: self.reply.clone(),
                detected_emotion: None,
                served_backend: "fake".into(),
            })
        }

        fn last_served_backend(&self) -> String {
            "fake".into()
        }
    }

    struct FakeEmbedder {
        fail: bool,
    }

    #[async_trait]
    impl EmbeddingProvider for FakeEmbedder {
        fn model_name(&self) -> &str {
            "fake-embed"
        }
        async fn embed_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
            if self.fail {
                return Err("network down".into());
            }
            Ok(texts
                .iter()
                .map(|t| {
                    let l = t.to_ascii_lowercase();
                    if l.contains("drink") || l.contains("tea") || l.contains("earl grey") {
                        vec![1.0, 0.0, 0.0]
                    } else {
                        vec![0.0, 1.0, 0.0]
                    }
                })
                .collect())
        }
    }

    #[tokio::test]
    async fn test_proposals_cap_expiry_suppression_and_contradiction_supersede() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let old_id = store
            .add_memory_with_origin(
                "I live in Chennai",
                MemoryKind::Fact,
                MemorySource::UserSaid,
                false,
                None,
                WriteOrigin::ExplicitUserCommand,
            )
            .unwrap();

        let client = FakeChat {
            reply: r#"[
                {"text": "I live in Trichy", "kind": "fact"},
                {"text": "I drink Earl Grey tea", "kind": "preference"},
                {"text": "Extra 3rd item ignored", "kind": "other"}
            ]"#
            .to_string(),
        };
        let now = Utc::now();
        let props = extract_and_propose_from_user_message(
            "I moved and now I live in Trichy, also I drink Earl Grey tea",
            &client,
            &store,
            &MemorySettings::default(),
            now,
        )
        .await
        .unwrap();

        assert_eq!(props.len(), 2, "must cap at 2 candidates");
        assert_eq!(props[0].supersedes_id, Some(old_id));

        store.accept_proposal(&props[0].id, None).unwrap();
        let active = store.get_recent_memories(10).unwrap();
        assert!(!active.iter().any(|m| m.text == "I live in Chennai"));
        assert!(active.iter().any(|m| m.text == "I live in Trichy"));

        store.reject_proposal(&props[1].id).unwrap();
        store.add_suppression("Earl Grey tea").unwrap();
        assert!(store.is_suppressed("I drink Earl Grey tea").unwrap());

        let expired = store
            .list_pending_proposals(&(now + Duration::hours(25)).to_rfc3339())
            .unwrap();
        assert!(expired.is_empty());
    }

    #[tokio::test]
    async fn test_hybrid_recall_meaning_fallback_and_token_budget() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let id = store
            .add_memory_with_origin(
                "I drink Earl Grey tea",
                MemoryKind::Preference,
                MemorySource::UserSaid,
                true,
                None,
                WriteOrigin::ExplicitUserCommand,
            )
            .unwrap();
        let emb_ok = FakeEmbedder { fail: false };
        assert_eq!(backfill_embeddings_batch(&store, &emb_ok, 10).await, 1);

        let hits =
            hybrid_recall_memories(&store, Some(&emb_ok), "what's my favourite drink?", 5, 400)
                .await;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, id);

        let emb_fail = FakeEmbedder { fail: true };
        let kw_hits = hybrid_recall_memories(&store, Some(&emb_fail), "Earl Grey", 5, 400).await;
        assert_eq!(kw_hits.len(), 1);
    }

    #[tokio::test]
    async fn test_private_chat_blocks_summary_and_write_origin_enforced() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let client = FakeChat {
            reply: "Discussed Rust memory architecture.".into(),
        };
        let transcript = vec![("user".into(), "Let's design memory".into())];

        let blocked = generate_and_store_session_summary(
            &transcript,
            true,
            false,
            &MemorySettings::default(),
            &client,
            &store,
            Utc::now(),
        )
        .await
        .unwrap();
        assert!(blocked.is_none());

        assert!(is_allowed_memory_write(WriteOrigin::ExplicitUserCommand));
        assert!(is_allowed_memory_write(WriteOrigin::AcceptedProposal));
        assert!(is_allowed_memory_write(WriteOrigin::ChatSummary));
        assert!(!is_allowed_memory_write(WriteOrigin::ExternalEmail));
        assert!(!is_allowed_memory_write(WriteOrigin::WebPage));
        assert!(!is_allowed_memory_write(WriteOrigin::ToolOutput));
        assert!(!is_allowed_memory_write(WriteOrigin::OtherTelegramSender));
        assert!(!is_allowed_memory_write(WriteOrigin::ModelGenerated));
    }

    #[test]
    fn test_memory_privacy_log_never_contains_memory_text() {
        let dir = tempdir().unwrap();
        let logger = RedactedJsonLogger::new(dir.path().to_path_buf());
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let sensitive_text = "Private journal note: telescope-alpha-99 is my secret birthday wish";
        let id = store
            .add_memory_with_origin(
                sensitive_text,
                MemoryKind::Fact,
                MemorySource::UserSaid,
                false,
                None,
                WriteOrigin::ExplicitUserCommand,
            )
            .unwrap();
        log_memory_event(&logger, "recall", &[id], 1, 12);
        let content = std::fs::read_to_string(logger.current_log_path()).unwrap();
        assert!(content.contains(&format!("ids=[{id}]")));
        assert!(content.contains("count=1"));
        assert!(!content.contains("telescope-alpha-99"));
        assert!(!content.contains("Private journal note"));
    }

    #[tokio::test]
    async fn test_hybrid_recall_item_cap_5() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        for i in 0..8 {
            store
                .add_memory_with_origin(
                    &format!("Rust workspace milestone note {i}"),
                    MemoryKind::Project,
                    MemorySource::UserSaid,
                    false,
                    None,
                    WriteOrigin::ExplicitUserCommand,
                )
                .unwrap();
        }
        let hits = hybrid_recall_memories(&store, None, "Rust workspace milestone", 10, 2000).await;
        assert_eq!(
            hits.len(),
            5,
            "recall must cap at 5 items even when max_items=10"
        );
    }

    #[tokio::test]
    async fn test_hybrid_recall_char_budget_cutoff() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        // token_budget=50 => char_budget = (50*4).max(160) = 200 chars.
        // Each memory text is ~85 chars (+48 overhead = ~133 chars), so only 1 fits in 200 chars.
        for i in 0..4 {
            let text = format!(
                "Workspace benchmark architecture detail number {i} for memory budget verification"
            );
            store
                .add_memory_with_origin(
                    &text,
                    MemoryKind::Fact,
                    MemorySource::UserSaid,
                    false,
                    None,
                    WriteOrigin::ExplicitUserCommand,
                )
                .unwrap();
        }
        let hits =
            hybrid_recall_memories(&store, None, "Workspace benchmark architecture", 5, 50).await;
        assert_eq!(
            hits.len(),
            1,
            "char budget must cut off before exceeding 200 chars"
        );
    }

    #[tokio::test]
    async fn test_hybrid_recall_pin_and_recency_ordering() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let unpinned_id = store
            .add_memory_with_origin(
                "Coffee preference: black Americano",
                MemoryKind::Preference,
                MemorySource::UserSaid,
                false,
                None,
                WriteOrigin::ExplicitUserCommand,
            )
            .unwrap();
        let pinned_id = store
            .add_memory_with_origin(
                "Coffee preference: iced espresso",
                MemoryKind::Preference,
                MemorySource::UserSaid,
                true,
                None,
                WriteOrigin::ExplicitUserCommand,
            )
            .unwrap();
        let hits = hybrid_recall_memories(&store, None, "Coffee preference", 5, 400).await;
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].id, pinned_id,
            "pinned memory must rank above unpinned"
        );
        assert_eq!(hits[1].id, unpinned_id);

        // Now boost unpinned's use_count and verify it scores higher than an unused unpinned peer
        let unused_id = store
            .add_memory_with_origin(
                "Coffee preference: cold brew",
                MemoryKind::Preference,
                MemorySource::UserSaid,
                false,
                None,
                WriteOrigin::ExplicitUserCommand,
            )
            .unwrap();
        store
            .mark_memories_used(&[unpinned_id, unpinned_id, unpinned_id])
            .unwrap();
        let hits2 = hybrid_recall_memories(&store, None, "Coffee preference", 5, 400).await;
        let pos_used = hits2.iter().position(|m| m.id == unpinned_id).unwrap();
        let pos_unused = hits2.iter().position(|m| m.id == unused_id).unwrap();
        assert!(
            pos_used < pos_unused,
            "used memory should rank above unused peer"
        );
    }

    #[tokio::test]
    async fn test_daily_proposal_cap_5() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let settings = MemorySettings {
            max_proposals_per_day: 5,
            ..Default::default()
        };
        let now = Utc::now();

        for round in 0..3 {
            let client = FakeChat {
                reply: format!(
                    r#"[{{"text": "User hobby item {round}a", "kind": "fact"}}, {{"text": "User hobby item {round}b", "kind": "fact"}}]"#
                ),
            };
            let _ = extract_and_propose_from_user_message(
                &format!("I enjoy hobby item {round}a and {round}b every week"),
                &client,
                &store,
                &settings,
                now,
            )
            .await
            .unwrap();
        }
        // After 3 rounds of 2 proposals (6 > 5), the 3rd round was blocked or capped at 5
        let pending = store
            .list_pending_proposals(&(now - Duration::hours(1)).to_rfc3339())
            .unwrap();
        assert!(
            pending.len() <= 5,
            "daily proposal count must not exceed 5, got {}",
            pending.len()
        );

        // Subsequent call on the same day must produce 0 proposals
        let client_extra = FakeChat {
            reply: r#"[{"text": "Extra seventh proposal", "kind": "fact"}]"#.to_string(),
        };
        let extra = extract_and_propose_from_user_message(
            "I also like extra seventh proposal",
            &client_extra,
            &store,
            &settings,
            now,
        )
        .await
        .unwrap();
        assert!(
            extra.is_empty(),
            "must not create proposals once daily cap of 5 is reached"
        );
    }

    #[tokio::test]
    async fn test_90_day_summary_retention_rollup() {
        let store = SqliteMemoryStore::open_in_memory().unwrap();
        let now = Utc::now();
        let summary_id = store
            .add_memory_with_origin(
                "Session summary (recent): discussed memory tests",
                MemoryKind::Other,
                MemorySource::ChatSummary,
                false,
                None,
                WriteOrigin::ChatSummary,
            )
            .unwrap();

        // A summary created today must be retained under the 90-day cutoff
        let retention_cutoff_90d = (now - Duration::days(90)).to_rfc3339();
        assert_eq!(
            store.rollup_old_summaries(&retention_cutoff_90d).unwrap(),
            0
        );

        // Once the 90-day retention window has elapsed (simulated 91 days later), it rolls up
        let simulated_91d_later_cutoff = (now + Duration::days(1)).to_rfc3339();
        let rolled = store
            .rollup_old_summaries(&simulated_91d_later_cutoff)
            .unwrap();
        assert_eq!(rolled, 1);

        let active_summaries = store
            .list_memories_filtered(None, Some(MemorySource::ChatSummary), false, false, 20)
            .unwrap();
        assert_eq!(active_summaries.len(), 1);
        assert!(active_summaries[0].text.starts_with("Monthly digest"));
        assert_ne!(active_summaries[0].id, summary_id);
    }

    fn collect_rs_files_recursive(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files_recursive(&path, out);
            } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }

    #[test]
    fn test_no_production_calls_to_legacy_memory_wrappers() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let crates_dir = manifest_dir.parent().unwrap();
        let mut files = Vec::new();
        for entry in std::fs::read_dir(crates_dir).unwrap() {
            let crate_src = entry.unwrap().path().join("src");
            if crate_src.is_dir() {
                collect_rs_files_recursive(&crate_src, &mut files);
            }
        }
        assert!(
            files.len() >= 40,
            "Expected to scan at least 40 .rs files recursively, scanned {}",
            files.len()
        );
        let mut violations = Vec::new();
        for file_path in &files {
            let content = std::fs::read_to_string(file_path).unwrap();
            for (idx, line) in content.lines().enumerate() {
                if line.contains("#[cfg(test)]") || line.contains("mod tests") {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.starts_with("//") {
                    continue;
                }
                if trimmed.contains(".add_memory(") || trimmed.contains(".add_memory_full(") {
                    violations.push(format!("{}:{}", file_path.display(), idx + 1));
                }
            }
        }
        assert!(
            violations.is_empty(),
            "Found non-test calls to legacy default-origin memory wrappers: {violations:?}"
        );
    }

    #[test]
    fn test_no_deprecated_gemini_models_in_non_test_code() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let crates_dir = manifest_dir.parent().unwrap();
        let deprecated = [
            "gemini-3-flash-preview",
            "gemini-2.5-flash",
            "gemini-2.0-flash-exp",
        ];
        let mut files = Vec::new();
        for entry in std::fs::read_dir(crates_dir).unwrap() {
            let crate_src = entry.unwrap().path().join("src");
            if crate_src.is_dir() {
                collect_rs_files_recursive(&crate_src, &mut files);
            }
        }
        let mut violations = Vec::new();
        for file_path in &files {
            let content = std::fs::read_to_string(file_path).unwrap();
            for (idx, line) in content.lines().enumerate() {
                if line.contains("#[cfg(test)]") || line.contains("mod tests") {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.starts_with("//") {
                    continue;
                }
                for model in deprecated {
                    if trimmed.contains(model) {
                        violations.push(format!("{}:{} ({model})", file_path.display(), idx + 1));
                    }
                }
            }
        }
        let frontend_src = crates_dir.join("ruby-desktop").join("frontend").join("src");
        if frontend_src.is_dir() {
            for entry in std::fs::read_dir(&frontend_src).unwrap().flatten() {
                let p = entry.path();
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.contains(".test.") {
                    let content = std::fs::read_to_string(&p).unwrap();
                    for (idx, line) in content.lines().enumerate() {
                        for model in deprecated {
                            if line.contains(model) {
                                violations.push(format!("{}:{} ({model})", p.display(), idx + 1));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            violations.is_empty(),
            "Found deprecated Gemini model literals in non-test code: {violations:?}"
        );
    }
}
