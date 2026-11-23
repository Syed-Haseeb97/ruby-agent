//! Secure API Key retrieval using Windows Credential Manager (keyring) with .env fallback.
//! Never logs, leaks, or persists keys to version control.
//! Supports isolated named key slots (`dictation` and `general`).

use keyring::Entry;
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

const KEYRING_SERVICE: &str = "ruby-agent";
const KEYRING_USER: &str = "gemini-api-key";
const FREELLMAPI_KEYRING_USER: &str = "freellmapi-api-key";
pub const DEFAULT_FREELLMAPI_BASE_URL: &str = "http://localhost:3001/v1";

/// Named API Key slots separating sensitive dictation from general background work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeySlot {
    /// Paid-tier Google AI Studio key used exclusively for sensitive dictation audio.
    Dictation,
    /// Free-tier key used for non-sensitive work (Mission Mode planning, tasks, tests).
    General,
}

impl KeySlot {
    pub fn as_str(&self) -> &'static str {
        match self {
            KeySlot::Dictation => "dictation",
            KeySlot::General => "general",
        }
    }
}

/// Retrieves the API key for a designated slot from Windows Credential Manager or env.
/// Logs which slot is in use on startup, but NEVER logs the key value.
pub fn get_api_key_for_slot(slot: KeySlot) -> Option<String> {
    let slot_name = slot.as_str();
    let keyring_user = format!("gemini-api-key-{}", slot_name);
    let env_var = format!("GEMINI_API_KEY_{}", slot_name.to_ascii_uppercase());

    // 1. Try slot-specific Windows Credential Manager entry
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, &keyring_user) {
        if let Ok(password) = entry.get_password() {
            let trimmed = password.trim();
            if !trimmed.is_empty() {
                info!("Using API key slot: {}", slot_name);
                return Some(trimmed.to_string());
            }
        }
    }

    // 2. Try slot-specific environment variable
    if let Ok(env_key) = std::env::var(&env_var) {
        let trimmed = env_key.trim();
        if !trimmed.is_empty() {
            info!("Using API key slot: {}", slot_name);
            return Some(trimmed.to_string());
        }
    }

    // 3. Fallback to primary GEMINI_API_KEY keyring or env if specific slot not configured
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        if let Ok(password) = entry.get_password() {
            let trimmed = password.trim();
            if !trimmed.is_empty() {
                info!("Using API key slot: {} (via primary keyring)", slot_name);
                return Some(trimmed.to_string());
            }
        }
    }

    if let Ok(env_key) = std::env::var("GEMINI_API_KEY") {
        let trimmed = env_key.trim();
        if !trimmed.is_empty() {
            info!(
                "Using API key slot: {} (via primary GEMINI_API_KEY)",
                slot_name
            );
            return Some(trimmed.to_string());
        }
    }

    warn!(
        "API key for slot '{}' not found in Windows Credential Manager or environment",
        slot_name
    );
    None
}

/// Stores an API key for a specific slot into Windows Credential Manager.
pub fn set_api_key_for_slot(slot: KeySlot, api_key: &str) -> Result<(), String> {
    let keyring_user = format!("gemini-api-key-{}", slot.as_str());
    let entry = Entry::new(KEYRING_SERVICE, &keyring_user)
        .map_err(|e| format!("Failed to access keyring: {:?}", e))?;
    entry
        .set_password(api_key.trim())
        .map_err(|e| format!("Failed to store key in Windows Credential Manager: {:?}", e))?;
    info!("Successfully saved API key for slot: {}", slot.as_str());
    Ok(())
}

/// Retrieves the Gemini API key for general non-sensitive operations.
pub fn get_gemini_api_key() -> Option<String> {
    get_api_key_for_slot(KeySlot::General)
}

/// Retrieves the Gemini API key exclusively designated for dictation.
pub fn get_dictation_api_key() -> Option<String> {
    get_api_key_for_slot(KeySlot::Dictation)
}

/// Stores a general Gemini API key into Windows Credential Manager.
pub fn set_gemini_api_key(api_key: &str) -> Result<(), String> {
    set_api_key_for_slot(KeySlot::General, api_key)
}

/// Stores a dictation Gemini API key into Windows Credential Manager.
pub fn set_dictation_api_key(api_key: &str) -> Result<(), String> {
    set_api_key_for_slot(KeySlot::Dictation, api_key)
}

/// Retrieves the FreeLLMAPI API key from Windows Credential Manager, falling back to environment variable.
pub fn get_freellmapi_api_key() -> Option<String> {
    // 1. Try Windows Credential Manager via keyring
    if let Ok(entry) = Entry::new(KEYRING_SERVICE, FREELLMAPI_KEYRING_USER) {
        if let Ok(password) = entry.get_password() {
            let trimmed = password.trim();
            if !trimmed.is_empty() {
                debug!("Retrieved FreeLLMAPI API key from Windows Credential Manager");
                return Some(trimmed.to_string());
            }
        }
    }

    // 2. Fall back to FREELLMAPI_API_KEY environment variable
    if let Ok(env_key) = std::env::var("FREELLMAPI_API_KEY") {
        let trimmed = env_key.trim();
        if !trimmed.is_empty() {
            debug!("Retrieved FreeLLMAPI API key from environment variable FREELLMAPI_API_KEY");
            return Some(trimmed.to_string());
        }
    }

    None
}

/// Stores a FreeLLMAPI API key into Windows Credential Manager.
pub fn set_freellmapi_api_key(api_key: &str) -> Result<(), String> {
    let entry = Entry::new(KEYRING_SERVICE, FREELLMAPI_KEYRING_USER)
        .map_err(|e| format!("Failed to access keyring: {:?}", e))?;
    entry
        .set_password(api_key.trim())
        .map_err(|e| format!("Failed to store key in Windows Credential Manager: {:?}", e))?;
    debug!("Successfully saved FreeLLMAPI API key to Windows Credential Manager");
    Ok(())
}

/// Resolves the FreeLLMAPI base URL from FREELLMAPI_BASE_URL env var or default.
pub fn get_freellmapi_base_url() -> String {
    std::env::var("FREELLMAPI_BASE_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_FREELLMAPI_BASE_URL.to_string())
}

/// Checks whether third-party fallback (FreeLLMAPI) is explicitly allowed.
/// Default is false. Strictly text-only; never permitted for audio dictation.
pub fn get_allow_third_party_fallback() -> bool {
    std::env::var("ALLOW_THIRD_PARTY_FALLBACK")
        .ok()
        .map(|v| {
            let v = v.trim().to_ascii_lowercase();
            v == "1" || v == "true" || v == "yes" || v == "on"
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_slot_isolation_and_env_resolution() {
        std::env::set_var("GEMINI_API_KEY_DICTATION", "mock_paid_dictation_key");
        std::env::set_var("GEMINI_API_KEY_GENERAL", "mock_free_general_key");

        let dict_key = get_api_key_for_slot(KeySlot::Dictation);
        let gen_key = get_api_key_for_slot(KeySlot::General);

        assert_eq!(dict_key, Some("mock_paid_dictation_key".to_string()));
        assert_eq!(gen_key, Some("mock_free_general_key".to_string()));
        assert_ne!(
            dict_key, gen_key,
            "Dictation and general slots must remain strictly isolated"
        );

        std::env::remove_var("GEMINI_API_KEY_DICTATION");
        std::env::remove_var("GEMINI_API_KEY_GENERAL");
    }

    #[test]
    fn test_third_party_fallback_defaults_to_false() {
        std::env::remove_var("ALLOW_THIRD_PARTY_FALLBACK");
        assert!(
            !get_allow_third_party_fallback(),
            "Third party fallback must default to false"
        );
    }
}
