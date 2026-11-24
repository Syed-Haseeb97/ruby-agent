//! Milestone M8: Browser-Agent Safety Defaults (borrowed from Gemini CLI / Antigravity).
//!
//! Enforces:
//! - Allowed domains list
//! - Maximum actions per task cap (default: 100 actions)
//! - Blocked URL schemes (file:, javascript:, data:, chrome:// settings/password pages, edge://, about:)
//! - Always-confirm policy on sensitive form fills (logins, passwords, submission forms)

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use url::Url;

use crate::PolicyError;

pub const DEFAULT_MAX_BROWSER_ACTIONS: usize = 100;

#[derive(Debug, Clone)]
pub struct BrowserSafetyPolicy {
    pub allowed_domains: Vec<String>,
    pub max_actions_per_task: usize,
    pub blocked_schemes: Vec<String>,
    pub always_confirm_form_fills: bool,
    action_counter: Arc<AtomicUsize>,
}

impl Default for BrowserSafetyPolicy {
    fn default() -> Self {
        Self {
            allowed_domains: vec!["*".to_string()],
            max_actions_per_task: DEFAULT_MAX_BROWSER_ACTIONS,
            blocked_schemes: vec![
                "file:".to_string(),
                "javascript:".to_string(),
                "data:".to_string(),
                "chrome:".to_string(),
                "about:".to_string(),
                "edge:".to_string(),
                "brave:".to_string(),
                "opera:".to_string(),
                "vivaldi:".to_string(),
            ],
            always_confirm_form_fills: true,
            action_counter: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl BrowserSafetyPolicy {
    pub fn new(allowed_domains: Vec<String>, max_actions: usize) -> Self {
        Self {
            allowed_domains,
            max_actions_per_task: max_actions,
            ..Default::default()
        }
    }

    /// Validates navigation targets against blocked schemes, sensitive browser internal URLs, and domain allowlist.
    pub fn validate_url(&self, raw_url: &str) -> Result<(), PolicyError> {
        let trimmed = raw_url.trim().to_lowercase();

        // 1. Blocked scheme check
        for scheme in &self.blocked_schemes {
            if trimmed.starts_with(scheme) {
                return Err(PolicyError::PermissionDenied(format!(
                    "Blocked browser URL scheme: '{scheme}' in '{raw_url}'"
                )));
            }
        }

        // 2. Sensitive browser internal pages check
        if (trimmed.contains("password")
            || trimmed.contains("settings")
            || trimmed.contains("credentials")
            || trimmed.contains("autofill"))
            && (trimmed.starts_with("chrome://")
                || trimmed.starts_with("edge://")
                || trimmed.starts_with("about:")
                || trimmed.starts_with("brave://"))
        {
            return Err(PolicyError::PermissionDenied(format!(
                "Access to browser internal credential/settings page is blocked: '{raw_url}'"
            )));
        }

        // 3. Domain allowlist check
        if !self.allowed_domains.iter().any(|d| d == "*") {
            if let Ok(parsed) = Url::parse(raw_url) {
                if let Some(host) = parsed.host_str() {
                    let host_lower = host.to_lowercase();
                    let domain_match = self.allowed_domains.iter().any(|allowed| {
                        let allowed_lower = allowed.to_lowercase();
                        host_lower == allowed_lower
                            || host_lower.ends_with(&format!(".{allowed_lower}"))
                    });

                    if !domain_match {
                        return Err(PolicyError::DomainBlocked(format!(
                            "Host '{host}' is not in configured allowed domains: {:?}",
                            self.allowed_domains
                        )));
                    }
                } else {
                    return Err(PolicyError::DomainBlocked(format!(
                        "URL missing host: {raw_url}"
                    )));
                }
            } else {
                return Err(PolicyError::DomainBlocked(format!(
                    "Failed to parse URL: {raw_url}"
                )));
            }
        }

        Ok(())
    }

    /// Records an action step, enforcing the max actions cap per task.
    pub fn record_action_step(&self) -> Result<usize, PolicyError> {
        let count = self.action_counter.fetch_add(1, Ordering::SeqCst) + 1;
        if count > self.max_actions_per_task {
            return Err(PolicyError::PermissionDenied(format!(
                "Browser agent action limit reached: {count} exceeds maximum allowed actions ({})",
                self.max_actions_per_task
            )));
        }
        Ok(count)
    }

    /// Resets the per-task action counter.
    pub fn reset_action_counter(&self) {
        self.action_counter.store(0, Ordering::SeqCst);
    }

    /// Checks whether an action requires explicit user confirmation.
    pub fn requires_confirmation_for_action(
        &self,
        action_name: &str,
        is_form_or_input: bool,
    ) -> bool {
        if is_form_or_input && self.always_confirm_form_fills {
            return true;
        }

        let act = action_name.to_lowercase();
        act.contains("submit")
            || act.contains("fill")
            || act.contains("type")
            || act.contains("upload")
            || act.contains("download")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blocked_url_schemes() {
        let policy = BrowserSafetyPolicy::default();

        let blocked_urls = [
            "file:///C:/Windows/System32/calc.exe",
            "file:///D:/secret.txt",
            "javascript:alert(1)",
            "data:text/html,<script>evil()</script>",
            "chrome://settings",
            "chrome://password-manager",
            "edge://settings/passwords",
            "about:config",
            "about:passwords",
        ];

        for url in &blocked_urls {
            let res = policy.validate_url(url);
            assert!(
                res.is_err(),
                "URL '{url}' must be blocked by browser safety policy"
            );
        }

        // Allowed standard URLs
        assert!(policy
            .validate_url("https://github.com/google-gemini")
            .is_ok());
        assert!(policy.validate_url("https://news.ycombinator.com").is_ok());
    }

    #[test]
    fn test_allowed_domains_filtering() {
        let policy = BrowserSafetyPolicy::new(vec!["example.com".into(), "github.com".into()], 100);

        assert!(policy.validate_url("https://example.com/login").is_ok());
        assert!(policy.validate_url("https://api.github.com/repos").is_ok());

        let disallowed = policy.validate_url("https://evil-tracking.com/phishing");
        assert!(disallowed.is_err());
        assert!(matches!(
            disallowed.unwrap_err(),
            PolicyError::DomainBlocked(_)
        ));
    }

    #[test]
    fn test_max_actions_cap_enforced() {
        let policy = BrowserSafetyPolicy::new(vec!["*".into()], 3);

        assert_eq!(policy.record_action_step().unwrap(), 1);
        assert_eq!(policy.record_action_step().unwrap(), 2);
        assert_eq!(policy.record_action_step().unwrap(), 3);

        // 4th action exceeds cap
        let err = policy.record_action_step().unwrap_err();
        assert!(matches!(err, PolicyError::PermissionDenied(_)));
        assert!(err.to_string().contains("action limit reached"));
    }

    #[test]
    fn test_always_confirm_form_fills() {
        let policy = BrowserSafetyPolicy::default();

        assert!(policy.requires_confirmation_for_action("fill_input", true));
        assert!(policy.requires_confirmation_for_action("submit_form", false));
        assert!(policy.requires_confirmation_for_action("upload_file", false));

        // Read-only click or hover does not require confirmation if not input
        assert!(!policy.requires_confirmation_for_action("click_button", false));
        assert!(!policy.requires_confirmation_for_action("scroll", false));
    }
}
