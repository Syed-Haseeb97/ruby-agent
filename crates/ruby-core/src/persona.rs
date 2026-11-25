//! Persona, Language Preference, and Streaming Sentence-by-Sentence TTS (Part 2.6).

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonaMode {
    #[default]
    Neutral,
    Butler,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyLanguage {
    #[default]
    English,
    Hinglish,
    TamilEnglish,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaConfig {
    pub mode: PersonaMode,
    pub user_name: String,
    pub language: ReplyLanguage,
    pub streaming_tts_enabled: bool,
}

impl Default for PersonaConfig {
    fn default() -> Self {
        Self {
            mode: PersonaMode::Neutral,
            user_name: "Haseeb".to_string(),
            language: ReplyLanguage::English,
            streaming_tts_enabled: true,
        }
    }
}

/// Builds a system-prompt instruction fragment for Persona + ReplyLanguage.
/// Persona only changes wording, NEVER policy or confirmation rules.
pub fn persona_system_prompt_fragment(cfg: &PersonaConfig) -> String {
    let persona_line = match cfg.mode {
        PersonaMode::Neutral => "Tone: Neutral, clear, and direct.".to_string(),
        PersonaMode::Butler => {
            let name = if cfg.user_name.trim().is_empty() {
                "sir"
            } else {
                cfg.user_name.trim()
            };
            format!(
                "Tone: Dry, crisp butler persona addressing the user as '{name}'. \
                 Keep replies short and dry—never longer than a neutral reply. \
                 Persona changes wording only and NEVER bypasses safety, policy, or confirmation rules."
            )
        }
    };

    let lang_line = match cfg.language {
        ReplyLanguage::English => "Reply in natural English.",
        ReplyLanguage::Hinglish => {
            "Reply in natural Hinglish (conversational Hindi-English mix in Latin script) unless code or technical terms require English."
        }
        ReplyLanguage::TamilEnglish => {
            "Reply in natural Tamil-English (conversational Tamil-English mix in Latin script) unless code or technical terms require English."
        }
    };

    format!("{persona_line} {lang_line}")
}

/// Splits text into speakable sentences for fast streaming TTS, avoiding false
/// splits on numbers (`3.14`, `v1.2`), common abbreviations (`Mr.`, `Dr.`, `e.g.`,
/// `i.e.`, `Rs.`, `etc.`, `St.`, `a.m.`, `p.m.`), and Hinglish/Tamil-English
/// phrasing.
pub fn split_sentences_for_streaming(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let abbreviations = [
        "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "st.", "vs.", "etc.", "e.g.", "i.e.",
        "rs.", "no.", "fig.", "approx.", "a.m.", "p.m.",
    ];

    let chars: Vec<char> = trimmed.chars().collect();
    let mut sentences = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;

    while i < chars.len() {
        let c = chars[i];
        let is_term = c == '.' || c == '!' || c == '?' || c == '\n';
        if is_term {
            let mut should_split = true;

            if c == '.' {
                // Only treat '.' as a sentence boundary if followed by whitespace or end-of-string
                // (prevents splitting inside 3.14, v1.2, a.m., e.g., example.com).
                let next_is_boundary = i + 1 >= chars.len() || chars[i + 1].is_whitespace();
                if !next_is_boundary {
                    should_split = false;
                }

                // Ellipsis `...`
                if i + 1 < chars.len() && chars[i + 1] == '.' {
                    should_split = false;
                }

                // Abbreviation check
                if should_split {
                    let word_start = chars[start..=i]
                        .iter()
                        .rposition(|ch| ch.is_whitespace())
                        .map(|p| start + p + 1)
                        .unwrap_or(start);
                    let token: String = chars[word_start..=i].iter().collect();
                    let lower = token.to_ascii_lowercase();
                    if abbreviations.contains(&lower.as_str()) {
                        should_split = false;
                    }
                }
            }

            if should_split {
                let end = i + 1;
                let seg: String = chars[start..end].iter().collect();
                let clean = seg.trim();
                if !clean.is_empty() {
                    sentences.push(clean.to_string());
                }
                start = end;
                while start < chars.len() && chars[start].is_whitespace() {
                    start += 1;
                }
                i = start;
                continue;
            }
        }
        i += 1;
    }

    if start < chars.len() {
        let tail: String = chars[start..].iter().collect();
        let clean = tail.trim();
        if !clean.is_empty() {
            sentences.push(clean.to_string());
        }
    }

    sentences
}

#[async_trait::async_trait]
pub trait SentenceAudioSink: Send + Sync {
    async fn speak_sentence(&self, sentence: &str, cancel: &Arc<AtomicBool>) -> Result<(), String>;
}

/// Streams sentences one by one so the first full sentence starts speaking
/// immediately while subsequent sentences are queued; aborts immediately when
/// `cancel` is set (Esc or new request).
pub async fn stream_speak_sentences(
    text: &str,
    sink: &dyn SentenceAudioSink,
    cancel: Arc<AtomicBool>,
) -> Result<usize, String> {
    let sentences = split_sentences_for_streaming(text);
    let mut spoken = 0usize;
    for s in sentences {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        sink.speak_sentence(&s, &cancel).await?;
        spoken += 1;
        if cancel.load(Ordering::SeqCst) {
            break;
        }
    }
    Ok(spoken)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeSink {
        spoken: Arc<Mutex<Vec<String>>>,
        cancel_after: Option<usize>,
    }

    #[async_trait::async_trait]
    impl SentenceAudioSink for FakeSink {
        async fn speak_sentence(
            &self,
            sentence: &str,
            cancel: &Arc<AtomicBool>,
        ) -> Result<(), String> {
            let mut g = self.spoken.lock().unwrap();
            g.push(sentence.to_string());
            if let Some(n) = self.cancel_after {
                if g.len() >= n {
                    cancel.store(true, Ordering::SeqCst);
                }
            }
            Ok(())
        }
    }

    #[test]
    fn test_sentence_splitting_abbreviations_numbers_hinglish() {
        let text =
            "Dr. Sharma said Rs. 450.50 is ready, yaar! Next alarm is at 6.30 a.m. tomorrow? Done.";
        let parts = split_sentences_for_streaming(text);
        assert_eq!(
            parts,
            vec![
                "Dr. Sharma said Rs. 450.50 is ready, yaar!",
                "Next alarm is at 6.30 a.m. tomorrow?",
                "Done."
            ]
        );
    }

    #[tokio::test]
    async fn test_streaming_tts_cancel_mid_stream() {
        let spoken = Arc::new(Mutex::new(Vec::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let sink = FakeSink {
            spoken: spoken.clone(),
            cancel_after: Some(1),
        };

        let count = stream_speak_sentences(
            "First sentence starts fast. Second sentence should not play. Third sentence skipped.",
            &sink,
            cancel,
        )
        .await
        .unwrap();

        assert_eq!(count, 1);
        assert_eq!(
            spoken.lock().unwrap().as_slice(),
            &["First sentence starts fast."]
        );
    }

    #[test]
    fn test_persona_prompt_fragment_never_overrides_policy() {
        let cfg = PersonaConfig {
            mode: PersonaMode::Butler,
            user_name: "Haseeb".into(),
            language: ReplyLanguage::TamilEnglish,
            streaming_tts_enabled: true,
        };
        let frag = persona_system_prompt_fragment(&cfg);
        assert!(frag.contains("Haseeb"));
        assert!(frag.contains("NEVER bypasses safety"));
        assert!(frag.contains("Tamil-English"));
    }
}
