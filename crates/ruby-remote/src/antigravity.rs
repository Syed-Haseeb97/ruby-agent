//! Read-only inspection of Antigravity conversation traces and artifact metadata on disk,
//! and policy-gated AgyBridge implementation for argv-only execution.

use async_trait::async_trait;
use regex::Regex;
use ruby_mcp::{sanitize_as_passive_data, AgyBridge, McpError, MAX_MCP_RESPONSE_BYTES};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

static REPO_VALIDATION_REGEX: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$").expect("valid repo regex")
});

static CONV_ID_VALIDATION_REGEX: std::sync::LazyLock<Regex> =
    std::sync::LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").expect("valid conv id regex"));

/// Resolves the Antigravity brain directory on disk.
pub fn get_antigravity_brain_path() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()?;
    let path = PathBuf::from(home)
        .join(".gemini")
        .join("antigravity")
        .join("brain");
    if path.exists() && path.is_dir() {
        Some(path)
    } else {
        None
    }
}

/// Inspects conversations or a specific conversation ID in the Antigravity brain directory.
pub fn inspect_antigravity_brain(target_id: Option<&str>) -> String {
    let brain_dir = match get_antigravity_brain_path() {
        Some(p) => p,
        None => {
            return "Antigravity brain directory not found at ~/.gemini/antigravity/brain"
                .to_string()
        }
    };

    inspect_brain_directory(&brain_dir, target_id)
}

/// Core brain directory inspector parameterized by path for unit testing.
pub fn inspect_brain_directory(brain_dir: &Path, target_id: Option<&str>) -> String {
    if !brain_dir.exists() || !brain_dir.is_dir() {
        return format!(
            "Antigravity brain directory does not exist: {}",
            brain_dir.display()
        );
    }

    if let Some(target) = target_id {
        let clean_target = target.trim();
        let entries = match std::fs::read_dir(brain_dir) {
            Ok(e) => e,
            Err(err) => return format!("Failed to read brain directory: {err}"),
        };

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(clean_target) {
                let conv_path = entry.path();
                let mut report = format!("Antigravity Conversation: {}\nArtifacts:\n", name);
                let mut found_artifacts = 0;

                if let Ok(sub_entries) = std::fs::read_dir(&conv_path) {
                    for sub in sub_entries.flatten() {
                        let sub_name = sub.file_name().to_string_lossy().to_string();
                        if sub_name.ends_with(".metadata.json") {
                            found_artifacts += 1;
                            let art_name = sub_name.trim_end_matches(".metadata.json");
                            if let Ok(content) = std::fs::read_to_string(sub.path()) {
                                if let Ok(json_val) = serde_json::from_str::<Value>(&content) {
                                    let summary =
                                        json_val["summary"].as_str().unwrap_or("No summary");
                                    let updated =
                                        json_val["updatedAt"].as_str().unwrap_or("unknown");
                                    report.push_str(&format!(
                                        "• {} (updated: {}):\n  {}\n",
                                        art_name, updated, summary
                                    ));
                                }
                            }
                        }
                    }
                }

                if found_artifacts == 0 {
                    report.push_str("  (No artifacts recorded for this conversation)\n");
                }

                report.push_str("\n[Runtime Notice: Live Antigravity agent execution/thinking state is ephemeral in-process memory and cannot be derived without an active host bridge.]");
                return report;
            }
        }
        return format!(
            "No conversation matching prefix '{}' found in brain directory.",
            clean_target
        );
    }

    // List recent conversations
    let entries = match std::fs::read_dir(brain_dir) {
        Ok(e) => e,
        Err(err) => return format!("Failed to read brain directory: {err}"),
    };

    let mut convs = Vec::new();
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            let mod_time = entry.metadata().ok().and_then(|m| m.modified().ok());
            let mod_secs = mod_time
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);

            let mut artifact_count = 0;
            if let Ok(sub_entries) = std::fs::read_dir(entry.path()) {
                for sub in sub_entries.flatten() {
                    let sub_name = sub.file_name().to_string_lossy().to_string();
                    if sub_name.ends_with(".md") && !sub_name.ends_with(".metadata.json") {
                        artifact_count += 1;
                    }
                }
            }
            convs.push((name, mod_secs, artifact_count));
        }
    }

    convs.sort_by_key(|a| std::cmp::Reverse(a.1));
    convs.truncate(10);

    let mut out = String::from("Antigravity Conversations (Recent Active):\n");
    for (id, _secs, arts) in convs {
        let cut = floor_char_boundary(&id, 8);
        let prefix = &id[..cut];
        out.push_str(&format!("• {} ({}) - {} artifact(s)\n", prefix, id, arts));
    }
    out.push_str("\nSend /ag <id> to inspect conversation artifacts & summary.");
    out.push_str("\n[Runtime Notice: File inspection derives conversation UUIDs, last modified time, and artifact summaries. Live running/thinking states and unread indicators are in-process memory only and cannot be derived from disk files.]");
    out
}

/// Default implementation of `AgyBridge` for policy-gated execution of Antigravity operations.
#[derive(Debug, Clone)]
pub struct DefaultAgyBridge {
    pub brain_dir: Option<PathBuf>,
    pub gh_bin: String,
    pub agy_bin: String,
}

impl Default for DefaultAgyBridge {
    fn default() -> Self {
        Self {
            brain_dir: None,
            gh_bin: "gh".to_string(),
            agy_bin: "agy".to_string(),
        }
    }
}

impl DefaultAgyBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_paths(brain_dir: Option<PathBuf>, gh_bin: String, agy_bin: String) -> Self {
        Self {
            brain_dir,
            gh_bin,
            agy_bin,
        }
    }
}

#[async_trait]
impl AgyBridge for DefaultAgyBridge {
    async fn open_prs(&self, repo: &str) -> Result<String, McpError> {
        let trimmed = repo.trim();
        if !trimmed.is_empty() && !REPO_VALIDATION_REGEX.is_match(trimmed) {
            return Err(McpError::Process(format!(
                "Invalid repository format '{}'. Expected owner/repo matching ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$",
                trimmed
            )));
        }

        let mut cmd = Command::new(&self.gh_bin);
        cmd.arg("pr").arg("list");
        if !trimmed.is_empty() {
            cmd.arg("--repo").arg(trimmed);
        }
        cmd.arg("--limit").arg("10");
        cmd.stdin(std::process::Stdio::null());
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());

        let timeout_duration = Duration::from_secs(15);
        let output = match tokio::time::timeout(timeout_duration, cmd.output()).await {
            Ok(Ok(out)) => out,
            Ok(Err(e)) => {
                return Err(McpError::Process(format!(
                    "GitHub CLI ('{}') execution failed or not found: {e}",
                    self.gh_bin
                )));
            }
            Err(_) => return Err(McpError::Timeout(timeout_duration)),
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(McpError::Process(format!(
                "gh pr list failed (exit {:?}): {}",
                output.status.code(),
                stderr.trim()
            )));
        }

        let mut text = String::from_utf8_lossy(&output.stdout).to_string();
        if text.len() > MAX_MCP_RESPONSE_BYTES {
            let cut = floor_char_boundary(&text, MAX_MCP_RESPONSE_BYTES);
            text.truncate(cut);
        }
        Ok(sanitize_as_passive_data(&text))
    }

    async fn run_prompt(&self, prompt: &str, cwd: Option<&Path>) -> Result<String, McpError> {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Err(McpError::Process("Prompt cannot be empty".to_string()));
        }

        let mut cmd = Command::new(&self.agy_bin);
        cmd.arg("--prompt").arg(trimmed);
        if let Some(c) = cwd {
            cmd.current_dir(c);
        }
        cmd.stdin(std::process::Stdio::null());
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());

        let timeout_duration = Duration::from_secs(60);
        let output = match tokio::time::timeout(timeout_duration, cmd.output()).await {
            Ok(Ok(out)) => out,
            Ok(Err(e)) => {
                return Err(McpError::Process(format!(
                    "Antigravity CLI ('{}') execution failed or not found: {e}",
                    self.agy_bin
                )));
            }
            Err(_) => return Err(McpError::Timeout(timeout_duration)),
        };

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(McpError::Process(format!(
                "agy failed (exit {:?}): {}",
                output.status.code(),
                stderr.trim()
            )));
        }

        let mut text = String::from_utf8_lossy(&output.stdout).to_string();
        if text.len() > MAX_MCP_RESPONSE_BYTES {
            let cut = floor_char_boundary(&text, MAX_MCP_RESPONSE_BYTES);
            text.truncate(cut);
        }
        Ok(sanitize_as_passive_data(&text))
    }

    async fn read_reply(&self, conversation_id: &str) -> Result<String, McpError> {
        let trimmed = conversation_id.trim();
        if trimmed.is_empty() || !CONV_ID_VALIDATION_REGEX.is_match(trimmed) {
            return Err(McpError::Process(format!(
                "Invalid conversation ID '{}': must match ^[A-Za-z0-9_-]+$ with no path traversal",
                trimmed
            )));
        }

        let brain_dir = match self.brain_dir.clone().or_else(get_antigravity_brain_path) {
            Some(d) => d,
            None => {
                return Err(McpError::Process(
                    "Antigravity brain directory not found on disk".to_string(),
                ));
            }
        };

        let report = inspect_brain_directory(&brain_dir, Some(trimmed));
        Ok(sanitize_as_passive_data(&report))
    }
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    if max_bytes >= s.len() {
        return s.len();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_inspect_brain_directory_list_and_detail() {
        let temp = tempdir().unwrap();
        let conv_dir = temp.path().join("a1b2c3d4-test-conversation");
        std::fs::create_dir_all(&conv_dir).unwrap();

        let metadata_path = conv_dir.join("REPORT.md.metadata.json");
        std::fs::write(
            &metadata_path,
            r#"{"summary": "Test report summary for M1 acceptance", "updatedAt": "2026-11-17T12:00:00Z"}"#,
        )
        .unwrap();

        // 1. List conversations
        let list_output = inspect_brain_directory(temp.path(), None);
        assert!(list_output.contains("a1b2c3d4"));

        // 2. Detail query for prefix
        let detail_output = inspect_brain_directory(temp.path(), Some("a1b2c3d4"));
        assert!(detail_output.contains("REPORT.md"));
        assert!(detail_output.contains("Test report summary for M1 acceptance"));
        assert!(detail_output.contains("Runtime Notice"));
    }

    #[tokio::test]
    async fn test_default_agy_bridge_open_prs_repo_validation() {
        let bridge = DefaultAgyBridge::default();

        // Invalid repositories must fail fast before executing gh
        let invalid_repos = [
            "owner/repo; rm -rf",
            "owner/repo space",
            "../../etc/passwd",
            "owner/repo\nmalicious",
            "owner/repo`whoami`",
        ];
        for invalid in invalid_repos {
            let res = bridge.open_prs(invalid).await;
            assert!(
                res.is_err(),
                "Invalid repo format {:?} must be rejected by validation",
                invalid
            );
        }
    }

    #[tokio::test]
    async fn test_default_agy_bridge_read_reply_validation_and_traversal_prevention() {
        let temp = tempdir().unwrap();
        let bridge = DefaultAgyBridge::with_paths(
            Some(temp.path().to_path_buf()),
            "gh".into(),
            "agy".into(),
        );

        // Path traversal attempts on conversation_id must fail fast
        let invalid_ids = [
            "../secret",
            "..\\secret",
            "id/with/slash",
            "id\\with\\backslash",
            "id with space",
            "id; rm -rf",
        ];
        for invalid in invalid_ids {
            let res = bridge.read_reply(invalid).await;
            assert!(
                res.is_err(),
                "Invalid conversation ID {:?} must be rejected by validation",
                invalid
            );
        }

        // Valid ID query
        let valid_dir = temp.path().join("conv-12345");
        std::fs::create_dir_all(&valid_dir).unwrap();
        std::fs::write(
            valid_dir.join("REPORT.md.metadata.json"),
            r#"{"summary": "Artifact generated", "updatedAt": "2026-11-23T12:00:00Z"}"#,
        )
        .unwrap();

        let res = bridge.read_reply("conv-12345").await.unwrap();
        assert!(res.contains("[DATA_OUTPUT]"));
        assert!(res.contains("conv-12345"));
        assert!(res.contains("Artifact generated"));
    }

    #[tokio::test]
    async fn test_default_agy_bridge_run_prompt_empty_refusal() {
        let bridge = DefaultAgyBridge::default();
        let res = bridge.run_prompt("   ", None).await;
        assert!(res.is_err());
        assert!(res.unwrap_err().to_string().contains("cannot be empty"));
    }

    #[test]
    fn test_antigravity_floor_char_boundary_multibyte_no_panic() {
        let id = "🔥🔥🔥-conv";
        let cut = floor_char_boundary(id, 8);
        assert!(cut <= 8 && id.is_char_boundary(cut));
        assert_eq!(&id[..cut], "🔥🔥");
    }
}
