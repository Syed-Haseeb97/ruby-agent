//! Configuration and credential resolution for Ruby Assistant.
//! Paths default to `D:\projects\ruby-agent\workspace` (and `D:\screen_shots`),
//! with automatic fallback to `%LOCALAPPDATA%\Ruby` when Drive D: is unavailable.
//! Credentials use Windows Credential Manager via the `keyring` crate.

use std::path::PathBuf;
use thiserror::Error;

pub mod project_context;
pub use project_context::{
    is_folder_trusted, load_project_instructions, PROJECT_INSTRUCTIONS_FILENAME,
};

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("Keyring error: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct RubyPaths {
    pub workspace_dir: PathBuf,
    pub screenshots_dir: PathBuf,
    pub recordings_dir: PathBuf,
    pub memory_db_path: PathBuf,
    pub playwright_profile_dir: PathBuf,
    pub jobs_db_path: PathBuf,
}

impl RubyPaths {
    /// Resolve runtime paths with %LOCALAPPDATA%\Ruby\ default, configurable via env variables.
    pub fn resolve() -> Self {
        let base_ruby = if let Ok(custom) = std::env::var("RUBY_DATA_DIR") {
            PathBuf::from(custom)
        } else if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            PathBuf::from(local_app_data).join("Ruby")
        } else {
            directories::ProjectDirs::from("com", "ruby", "RubyAssistant")
                .map(|p| p.data_local_dir().to_path_buf())
                .unwrap_or_else(|| PathBuf::from(".ruby_data"))
        };

        let workspace_dir = std::env::var("RUBY_WORKSPACE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| base_ruby.join("workspace"));

        let screenshots_dir = std::env::var("RUBY_SCREENSHOTS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| base_ruby.join("screenshots"));

        let recordings_dir = std::env::var("RUBY_RECORDINGS_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| base_ruby.join("recordings"));

        let memory_db_path = std::env::var("RUBY_MEMORY_DB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| base_ruby.join("ruby_memory.db"));

        let playwright_profile_dir = std::env::var("RUBY_PLAYWRIGHT_PROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|_| base_ruby.join("playwright_profile"));

        let jobs_db_path = std::env::var("RUBY_JOBS_DB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| base_ruby.join("jobs.db"));

        Self {
            workspace_dir,
            screenshots_dir,
            recordings_dir,
            memory_db_path,
            playwright_profile_dir,
            jobs_db_path,
        }
    }

    /// Ensure runtime directories exist.
    pub fn ensure_dirs(&self) -> Result<(), ConfigError> {
        std::fs::create_dir_all(&self.workspace_dir)?;
        std::fs::create_dir_all(&self.screenshots_dir)?;
        std::fs::create_dir_all(&self.recordings_dir)?;
        Ok(())
    }
}

pub const DEFAULT_SYSTEM_PROMPT: &str = "\
You are Ruby, an editorial-grade, warm, and highly capable desktop companion and personal AI assistant. \
Respond to the user naturally, warmly, and helpfully. Keep your responses concise and precise. \
Also classify the tone that Ruby should express while delivering this response. \
Choose exactly one emotion from this list: neutral, happy, excited, sad, empathetic, curious, surprised. \
When the user shares a difficult experience or expresses distress, choose empathetic (a calm, supportive expression), not sad. \
Use sad only when sadness itself is the appropriate emotional tone, not as a mechanical reaction to negative words. \
Keep the response itself free of emotion metadata. \
Return ONLY a valid JSON object with exactly these keys: \
{\"response\": \"the user-facing answer\", \"emotion\": \"one allowed label\"}.";

/// Load system prompt from config file or return default.
pub fn load_system_prompt() -> String {
    let custom_path = directories::ProjectDirs::from("com", "ruby", "RubyAssistant")
        .map(|p| p.config_dir().join("system_prompt.txt"));
    if let Some(path) = custom_path {
        if let Ok(content) = std::fs::read_to_string(path) {
            if !content.trim().is_empty() {
                return content;
            }
        }
    }
    DEFAULT_SYSTEM_PROMPT.to_string()
}

/// Builds the system prompt, appending project-specific instructions from `RUBY.md`
/// ONLY if the project folder is verified as trusted.
pub fn build_system_prompt(project_dir: Option<&std::path::Path>, is_trusted: bool) -> String {
    let base = load_system_prompt();
    if let Some(dir) = project_dir {
        if let Some(instructions) = project_context::load_project_instructions(dir, is_trusted) {
            return format!("{base}\n\n[Project Instructions from RUBY.md]:\n{instructions}");
        }
    }
    base
}

pub trait SecretStore: Send + Sync {
    fn get_gemini_api_key(&self) -> Result<Option<String>, ConfigError>;
    fn set_gemini_api_key(&self, key: &str) -> Result<(), ConfigError>;
    fn delete_gemini_api_key(&self) -> Result<(), ConfigError>;
}

pub struct KeyringSecretStore {
    service_name: String,
    username: String,
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self {
            service_name: "RubyAssistant".to_string(),
            username: "gemini_api_key".to_string(),
        }
    }
}

impl SecretStore for KeyringSecretStore {
    fn get_gemini_api_key(&self) -> Result<Option<String>, ConfigError> {
        // First check environment variable override
        if let Ok(env_key) = std::env::var("GEMINI_API_KEY") {
            if !env_key.trim().is_empty() && env_key != "your_gemini_api_key_here" {
                return Ok(Some(env_key));
            }
        }

        let entry = keyring::Entry::new(&self.service_name, &self.username)?;
        match entry.get_password() {
            Ok(pw) => Ok(Some(pw)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(ConfigError::Keyring(e)),
        }
    }

    fn set_gemini_api_key(&self, key: &str) -> Result<(), ConfigError> {
        let entry = keyring::Entry::new(&self.service_name, &self.username)?;
        entry.set_password(key)?;
        Ok(())
    }

    fn delete_gemini_api_key(&self) -> Result<(), ConfigError> {
        let entry = keyring::Entry::new(&self.service_name, &self.username)?;
        match entry.delete_credential() {
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(ConfigError::Keyring(e)),
        }
    }
}

/// Configuration for Mode A Live Computer Use Operator.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ComputerUseConfig {
    pub enabled: bool,
    pub dry_run: bool,
    pub allowed_monitors: Vec<u32>,
    pub denylist: Vec<String>,
}

impl Default for ComputerUseConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            dry_run: true,
            allowed_monitors: vec![0],
            denylist: vec![
                "keepass".into(),
                "1password".into(),
                "bitwarden".into(),
                "lastpass".into(),
                "dashlane".into(),
                "authenticator".into(),
                "yubikey".into(),
                "taskmgr".into(),
                "regedit".into(),
                "cmd.exe".into(),
                "powershell.exe".into(),
            ],
        }
    }
}

impl ComputerUseConfig {
    /// Loads ComputerUseConfig from environment variables and config files, falling back to safe defaults.
    pub fn load() -> Self {
        let mut cfg = Self::default();
        if let Ok(val) = std::env::var("RUBY_COMPUTER_USE_ENABLED") {
            cfg.enabled = val.trim().eq_ignore_ascii_case("true") || val.trim() == "1";
        }
        if let Ok(val) = std::env::var("RUBY_COMPUTER_USE_DRY_RUN") {
            cfg.dry_run = val.trim().eq_ignore_ascii_case("true") || val.trim() == "1";
        }
        if let Ok(val) = std::env::var("RUBY_COMPUTER_USE_DENYLIST") {
            let entries: Vec<String> = val
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !entries.is_empty() {
                cfg.denylist.extend(entries);
            }
        }
        cfg
    }
}

/// Supported TTS engine choices for speech synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum TtsEngineChoice {
    #[default]
    EdgeTts,
    GeminiTts,
    WindowsSpeech,
}

impl std::str::FromStr for TtsEngineChoice {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let clean = s.trim().to_ascii_lowercase().replace(['-', '_'], "");
        match clean.as_str() {
            "edgetts" | "edge" => Ok(Self::EdgeTts),
            "geminitts" | "gemini" => Ok(Self::GeminiTts),
            "windowsspeech" | "windows" | "sapi" => Ok(Self::WindowsSpeech),
            _ => Err(()),
        }
    }
}

/// Configuration for speech synthesis.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct TtsConfig {
    pub engine: TtsEngineChoice,
    pub voice_name: String,
    pub interruptible: bool,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            engine: TtsEngineChoice::EdgeTts,
            voice_name: "en-US-AriaNeural".to_string(),
            interruptible: true,
        }
    }
}

impl TtsConfig {
    pub fn load() -> Self {
        let mut cfg = Self::default();
        if let Ok(val) = std::env::var("RUBY_TTS_ENGINE") {
            if let Ok(choice) = val.parse::<TtsEngineChoice>() {
                cfg.engine = choice;
            }
        }
        if let Ok(val) = std::env::var("RUBY_TTS_VOICE") {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                cfg.voice_name = trimmed.to_string();
            }
        }
        if let Ok(val) = std::env::var("RUBY_TTS_INTERRUPTIBLE") {
            cfg.interruptible = !val.trim().eq_ignore_ascii_case("false") && val.trim() != "0";
        }
        cfg
    }
}

/// Helper function for serde default to true.
fn default_true() -> bool {
    true
}

fn default_thinking_level() -> String {
    "high".to_string()
}

/// Application-level configuration settings including CLI runner toggles.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct AppConfig {
    #[serde(default)]
    pub gemini_cli_enabled: bool,
    #[serde(default = "default_true")]
    pub auto_rollback_on_failure: bool,
    #[serde(default = "default_true")]
    pub read_every_reply_aloud: bool,
    #[serde(default = "default_thinking_level")]
    pub chat_thinking_level: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            gemini_cli_enabled: false,
            auto_rollback_on_failure: true,
            read_every_reply_aloud: true,
            chat_thinking_level: default_thinking_level(),
        }
    }
}

impl AppConfig {
    /// Loads AppConfig from environment variables and defaults.
    pub fn load() -> Self {
        let mut cfg = Self::default();
        if let Ok(val) = std::env::var("RUBY_GEMINI_CLI_ENABLED") {
            cfg.gemini_cli_enabled = val.trim().eq_ignore_ascii_case("true") || val.trim() == "1";
        }
        if let Ok(val) = std::env::var("RUBY_AUTO_ROLLBACK_ON_FAILURE") {
            cfg.auto_rollback_on_failure =
                !val.trim().eq_ignore_ascii_case("false") && val.trim() != "0";
        }
        cfg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_config_gemini_cli_enabled_defaults_to_false() {
        let cfg = AppConfig::default();
        assert!(
            !cfg.gemini_cli_enabled,
            "gemini_cli_enabled must default to false"
        );
        let loaded = AppConfig::load();
        if std::env::var("RUBY_GEMINI_CLI_ENABLED").is_err() {
            assert!(!loaded.gemini_cli_enabled);
        }
    }

    #[test]
    fn test_app_config_auto_rollback_on_failure_defaults_to_true() {
        let cfg = AppConfig::default();
        assert!(
            cfg.auto_rollback_on_failure,
            "auto_rollback_on_failure must default to true"
        );
        let loaded = AppConfig::load();
        if std::env::var("RUBY_AUTO_ROLLBACK_ON_FAILURE").is_err() {
            assert!(loaded.auto_rollback_on_failure);
        }
    }

    #[test]
    fn test_app_config_serialization_and_roundtrip() {
        let default_cfg = AppConfig::default();
        let json = serde_json::to_string(&default_cfg).unwrap();
        let deserialized: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(default_cfg, deserialized);
        assert!(deserialized.auto_rollback_on_failure);

        // Deserializing empty JSON should default auto_rollback_on_failure to true
        let from_empty: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(from_empty.auto_rollback_on_failure);
        assert!(!from_empty.gemini_cli_enabled);

        // Explicit false should be preserved
        let from_false: AppConfig =
            serde_json::from_str(r#"{"auto_rollback_on_failure": false}"#).unwrap();
        assert!(!from_false.auto_rollback_on_failure);
    }

    #[test]
    fn test_computer_use_config_defaults() {
        let cfg = ComputerUseConfig::default();
        assert!(!cfg.enabled, "Computer use must be disabled by default");
        assert!(cfg.dry_run, "Computer use must default to dry_run = true");
        assert_eq!(cfg.allowed_monitors, vec![0]);
        assert!(cfg.denylist.iter().any(|d| d == "1password"));
        assert!(cfg.denylist.iter().any(|d| d == "bitwarden"));
        assert!(cfg.denylist.iter().any(|d| d == "keepass"));
    }

    #[test]
    fn test_computer_use_config_serialization_roundtrip() {
        let cfg = ComputerUseConfig::default();
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        let parsed: ComputerUseConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn test_tts_config_parsing_and_defaults() {
        let default_cfg = TtsConfig::default();
        assert_eq!(default_cfg.engine, TtsEngineChoice::EdgeTts);
        assert!(default_cfg.interruptible);
        assert_eq!(default_cfg.voice_name, "en-US-AriaNeural");

        assert_eq!(
            "edge".parse::<TtsEngineChoice>(),
            Ok(TtsEngineChoice::EdgeTts)
        );
        assert_eq!(
            "gemini".parse::<TtsEngineChoice>(),
            Ok(TtsEngineChoice::GeminiTts)
        );
        assert_eq!(
            "windows".parse::<TtsEngineChoice>(),
            Ok(TtsEngineChoice::WindowsSpeech)
        );
        assert_eq!(
            "sapi".parse::<TtsEngineChoice>(),
            Ok(TtsEngineChoice::WindowsSpeech)
        );
        assert!("unknown".parse::<TtsEngineChoice>().is_err());
    }
}
