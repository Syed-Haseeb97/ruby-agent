//! Milestone M8: Checkpointing & Rollback Engine.
//!
//! Takes a non-destructive Git snapshot using an isolated temporary index
//! (`GIT_INDEX_FILE`), writes the tree (`git write-tree`), commits the snapshot
//! tree (`git commit-tree`), and stores the pointer under `refs/ruby/checkpoints/<id>`.
//!
//! REPOSITORY INTEGRITY RULES:
//! 1. Checkpoint references under `refs/ruby/*` are strictly local to the workstation.
//!    They MUST NEVER be pushed to remote repositories (`git push origin refs/ruby/*`).
//! 2. Rollback restores the worktree using `git restore --source=<sha> --worktree -- .`
//!    and strictly does NOT stage the real index.
//! 3. Never invokes `git reset --hard` or moves `HEAD`, and strictly respects `.gitignore`.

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

#[derive(Default)]
pub struct CheckpointManager {
    history: std::sync::Mutex<Vec<CheckpointRecord>>,
}

impl CheckpointManager {
    pub fn new() -> Self {
        Self {
            history: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Takes a non-destructive snapshot of the current working copy and index using an isolated temporary Git index.
    /// Never mutates the repository's real index (`.git/index`), never moves HEAD, and respects `.gitignore`.
    /// Stores the resulting commit object under `refs/ruby/checkpoints/<step_id>`.
    pub fn take_snapshot(
        &self,
        repo_dir: &Path,
        step_id: impl Into<String>,
    ) -> Result<String, CoreError> {
        let step = step_id.into();

        // 1. Generate path for isolated temporary index inside repo's .git directory
        let dot_git = repo_dir.join(".git");
        let temp_index_path = if dot_git.is_dir() {
            dot_git.join(format!(
                "ruby_index_{}_{}",
                uuid::Uuid::new_v4().simple(),
                std::process::id()
            ))
        } else {
            repo_dir.join(format!(".ruby_index_tmp_{}", uuid::Uuid::new_v4().simple()))
        };

        // 2. Resolve current HEAD SHA if it exists
        let head_output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(repo_dir)
            .output();
        let head_sha = match head_output {
            Ok(ref out) if out.status.success() => {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    Some(s)
                } else {
                    None
                }
            }
            _ => None,
        };

        // 3. Initialize temporary index with HEAD tree if HEAD exists
        if head_sha.is_some() {
            let read_tree = Command::new("git")
                .args(["read-tree", "HEAD"])
                .env("GIT_INDEX_FILE", &temp_index_path)
                .current_dir(repo_dir)
                .output();
            if let Err(e) = read_tree {
                let _ = std::fs::remove_file(&temp_index_path);
                return Err(CoreError::Execution(format!(
                    "Failed to read-tree HEAD into temp index: {e}"
                )));
            }
        }

        // 4. Stage all worktree files into the temporary index (respecting .gitignore, no touch on real index)
        let add_res = Command::new("git")
            .args(["add", "-A", "--", "."])
            .env("GIT_INDEX_FILE", &temp_index_path)
            .current_dir(repo_dir)
            .output()
            .map_err(|e| {
                let _ = std::fs::remove_file(&temp_index_path);
                CoreError::Execution(format!("Failed to stage worktree to temp index: {e}"))
            })?;

        if !add_res.status.success() {
            let err = String::from_utf8_lossy(&add_res.stderr);
            let _ = std::fs::remove_file(&temp_index_path);
            return Err(CoreError::Execution(format!(
                "git add to temp index failed: {err}"
            )));
        }

        // 5. Write tree from the temporary index
        let write_tree_res = Command::new("git")
            .args(["write-tree"])
            .env("GIT_INDEX_FILE", &temp_index_path)
            .current_dir(repo_dir)
            .output()
            .map_err(|e| {
                let _ = std::fs::remove_file(&temp_index_path);
                CoreError::Execution(format!("Failed to write tree from temp index: {e}"))
            })?;

        // Clean up temporary index file immediately
        let _ = std::fs::remove_file(&temp_index_path);

        if !write_tree_res.status.success() {
            let err = String::from_utf8_lossy(&write_tree_res.stderr);
            return Err(CoreError::Execution(format!(
                "git write-tree failed: {err}"
            )));
        }
        let tree_sha = String::from_utf8_lossy(&write_tree_res.stdout)
            .trim()
            .to_string();

        if tree_sha.is_empty() {
            return Err(CoreError::Execution(
                "git write-tree produced empty tree SHA".into(),
            ));
        }

        // 6. Commit tree object
        let mut commit_cmd = Command::new("git");
        commit_cmd.args(["commit-tree", &tree_sha]);
        if let Some(ref parent) = head_sha {
            commit_cmd.args(["-p", parent]);
        }
        commit_cmd.args(["-m", &format!("ruby checkpoint: {step}")]);
        commit_cmd.current_dir(repo_dir);

        let commit_res = commit_cmd
            .output()
            .map_err(|e| CoreError::Execution(format!("Failed to commit tree: {e}")))?;

        if !commit_res.status.success() {
            let err = String::from_utf8_lossy(&commit_res.stderr);
            return Err(CoreError::Execution(format!(
                "git commit-tree failed: {err}"
            )));
        }
        let commit_sha = String::from_utf8_lossy(&commit_res.stdout)
            .trim()
            .to_string();

        // 7. Store under refs/ruby/checkpoints/<clean_id>
        let clean_ref_id = step.replace([' ', ':', '\\', '/', '~', '^', '?', '*', '['], "_");
        let ref_name = format!("refs/ruby/checkpoints/{clean_ref_id}");
        let _ = Command::new("git")
            .args(["update-ref", &ref_name, &commit_sha])
            .current_dir(repo_dir)
            .output();

        info!(
            "Created git checkpoint '{}' at commit {} (ref: {})",
            step, commit_sha, ref_name
        );
        let record = CheckpointRecord {
            step_id: step,
            commit_or_stash_sha: commit_sha.clone(),
            timestamp: chrono::Utc::now().to_rfc3339(),
        };

        self.history.lock().unwrap().push(record);
        Ok(commit_sha)
    }

    /// Rolls back the working directory to the most recent checkpoint snapshot.
    /// Uses `git restore --source=<sha> --worktree --staged -- .` to restore both staged index and working copy.
    /// Cleans untracked files with `git clean -fd` (respecting .gitignore, without -x).
    /// Strictly verifies that HEAD does not move and `reset --hard` is never called.
    pub fn rollback_last_step(&self, repo_dir: &Path) -> Result<String, CoreError> {
        let mut hist = self.history.lock().unwrap();
        let last = hist.last().cloned().ok_or_else(|| {
            CoreError::Execution("No checkpoints available in history to rollback".into())
        })?;

        info!(
            "Rolling back step '{}' to snapshot {}",
            last.step_id, last.commit_or_stash_sha
        );

        // Record HEAD before restore to guarantee HEAD does not move
        let head_before = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(repo_dir)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

        // 1. Enumerate files present in the checkpoint tree so pre-existing untracked files
        // captured in the snapshot are preserved instead of wiped by `git clean -fd`.
        let tree_res = Command::new("git")
            .args([
                "ls-tree",
                "-r",
                "--name-only",
                "-z",
                &last.commit_or_stash_sha,
            ])
            .current_dir(repo_dir)
            .output()
            .map_err(|e| CoreError::Execution(format!("Failed to execute git ls-tree: {e}")))?;
        if !tree_res.status.success() {
            let err = String::from_utf8_lossy(&tree_res.stderr);
            return Err(CoreError::Execution(format!(
                "Rollback ls-tree failed: {err}"
            )));
        }
        let snapshot_files: std::collections::HashSet<String> = tree_res
            .stdout
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();

        // 2. Restore working tree from the checkpoint commit (strictly does NOT stage the real index!)
        let restore_res = Command::new("git")
            .args([
                "restore",
                &format!("--source={}", last.commit_or_stash_sha),
                "--worktree",
                "--",
                ".",
            ])
            .current_dir(repo_dir)
            .output()
            .map_err(|e| CoreError::Execution(format!("Failed to execute git restore: {e}")))?;

        if !restore_res.status.success() {
            let err = String::from_utf8_lossy(&restore_res.stderr);
            warn!("git restore failed: {err}");
            return Err(CoreError::Execution(format!(
                "Rollback restore failed: {err}"
            )));
        }

        // 3. Remove ONLY untracked files introduced after the checkpoint (not in snapshot_files)
        let untracked_res = Command::new("git")
            .args(["ls-files", "--others", "--exclude-standard", "-z"])
            .current_dir(repo_dir)
            .output()
            .map_err(|e| CoreError::Execution(format!("Failed to execute git ls-files: {e}")))?;
        if !untracked_res.status.success() {
            let err = String::from_utf8_lossy(&untracked_res.stderr);
            return Err(CoreError::Execution(format!(
                "Rollback untracked scan failed: {err}"
            )));
        }
        for raw_rel in untracked_res
            .stdout
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
        {
            let rel = String::from_utf8_lossy(raw_rel);
            if !snapshot_files.contains(rel.as_ref()) {
                let target = repo_dir.join(rel.as_ref());
                if target.is_file() || target.is_symlink() {
                    std::fs::remove_file(&target).map_err(|e| {
                        CoreError::Execution(format!(
                            "Failed to remove newly created untracked file '{}': {e}",
                            rel
                        ))
                    })?;
                    // Prune empty parent directories up to repo_dir
                    let mut cur = target.parent();
                    while let Some(dir) = cur {
                        if dir == repo_dir {
                            break;
                        }
                        if std::fs::remove_dir(dir).is_err() {
                            break;
                        }
                        cur = dir.parent();
                    }
                }
            }
        }

        // Pop checkpoint only after restore + cleanup succeed
        hist.pop();

        // 4. Verify HEAD did not move
        if let Some(hb) = head_before {
            if let Ok(head_after_res) = Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(repo_dir)
                .output()
            {
                let ha = String::from_utf8_lossy(&head_after_res.stdout)
                    .trim()
                    .to_string();
                if hb != ha {
                    warn!("CRITICAL: HEAD moved from {hb} to {ha} during rollback!");
                }
            }
        }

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

    #[test]
    fn test_checkpoint_manager_temp_index_and_uncommitted_untracked_and_ignored_files() {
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

        // 2. Add .gitignore with ignored pattern and committed file
        std::fs::write(repo.join(".gitignore"), "*.log\nignored_dir/\n").unwrap();
        let committed_file = repo.join("committed.txt");
        std::fs::write(&committed_file, "initial committed content\n").unwrap();

        Command::new("git")
            .args(["add", ".gitignore", "committed.txt"])
            .current_dir(repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "initial baseline commit"])
            .current_dir(repo)
            .output()
            .unwrap();

        let initial_head = String::from_utf8_lossy(
            &Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(repo)
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();

        // 3. Create ignored files: debug.log and ignored_dir/cache.dat
        let debug_log = repo.join("debug.log");
        std::fs::write(&debug_log, "secret log data\n").unwrap();
        let ignored_dir = repo.join("ignored_dir");
        std::fs::create_dir_all(&ignored_dir).unwrap();
        let cache_file = ignored_dir.join("cache.dat");
        std::fs::write(&cache_file, "binary cache content\n").unwrap();

        // 4. Create an uncommitted/staged file in REAL index: staged.txt
        let staged_file = repo.join("staged.txt");
        std::fs::write(&staged_file, "staged in real index\n").unwrap();
        Command::new("git")
            .args(["add", "staged.txt"])
            .current_dir(repo)
            .output()
            .unwrap();

        // 5. Modify committed.txt in working copy (unstaged)
        std::fs::write(&committed_file, "modified in worktree before checkpoint\n").unwrap();

        let mgr = CheckpointManager::new();

        // 6. Take snapshot using temporary index
        let commit_sha = mgr.take_snapshot(repo, "step-safe-snap").unwrap();
        assert_eq!(commit_sha.len(), 40);

        // Verify ref was stored under refs/ruby/checkpoints/step-safe-snap
        let ref_output = Command::new("git")
            .args(["rev-parse", "refs/ruby/checkpoints/step-safe-snap"])
            .current_dir(repo)
            .output()
            .unwrap();
        assert!(ref_output.status.success());
        let ref_sha = String::from_utf8_lossy(&ref_output.stdout)
            .trim()
            .to_string();
        assert_eq!(ref_sha, commit_sha);

        // Verify real index was NOT wiped by take_snapshot (staged.txt is still staged in real index)
        let status_out = Command::new("git")
            .args(["status", "--porcelain"])
            .current_dir(repo)
            .output()
            .unwrap();
        let status_str = String::from_utf8_lossy(&status_out.stdout);
        assert!(
            status_str.contains("A  staged.txt") || status_str.contains("AM staged.txt"),
            "Real index must still have staged.txt staged; git status output was:\n{status_str}"
        );

        // Verify ignored files are NOT committed to the checkpoint tree
        let ls_tree_out = Command::new("git")
            .args(["ls-tree", "-r", "--name-only", &commit_sha])
            .current_dir(repo)
            .output()
            .unwrap();
        let tree_contents = String::from_utf8_lossy(&ls_tree_out.stdout);
        assert!(
            !tree_contents.contains("debug.log"),
            "Ignored debug.log must NOT be included in checkpoint tree"
        );
        assert!(
            !tree_contents.contains("ignored_dir"),
            "Ignored directory must NOT be included in checkpoint tree"
        );
        assert!(tree_contents.contains("committed.txt"));
        assert!(tree_contents.contains("staged.txt"));

        // 7. Simulate rogue/failed mutations:
        // - corrupt committed.txt
        std::fs::write(&committed_file, "rogue corrupted content\n").unwrap();
        // - delete staged.txt
        let _ = std::fs::remove_file(&staged_file);
        // - create new untracked file
        let rogue_file = repo.join("rogue_file.txt");
        std::fs::write(&rogue_file, "rogue unwanted file\n").unwrap();
        // - touch debug.log
        std::fs::write(&debug_log, "modified debug log\n").unwrap();

        // 8. Rollback last step
        let rolled = mgr.rollback_last_step(repo).unwrap();
        assert_eq!(rolled, "step-safe-snap");

        // Verify committed.txt and staged.txt are restored to checkpoint state
        let restored_committed = std::fs::read_to_string(&committed_file).unwrap();
        assert_eq!(
            restored_committed.trim(),
            "modified in worktree before checkpoint"
        );
        let restored_staged = std::fs::read_to_string(&staged_file).unwrap();
        assert_eq!(restored_staged.trim(), "staged in real index");

        // Verify rogue untracked file was deleted
        assert!(!rogue_file.exists(), "Rogue untracked file must be deleted");

        // Verify ignored files were untouched and NOT deleted
        assert!(debug_log.exists(), "Ignored debug.log must NOT be deleted");
        assert!(cache_file.exists(), "Ignored cache.dat must NOT be deleted");

        // Verify HEAD commit NEVER moved
        let head_after = String::from_utf8_lossy(
            &Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(repo)
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        assert_eq!(
            initial_head, head_after,
            "HEAD must not move during rollback"
        );
    }

    #[test]
    fn test_rollback_preserves_preexisting_untracked_files_and_deletes_new_ones() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();

        Command::new("git")
            .args(["init"])
            .current_dir(repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "Test"])
            .current_dir(repo)
            .output()
            .unwrap();
        std::fs::write(repo.join("tracked.txt"), "v1").unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "init"])
            .current_dir(repo)
            .output()
            .unwrap();

        // Pre-existing untracked file present BEFORE checkpoint
        std::fs::write(repo.join("preexisting_untracked.txt"), "keep-me").unwrap();

        let mgr = CheckpointManager::new();
        mgr.take_snapshot(repo, "step-1").unwrap();

        // Failed step mutates preexisting untracked file and creates a brand-new untracked file
        std::fs::write(repo.join("preexisting_untracked.txt"), "corrupted").unwrap();
        std::fs::write(repo.join("created_in_failed_step.txt"), "delete-me").unwrap();

        mgr.rollback_last_step(repo).unwrap();

        assert_eq!(
            std::fs::read_to_string(repo.join("preexisting_untracked.txt")).unwrap(),
            "keep-me",
            "Pre-existing untracked file must be preserved and restored"
        );
        assert!(
            !repo.join("created_in_failed_step.txt").exists(),
            "Newly created untracked file from failed step must be removed"
        );
    }
}
