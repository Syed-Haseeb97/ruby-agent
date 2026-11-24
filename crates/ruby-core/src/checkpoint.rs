//! Milestone M8: Checkpointing & Rollback Engine (borrowed from Gemini CLI).
//!
//! Takes a Git snapshot (via stash create or lightweight checkpoint commits)
//! before each mutating Mission Mode step or Mode B background editing task,
//! and provides instant `rollback_last_step` recovery in the allowed root.

use std::path::Path;
use std::process::Command;
use tracing::{info, warn};

use crate::CoreError;

#[derive(Debug, Clone)]
pub struct CheckpointRecord {
    pub step_id: String,
    pub commit_or_stash_sha: String,
    pub timestamp: String,
}

pub struct CheckpointManager {
    history: std::sync::Mutex<Vec<CheckpointRecord>>,
}

impl Default for CheckpointManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CheckpointManager {
    pub fn new() -> Self {
        Self {
            history: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Takes a non-destructive snapshot of the current working copy and index using Git.
    pub fn take_snapshot(
        &self,
        repo_dir: &Path,
        step_id: impl Into<String>,
    ) -> Result<String, CoreError> {
        let step = step_id.into();

        // 1. Stage untracked files so stash includes them
        let _ = Command::new("git")
            .args(["add", "-A"])
            .current_dir(repo_dir)
            .output();

        // 2. Create git stash commit object without modifying HEAD or working tree
        let output = Command::new("git")
            .args(["stash", "create"])
            .current_dir(repo_dir)
            .output()
            .map_err(|e| {
                CoreError::Execution(format!("Failed to execute git stash create: {e}"))
            })?;

        let mut sha = String::from_utf8_lossy(&output.stdout).trim().to_string();

        // If working directory was clean, stash create returns empty string; fall back to current HEAD commit
        if sha.is_empty() {
            let head_output = Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(repo_dir)
                .output()
                .map_err(|e| {
                    CoreError::Execution(format!("Failed to execute git rev-parse HEAD: {e}"))
                })?;
            sha = String::from_utf8_lossy(&head_output.stdout)
                .trim()
                .to_string();
        }

        if sha.is_empty() {
            return Err(CoreError::Execution(
                "Unable to obtain git snapshot SHA from repository".into(),
            ));
        }

        info!("Created git checkpoint '{}' at SHA {}", step, sha);
        let record = CheckpointRecord {
            step_id: step,
            commit_or_stash_sha: sha.clone(),
            timestamp: chrono::Utc::now().to_rfc3339(),
        };

        self.history.lock().unwrap().push(record);
        Ok(sha)
    }

    /// Rolls back the working directory to the most recent checkpoint snapshot.
    pub fn rollback_last_step(&self, repo_dir: &Path) -> Result<String, CoreError> {
        let mut hist = self.history.lock().unwrap();
        let last = hist.pop().ok_or_else(|| {
            CoreError::Execution("No checkpoints available in history to rollback".into())
        })?;

        info!(
            "Rolling back step '{}' to snapshot {}",
            last.step_id, last.commit_or_stash_sha
        );

        // 1. Reset working directory and index to the snapshot
        let reset_res = Command::new("git")
            .args(["reset", "--hard", &last.commit_or_stash_sha])
            .current_dir(repo_dir)
            .output()
            .map_err(|e| {
                CoreError::Execution(format!("Failed to execute git reset --hard: {e}"))
            })?;

        if !reset_res.status.success() {
            let err = String::from_utf8_lossy(&reset_res.stderr);
            warn!("git reset --hard failed: {err}");
            return Err(CoreError::Execution(format!("Rollback failed: {err}")));
        }

        // 2. Clean untracked files created during the failed step
        let _ = Command::new("git")
            .args(["clean", "-fd"])
            .current_dir(repo_dir)
            .output();

        Ok(last.step_id)
    }

    pub fn checkpoint_count(&self) -> usize {
        self.history.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_checkpoint_and_rollback_on_temp_repo() {
        let tmp = tempdir().unwrap();
        let repo = tmp.path();

        // 1. Initialize git repo
        Command::new("git")
            .args(["init"])
            .current_dir(repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "Ruby Test"])
            .current_dir(repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.email", "ruby@test.local"])
            .current_dir(repo)
            .output()
            .unwrap();

        let file_path = repo.join("test.txt");
        std::fs::write(&file_path, "initial content\n").unwrap();
        Command::new("git")
            .args(["add", "test.txt"])
            .current_dir(repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "initial commit"])
            .current_dir(repo)
            .output()
            .unwrap();

        let mgr = CheckpointManager::new();

        // 2. Take checkpoint before step 1
        let sha = mgr.take_snapshot(repo, "step-1-before-edit").unwrap();
        assert!(!sha.is_empty());
        assert_eq!(mgr.checkpoint_count(), 1);

        // 3. Perform edits and create new files
        std::fs::write(&file_path, "corrupted/unwanted edit\n").unwrap();
        let bad_file = repo.join("unwanted.txt");
        std::fs::write(&bad_file, "bad file\n").unwrap();

        // 4. Rollback
        let rolled_back_step = mgr.rollback_last_step(repo).unwrap();
        assert_eq!(rolled_back_step, "step-1-before-edit");
        assert_eq!(mgr.checkpoint_count(), 0);

        // Verify content restored
        let restored_content = std::fs::read_to_string(&file_path).unwrap();
        assert_eq!(restored_content.trim(), "initial content");
        assert!(
            !bad_file.exists(),
            "Untracked file from failed step must be cleaned!"
        );
    }
}
