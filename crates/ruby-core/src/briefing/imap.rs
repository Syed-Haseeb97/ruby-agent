//! Generic Read-Only IMAP over TLS client (`native-tls`) for non-OAuth inboxes
//! or Gmail with an app password (Part 2.1).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use native_tls::TlsConnector;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

use super::providers::{
    sanitize_email_body, BriefingError, EmailMessage, MailProvider, MAX_BODY_CHARS,
    MAX_EMAILS_PER_ACCOUNT,
};

pub struct ImapMailProvider {
    pub id: String,
    pub label: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

impl ImapMailProvider {
    pub fn new(
        id: String,
        label: String,
        host: String,
        port: u16,
        username: String,
        password: String,
    ) -> Self {
        Self {
            id,
            label,
            host,
            port,
            username,
            password,
        }
    }
}

#[async_trait]
impl MailProvider for ImapMailProvider {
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
        let id = self.id.clone();
        let label = self.label.clone();
        let host = self.host.clone();
        let port = self.port;
        let user = self.username.clone();
        let pass = self.password.clone();
        let cap = max_count.min(MAX_EMAILS_PER_ACCOUNT);

        tokio::task::spawn_blocking(move || {
            fetch_imap_blocking(&id, &label, &host, port, &user, &pass, cap)
        })
        .await
        .map_err(|e| BriefingError::Other(format!("IMAP task panicked: {e}")))?
    }
}

fn fetch_imap_blocking(
    account_id: &str,
    account_label: &str,
    host: &str,
    port: u16,
    username: &str,
    password: &str,
    max_count: usize,
) -> Result<Vec<EmailMessage>, BriefingError> {
    let addr = format!("{host}:{port}");
    let tcp = TcpStream::connect(&addr)
        .map_err(|e| BriefingError::Network(format!("IMAP connect {addr} failed: {e}")))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(15)));

    let connector =
        TlsConnector::new().map_err(|e| BriefingError::Network(format!("TLS init failed: {e}")))?;
    let stream = connector
        .connect(host, tcp)
        .map_err(|e| BriefingError::Network(format!("TLS handshake failed: {e}")))?;

    let mut reader = BufReader::new(stream);
    let mut greeting = String::new();
    let _ = reader.read_line(&mut greeting);

    let send_cmd = |r: &mut BufReader<native_tls::TlsStream<TcpStream>>,
                    tag: &str,
                    cmd: &str|
     -> Result<Vec<String>, BriefingError> {
        let line = format!("{tag} {cmd}\r\n");
        r.get_mut()
            .write_all(line.as_bytes())
            .map_err(|e| BriefingError::Network(e.to_string()))?;
        r.get_mut()
            .flush()
            .map_err(|e| BriefingError::Network(e.to_string()))?;
        let mut lines = Vec::new();
        loop {
            let mut buf = String::new();
            let n = r
                .read_line(&mut buf)
                .map_err(|e| BriefingError::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            let trimmed = buf.trim_end_matches(&['\r', '\n'][..]).to_string();
            let done = trimmed.starts_with(&format!("{tag} "));
            lines.push(trimmed);
            if done {
                break;
            }
        }
        Ok(lines)
    };

    let escaped_user = username.replace('"', "\\\"");
    let escaped_pass = password.replace('"', "\\\"");
    let login_res = send_cmd(
        &mut reader,
        "A1",
        &format!("LOGIN \"{escaped_user}\" \"{escaped_pass}\""),
    )?;
    if !login_res.last().map(|l| l.contains("OK")).unwrap_or(false) {
        return Err(BriefingError::Auth(
            "IMAP LOGIN failed. Check username or app password.".to_string(),
        ));
    }

    let _ = send_cmd(&mut reader, "A2", "SELECT INBOX")?;
    let search_lines = send_cmd(&mut reader, "A3", "SEARCH UNSEEN")?;
    let mut seq_ids: Vec<String> = Vec::new();
    for l in &search_lines {
        if let Some(rest) = l.strip_prefix("* SEARCH") {
            for tok in rest.split_whitespace() {
                if tok.chars().all(|c| c.is_ascii_digit()) {
                    seq_ids.push(tok.to_string());
                }
            }
        }
    }
    seq_ids.reverse();
    seq_ids.truncate(max_count);

    let mut emails = Vec::new();
    for (idx, seq) in seq_ids.iter().enumerate() {
        let tag = format!("F{}", idx + 1);
        let fetch_lines = send_cmd(
            &mut reader,
            &tag,
            &format!("FETCH {seq} (BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)] BODY.PEEK[TEXT]<0.2048>)"),
        )?;
        let joined = fetch_lines.join("\n");
        let mut from = String::new();
        let mut subject = String::new();
        for line in joined.lines() {
            if let Some(v) = line
                .strip_prefix("From:")
                .or_else(|| line.strip_prefix("from:"))
            {
                from = v.trim().to_string();
            } else if let Some(v) = line
                .strip_prefix("Subject:")
                .or_else(|| line.strip_prefix("subject:"))
            {
                subject = v.trim().to_string();
            }
        }
        let body_clean = sanitize_email_body(&joined, MAX_BODY_CHARS);
        emails.push(EmailMessage {
            id: format!("imap-{account_id}-{seq}"),
            account_id: account_id.to_string(),
            account_label: account_label.to_string(),
            from,
            subject,
            snippet_or_body: body_clean,
            received_at_utc: Utc::now(),
            is_unread: true,
        });
    }

    let _ = send_cmd(&mut reader, "A9", "LOGOUT");
    Ok(emails)
}
