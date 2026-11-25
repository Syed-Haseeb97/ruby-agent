//! Google OAuth 2.0 (Loopback + PKCE, readonly scopes ONLY) and Gmail/Calendar/Tasks REST clients.
//! Tokens are stored in Windows Credential Manager (`ruby-memory::set_secret`), never in config files or logs.

use async_trait::async_trait;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::providers::{
    sanitize_email_body, BriefingError, CalendarEvent, CalendarProvider, EmailMessage,
    MailProvider, TaskItem, TaskProvider, MAX_BODY_CHARS, MAX_EMAILS_PER_ACCOUNT,
};

pub const GOOGLE_READONLY_SCOPES: &str =
    "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/tasks.readonly";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleOAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at_utc: Option<DateTime<Utc>>,
}

/// Generates a `(code_verifier, code_challenge)` pair for OAuth 2.0 PKCE (`S256`).
pub fn generate_pkce_pair() -> (String, String) {
    let mut bytes = [0u8; 32];
    let _ = getrandom::getrandom(&mut bytes);
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());
    (verifier, challenge)
}

/// Builds the Google OAuth 2.0 authorization URL with strictly readonly scopes and PKCE S256.
pub fn build_google_auth_url(
    client_id: &str,
    redirect_uri: &str,
    code_challenge: &str,
    state: &str,
) -> String {
    let scope_enc = url_encode(GOOGLE_READONLY_SCOPES);
    let redir_enc = url_encode(redirect_uri);
    let cid_enc = url_encode(client_id);
    let state_enc = url_encode(state);
    format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={cid_enc}&redirect_uri={redir_enc}&response_type=code&scope={scope_enc}&code_challenge={code_challenge}&code_challenge_method=S256&access_type=offline&prompt=consent&state={state_enc}"
    )
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

/// Detects `invalid_grant` (e.g. Google OAuth app left in "Testing" status expiring after ~7 days)
/// so the UI shows a clear "Re-connect Gmail" notice instead of failing silently.
pub fn parse_oauth_token_error(status: u16, body: &str) -> BriefingError {
    let lower = body.to_ascii_lowercase();
    if lower.contains("invalid_grant") {
        BriefingError::InvalidGrant(
            "Google OAuth token expired or revoked (invalid_grant). Please Re-connect Gmail."
                .to_string(),
        )
    } else if status == 401 || status == 403 {
        BriefingError::Auth(format!("Google API authorization error ({status})"))
    } else {
        BriefingError::Network(format!("Google OAuth/API error ({status})"))
    }
}

/// Stores Google OAuth tokens in Windows Credential Manager under `gmail_oauth_<account_id>`.
pub fn save_google_tokens_to_keyring(
    account_id: &str,
    tokens: &GoogleOAuthTokens,
) -> Result<(), String> {
    let json = serde_json::to_string(tokens).map_err(|e| e.to_string())?;
    ruby_memory::set_secret(&format!("gmail_oauth_{account_id}"), &json)
}

/// Loads Google OAuth tokens from Windows Credential Manager.
pub fn load_google_tokens_from_keyring(account_id: &str) -> Option<GoogleOAuthTokens> {
    let raw = ruby_memory::get_secret(&format!("gmail_oauth_{account_id}"))?;
    serde_json::from_str(&raw).ok()
}

/// Deletes Google OAuth tokens from Windows Credential Manager on disconnect.
pub fn delete_google_tokens_from_keyring(account_id: &str) -> Result<(), String> {
    ruby_memory::delete_secret(&format!("gmail_oauth_{account_id}"))
}

/// Refreshes an expired Google access token using the stored refresh token.
pub async fn refresh_google_access_token(
    client: &Client,
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
) -> Result<GoogleOAuthTokens, BriefingError> {
    let mut params = vec![
        ("client_id", client_id.to_string()),
        ("refresh_token", refresh_token.to_string()),
        ("grant_type", "refresh_token".to_string()),
    ];
    if let Some(secret) = client_secret {
        if !secret.trim().is_empty() {
            params.push(("client_secret", secret.to_string()));
        }
    }
    let resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&params)
        .send()
        .await
        .map_err(|e| BriefingError::Network(e.to_string()))?;

    let status = resp.status().as_u16();
    let body = resp.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_oauth_token_error(status, &body));
    }

    let val: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| BriefingError::Other(e.to_string()))?;
    let access_token = val["access_token"]
        .as_str()
        .ok_or_else(|| BriefingError::Auth("Missing access_token in refresh response".into()))?
        .to_string();
    let expires_in = val["expires_in"].as_i64().unwrap_or(3600);
    Ok(GoogleOAuthTokens {
        access_token,
        refresh_token: Some(refresh_token.to_string()),
        expires_at_utc: Some(Utc::now() + chrono::Duration::seconds(expires_in - 60)),
    })
}

/// Runs a loopback PKCE OAuth flow on `127.0.0.1` and exchanges the code for tokens.
/// UNVERIFIED-ON-DEVICE: requires user's browser consent against live Google OAuth.
pub async fn run_google_loopback_oauth(
    client_id: &str,
    client_secret: Option<&str>,
    open_browser: impl FnOnce(&str) -> Result<(), String>,
) -> Result<GoogleOAuthTokens, BriefingError> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| BriefingError::Network(format!("Loopback bind failed: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| BriefingError::Network(e.to_string()))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let (verifier, challenge) = generate_pkce_pair();
    let mut state_bytes = [0u8; 16];
    let _ = getrandom::getrandom(&mut state_bytes);
    let state = URL_SAFE_NO_PAD.encode(state_bytes);

    let auth_url = build_google_auth_url(client_id, &redirect_uri, &challenge, &state);
    open_browser(&auth_url).map_err(BriefingError::Other)?;

    let accept_res = tokio::time::timeout(std::time::Duration::from_secs(180), listener.accept())
        .await
        .map_err(|_| BriefingError::Auth("OAuth login timed out after 180s".to_string()))?
        .map_err(|e| BriefingError::Network(e.to_string()))?;

    let (mut socket, _) = accept_res;
    let mut buf = vec![0u8; 4096];
    let n = socket
        .read(&mut buf)
        .await
        .map_err(|e| BriefingError::Network(e.to_string()))?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");
    let path_query = first_line.split_whitespace().nth(1).unwrap_or("");
    let query = path_query.split_once('?').map(|(_, q)| q).unwrap_or("");

    let mut code: Option<String> = None;
    let mut returned_state: Option<String> = None;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "code" {
                code = Some(url_decode(v));
            } else if k == "state" {
                returned_state = Some(url_decode(v));
            }
        }
    }

    let html = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n\r\n<html><body style='font-family:sans-serif;background:#F5F3EE;color:#16181D;padding:2rem'><h2>Ruby Connected</h2><p>You may close this tab and return to Ruby.</p></body></html>";
    let _ = socket.write_all(html.as_bytes()).await;

    if returned_state.as_deref() != Some(state.as_str()) {
        return Err(BriefingError::Auth("OAuth state mismatch".to_string()));
    }
    let code = code.ok_or_else(|| BriefingError::Auth("No authorization code received".into()))?;

    let client = Client::new();
    let mut params = vec![
        ("code", code),
        ("client_id", client_id.to_string()),
        ("redirect_uri", redirect_uri),
        ("code_verifier", verifier),
        ("grant_type", "authorization_code".to_string()),
    ];
    if let Some(secret) = client_secret {
        if !secret.trim().is_empty() {
            params.push(("client_secret", secret.to_string()));
        }
    }
    let resp = client
        .post("https://oauth2.googleapis.com/token")
        .form(&params)
        .send()
        .await
        .map_err(|e| BriefingError::Network(e.to_string()))?;

    let status = resp.status().as_u16();
    let body = resp.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(parse_oauth_token_error(status, &body));
    }

    let val: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| BriefingError::Other(e.to_string()))?;
    let access_token = val["access_token"]
        .as_str()
        .ok_or_else(|| BriefingError::Auth("Missing access_token".into()))?
        .to_string();
    let refresh_token = val["refresh_token"].as_str().map(|s| s.to_string());
    let expires_in = val["expires_in"].as_i64().unwrap_or(3600);

    Ok(GoogleOAuthTokens {
        access_token,
        refresh_token,
        expires_at_utc: Some(Utc::now() + chrono::Duration::seconds(expires_in - 60)),
    })
}

fn url_decode(s: &str) -> String {
    let mut bytes = Vec::with_capacity(s.len());
    let raw = s.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            if let Ok(hex) = std::str::from_utf8(&raw[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    bytes.push(b);
                    i += 3;
                    continue;
                }
            }
        } else if raw[i] == b'+' {
            bytes.push(b' ');
            i += 1;
            continue;
        }
        bytes.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Read-only Gmail REST provider (`gmail.readonly` scope).
pub struct GmailRestProvider {
    pub id: String,
    pub label: String,
    pub access_token: String,
    pub base_url: String,
    client: Client,
}

impl GmailRestProvider {
    pub fn new(id: String, label: String, access_token: String) -> Self {
        Self {
            id,
            label,
            access_token,
            base_url: "https://gmail.googleapis.com/gmail/v1/users/me".to_string(),
            client: Client::new(),
        }
    }
}

#[async_trait]
impl MailProvider for GmailRestProvider {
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
        let cap = max_count.min(MAX_EMAILS_PER_ACCOUNT);
        let list_url = format!(
            "{}/messages?q=is%3Aunread%20OR%20newer_than%3A1d&maxResults={cap}",
            self.base_url
        );
        let resp = self
            .client
            .get(&list_url)
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| BriefingError::Network(e.to_string()))?;

        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(parse_oauth_token_error(status, &body));
        }
        let val: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| BriefingError::Other(e.to_string()))?;
        let ids: Vec<String> = val["messages"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m["id"].as_str().map(|s| s.to_string()))
                    .take(cap)
                    .collect()
            })
            .unwrap_or_default();

        let mut emails = Vec::new();
        for msg_id in ids {
            let msg_url = format!("{}/messages/{msg_id}?format=full", self.base_url);
            let r = self
                .client
                .get(&msg_url)
                .bearer_auth(&self.access_token)
                .send()
                .await
                .map_err(|e| BriefingError::Network(e.to_string()))?;
            if !r.status().is_success() {
                continue;
            }
            let mv: serde_json::Value = match r.json().await {
                Ok(v) => v,
                Err(_) => continue,
            };
            let headers = mv["payload"]["headers"].as_array();
            let get_header = |name: &str| -> String {
                headers
                    .and_then(|hs| {
                        hs.iter().find_map(|h| {
                            if h["name"].as_str()?.eq_ignore_ascii_case(name) {
                                h["value"].as_str().map(|s| s.to_string())
                            } else {
                                None
                            }
                        })
                    })
                    .unwrap_or_default()
            };
            let from = get_header("From");
            let subject = get_header("Subject");
            let is_unread = mv["labelIds"]
                .as_array()
                .map(|ls| ls.iter().any(|l| l.as_str() == Some("UNREAD")))
                .unwrap_or(false);
            let internal_ms = mv["internalDate"]
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or_else(|| Utc::now().timestamp_millis());
            let received_at_utc =
                DateTime::from_timestamp_millis(internal_ms).unwrap_or_else(Utc::now);

            let raw_body = extract_gmail_body(&mv["payload"])
                .unwrap_or_else(|| mv["snippet"].as_str().unwrap_or("").to_string());
            let clean_body = sanitize_email_body(&raw_body, MAX_BODY_CHARS);

            emails.push(EmailMessage {
                id: msg_id,
                account_id: self.id.clone(),
                account_label: self.label.clone(),
                from,
                subject,
                snippet_or_body: clean_body,
                received_at_utc,
                is_unread,
            });
        }
        Ok(emails)
    }
}

fn extract_gmail_body(payload: &serde_json::Value) -> Option<String> {
    if let Some(data) = payload["body"]["data"].as_str() {
        if let Ok(decoded) = URL_SAFE.decode(data) {
            return Some(String::from_utf8_lossy(&decoded).into_owned());
        }
    }
    if let Some(parts) = payload["parts"].as_array() {
        // Prefer text/plain first
        for p in parts {
            if p["mimeType"].as_str() == Some("text/plain") {
                if let Some(s) = extract_gmail_body(p) {
                    return Some(s);
                }
            }
        }
        for p in parts {
            if let Some(s) = extract_gmail_body(p) {
                return Some(s);
            }
        }
    }
    None
}

/// Read-only Google Calendar REST provider (`calendar.readonly`).
pub struct GoogleCalendarProvider {
    pub id: String,
    pub label: String,
    pub access_token: String,
    client: Client,
}

impl GoogleCalendarProvider {
    pub fn new(id: String, label: String, access_token: String) -> Self {
        Self {
            id,
            label,
            access_token,
            client: Client::new(),
        }
    }
}

#[async_trait]
impl CalendarProvider for GoogleCalendarProvider {
    fn account_id(&self) -> &str {
        &self.id
    }
    fn account_label(&self) -> &str {
        &self.label
    }

    async fn fetch_events(
        &self,
        start_utc: DateTime<Utc>,
        end_utc: DateTime<Utc>,
    ) -> Result<Vec<CalendarEvent>, BriefingError> {
        let tmin = url_encode(&start_utc.to_rfc3339());
        let tmax = url_encode(&end_utc.to_rfc3339());
        let url = format!(
            "https://www.googleapis.com/calendar/v3/calendars/primary/events?singleEvents=true&orderBy=startTime&timeMin={tmin}&timeMax={tmax}"
        );
        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| BriefingError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(parse_oauth_token_error(status, &body));
        }
        let val: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| BriefingError::Other(e.to_string()))?;
        let mut events = Vec::new();
        if let Some(items) = val["items"].as_array() {
            for item in items {
                let title = item["summary"].as_str().unwrap_or("(No title)").to_string();
                let id = item["id"].as_str().unwrap_or("").to_string();
                let location = item["location"].as_str().map(|s| s.to_string());

                let (start_dt, end_dt, all_day) =
                    if let Some(s) = item["start"]["dateTime"].as_str() {
                        let sd = DateTime::parse_from_rfc3339(s)
                            .map(|d| d.with_timezone(&Utc))
                            .unwrap_or(start_utc);
                        let ed = item["end"]["dateTime"]
                            .as_str()
                            .and_then(|e| DateTime::parse_from_rfc3339(e).ok())
                            .map(|d| d.with_timezone(&Utc))
                            .unwrap_or(sd + chrono::Duration::hours(1));
                        (sd, ed, false)
                    } else {
                        (start_utc, start_utc + chrono::Duration::hours(24), true)
                    };

                events.push(CalendarEvent {
                    id,
                    account_id: self.id.clone(),
                    account_label: self.label.clone(),
                    title,
                    start_utc: start_dt,
                    end_utc: end_dt,
                    all_day,
                    location,
                });
            }
        }
        Ok(events)
    }
}

/// Read-only Google Tasks REST provider (`tasks.readonly`).
pub struct GoogleTasksProvider {
    pub label: String,
    pub access_token: String,
    client: Client,
}

impl GoogleTasksProvider {
    pub fn new(label: String, access_token: String) -> Self {
        Self {
            label,
            access_token,
            client: Client::new(),
        }
    }
}

#[async_trait]
impl TaskProvider for GoogleTasksProvider {
    fn source_label(&self) -> &str {
        &self.label
    }

    async fn fetch_tasks(&self) -> Result<Vec<TaskItem>, BriefingError> {
        let url = "https://tasks.googleapis.com/tasks/v1/lists/@default/tasks?showCompleted=false";
        let resp = self
            .client
            .get(url)
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| BriefingError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let body = resp.text().await.unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(parse_oauth_token_error(status, &body));
        }
        let val: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| BriefingError::Other(e.to_string()))?;
        let mut tasks = Vec::new();
        if let Some(items) = val["items"].as_array() {
            for item in items {
                let title = item["title"].as_str().unwrap_or("").trim().to_string();
                if title.is_empty() {
                    continue;
                }
                let due_utc = item["due"]
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.with_timezone(&Utc));
                tasks.push(TaskItem {
                    id: item["id"].as_str().unwrap_or("").to_string(),
                    source_label: self.label.clone(),
                    title,
                    due_utc,
                    completed: item["status"].as_str() == Some("completed"),
                });
            }
        }
        Ok(tasks)
    }
}
