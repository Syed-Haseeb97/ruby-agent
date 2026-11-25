//! Read-only provider traits, data models, HTML/quote sanitization, and Outlook stub (Part 2.1 & 2.2).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_EMAILS_PER_ACCOUNT: usize = 100;
pub const MAX_BODY_CHARS: usize = 1500;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BriefingError {
    #[error("invalid_grant: {0}")]
    InvalidGrant(String),
    #[error("Authentication failed: {0}")]
    Auth(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Provider error: {0}")]
    Other(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccountKind {
    GoogleOAuth,
    GenericImap,
    OutlookStub,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConnectedAccountConfig {
    pub id: String,
    pub label: String,
    pub email: String,
    pub kind: AccountKind,
    #[serde(default)]
    pub imap_host: Option<String>,
    #[serde(default)]
    pub imap_port: Option<u16>,
    #[serde(default)]
    pub needs_reconnect: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmailMessage {
    pub id: String,
    pub account_id: String,
    pub account_label: String,
    pub from: String,
    pub subject: String,
    pub snippet_or_body: String,
    pub received_at_utc: DateTime<Utc>,
    pub is_unread: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarEvent {
    pub id: String,
    pub account_id: String,
    pub account_label: String,
    pub title: String,
    pub start_utc: DateTime<Utc>,
    pub end_utc: DateTime<Utc>,
    pub all_day: bool,
    pub location: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskItem {
    pub id: String,
    pub source_label: String,
    pub title: String,
    pub due_utc: Option<DateTime<Utc>>,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountCheckStatus {
    pub account_id: String,
    pub label: String,
    pub unread_count: usize,
    pub ok: bool,
    pub needs_reconnect: bool,
    pub status_line: String,
}

#[async_trait]
pub trait MailProvider: Send + Sync {
    fn account_id(&self) -> &str;
    fn account_label(&self) -> &str;
    async fn fetch_recent_emails(
        &self,
        since_utc: DateTime<Utc>,
        max_count: usize,
    ) -> Result<Vec<EmailMessage>, BriefingError>;
}

#[async_trait]
pub trait CalendarProvider: Send + Sync {
    fn account_id(&self) -> &str;
    fn account_label(&self) -> &str;
    async fn fetch_events(
        &self,
        start_utc: DateTime<Utc>,
        end_utc: DateTime<Utc>,
    ) -> Result<Vec<CalendarEvent>, BriefingError>;
}

#[async_trait]
pub trait TaskProvider: Send + Sync {
    fn source_label(&self) -> &str;
    async fn fetch_tasks(&self) -> Result<Vec<TaskItem>, BriefingError>;
}

/// Outlook / Microsoft Graph provider stub (Part 2.1: stubbed, not built yet).
pub struct OutlookProviderStub {
    pub account_id: String,
    pub account_label: String,
}

#[async_trait]
impl MailProvider for OutlookProviderStub {
    fn account_id(&self) -> &str {
        &self.account_id
    }
    fn account_label(&self) -> &str {
        &self.account_label
    }
    async fn fetch_recent_emails(
        &self,
        _since_utc: DateTime<Utc>,
        _max_count: usize,
    ) -> Result<Vec<EmailMessage>, BriefingError> {
        Err(BriefingError::Other(
            "Outlook / Microsoft Graph provider is stubbed and not implemented yet.".to_string(),
        ))
    }
}

#[async_trait]
impl CalendarProvider for OutlookProviderStub {
    fn account_id(&self) -> &str {
        &self.account_id
    }
    fn account_label(&self) -> &str {
        &self.account_label
    }
    async fn fetch_events(
        &self,
        _start_utc: DateTime<Utc>,
        _end_utc: DateTime<Utc>,
    ) -> Result<Vec<CalendarEvent>, BriefingError> {
        Err(BriefingError::Other(
            "Outlook / Microsoft Graph calendar provider is stubbed and not implemented yet."
                .to_string(),
        ))
    }
}

/// Strips HTML tags/scripts/styles, removes quoted reply history, collapses whitespace,
/// and truncates to `max_chars` safely on a char boundary.
pub fn sanitize_email_body(raw: &str, max_chars: usize) -> String {
    // 1. Strip <style> and <script> blocks
    let style_re = Regex::new(r"(?is)<(style|script)\b[^>]*>.*?</(style|script)>").unwrap();
    let no_scripts = style_re.replace_all(raw, " ");

    // 2. Strip HTML tags
    let tag_re = Regex::new(r"(?s)<[^>]+>").unwrap();
    let plain = tag_re.replace_all(&no_scripts, " ");

    // 3. Decode common entities
    let decoded = plain
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");

    // 4. Remove quoted reply history ("On ... wrote:", "> ...")
    let mut kept_lines = Vec::new();
    for line in decoded.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('>') {
            continue;
        }
        if trimmed.starts_with("On ") && trimmed.ends_with("wrote:") {
            break;
        }
        if trimmed == "-----Original Message-----" {
            break;
        }
        if !trimmed.is_empty() {
            kept_lines.push(trimmed);
        }
    }

    let joined = kept_lines.join(" ");
    let ws_re = Regex::new(r"\s+").unwrap();
    let normalized = ws_re.replace_all(joined.trim(), " ");

    if normalized.chars().count() > max_chars {
        let mut out: String = normalized.chars().take(max_chars).collect();
        out.push_str("...");
        out
    } else {
        normalized.into_owned()
    }
}

/// Mock providers for deterministic fixture tests (no network).
pub struct MockMailProvider {
    pub id: String,
    pub label: String,
    pub result: Result<Vec<EmailMessage>, BriefingError>,
}

#[async_trait]
impl MailProvider for MockMailProvider {
    fn account_id(&self) -> &str {
        &self.id
    }
    fn account_label(&self) -> &str {
        &self.label
    }
    async fn fetch_recent_emails(
        &self,
        _since_utc: DateTime<Utc>,
        max_count: usize,
    ) -> Result<Vec<EmailMessage>, BriefingError> {
        match &self.result {
            Ok(list) => Ok(list.iter().take(max_count).cloned().collect()),
            Err(e) => Err(e.clone()),
        }
    }
}

pub struct MockCalendarProvider {
    pub id: String,
    pub label: String,
    pub result: Result<Vec<CalendarEvent>, BriefingError>,
}

#[async_trait]
impl CalendarProvider for MockCalendarProvider {
    fn account_id(&self) -> &str {
        &self.id
    }
    fn account_label(&self) -> &str {
        &self.label
    }
    async fn fetch_events(
        &self,
        _start_utc: DateTime<Utc>,
        _end_utc: DateTime<Utc>,
    ) -> Result<Vec<CalendarEvent>, BriefingError> {
        self.result.clone()
    }
}

pub struct MockTaskProvider {
    pub label: String,
    pub result: Result<Vec<TaskItem>, BriefingError>,
}

#[async_trait]
impl TaskProvider for MockTaskProvider {
    fn source_label(&self) -> &str {
        &self.label
    }
    async fn fetch_tasks(&self) -> Result<Vec<TaskItem>, BriefingError> {
        self.result.clone()
    }
}
