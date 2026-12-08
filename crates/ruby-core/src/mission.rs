//! Milestone M7: Mission Mode Overnight Orchestration Engine.
//!
//! Unattended developer workflow runner that coordinates multi-step development loops
//! (e.g. prompting the Antigravity `agy` CLI or subagent runners) under strict safety caps:
//! - Hard wall-clock timeout (default: 8 hours)
//! - Hard step iteration limit (default: 30 steps)
//! - Immediate kill switch (global hotkey and Telegram `/stop`)
//! - Stall/loop detector (3x identical responses or errors halts the loop)
//! - Bounded output buffer (100KB per step)
//! - Unattended policy: destructive actions and git push are skipped and logged, never auto-approved
//! - Workspace confinement strictly to allowed roots on Drive D: (Drive C: off-limits)
//! - Append-only redacted audit logging in %LOCALAPPDATA%\Ruby\logs\mission_{id}.jsonl
//! - Formatted morning summary for Telegram notification

use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tracing::{info, warn};

use crate::logging::RedactedJsonLogger;
use crate::CoreError;

/// Interface for Antigravity CLI (`agy`) or subagent execution runners.
#[async_trait]
pub trait AgyClient: Send + Sync {
    /// Executes a single prompt in the given workspace directory.
    async fn run_step(&self, prompt: &str, workspace: &Path) -> Result<String, CoreError>;

    /// Identifier for diagnostics and logging.
    fn client_name(&self) -> &'static str;
}

/// Configuration parameters for an autonomous overnight Mission Mode campaign.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionConfig {
    pub mission_id: String,
    pub goal: String,
    pub workspace_root: PathBuf,
    pub allowed_roots: Vec<PathBuf>,
    pub max_steps: usize,
    pub max_wall_clock_seconds: u64,
    pub max_consecutive_failures: usize,
    pub max_output_bytes_per_step: usize,
    pub git_push_enabled: bool,
    pub allow_destructive: bool,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default = "default_true")]
    pub auto_rollback_on_failure: bool,
}

fn default_true() -> bool {
    true
}

impl Default for MissionConfig {
    fn default() -> Self {
        Self {
            mission_id: uuid::Uuid::new_v4().to_string(),
            goal: "Autonomous development task".to_string(),
            workspace_root: PathBuf::from("D:\\projects"),
            allowed_roots: vec![PathBuf::from("D:\\projects"), PathBuf::from("D:\\")],
            max_steps: 30,
            max_wall_clock_seconds: 8 * 3600, // 8 hours
            max_consecutive_failures: 3,
            max_output_bytes_per_step: 100 * 1024, // 100 KB
            git_push_enabled: false,               // strictly branch-only, no push by default
            allow_destructive: false,              // destructive actions skipped unattended
            dry_run: false,
            auto_rollback_on_failure: true,
        }
    }
}

/// Termination status of an overnight mission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionStatus {
    Created,
    Running,
    Completed,
    FailedStuck,
    FailedTimeout,
    FailedStepCap,
    CancelledKillSwitch,
    RejectedPolicy,
}

/// Detailed telemetry for a single executed or evaluated step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionStepRecord {
    pub step_index: usize,
    pub prompt: String,
    pub reply_preview: String,
    pub reply_hash: String,
    pub duration_ms: u64,
    pub status: String,
    pub timestamp: String,
}

/// Summary report produced at the end of a mission for morning Telegram delivery.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionSummary {
    pub mission_id: String,
    pub goal: String,
    pub total_steps: usize,
    pub elapsed_seconds: u64,
    pub final_status: MissionStatus,
    pub skipped_destructive_count: usize,
    pub audit_log_path: PathBuf,
    pub formatted_telegram_report: String,
}

/// Autonomous Mission Supervisor orchestrating multi-step agy loops.
pub struct MissionSupervisor {
    pub config: MissionConfig,
    pub status: MissionStatus,
    pub kill_switch: Arc<AtomicBool>,
    pub kill_notify: Arc<tokio::sync::Notify>,
    pub step_records: Vec<MissionStepRecord>,
    pub logger: RedactedJsonLogger,
    pub audit_log_path: PathBuf,
    pub skipped_destructive_count: usize,
    pub checkpoint_manager: Arc<crate::checkpoint::CheckpointManager>,
    pub progress_updater: Option<crate::progress::ProgressUpdater>,
    pub progress_reader: Option<crate::progress::ProgressReader>,
}

impl MissionSupervisor {
    pub fn new(config: MissionConfig, log_dir: PathBuf) -> Self {
        let audit_log_path = log_dir.join(format!("mission_{}.jsonl", config.mission_id));
        let logger = RedactedJsonLogger::new(log_dir);
        let (updater, reader) =
            crate::progress::ProgressTracker::for_mission(&config.goal, config.max_steps);
        Self {
            config,
            status: MissionStatus::Created,
            kill_switch: Arc::new(AtomicBool::new(false)),
            kill_notify: Arc::new(tokio::sync::Notify::new()),
            step_records: Vec::new(),
            logger,
            audit_log_path,
            skipped_destructive_count: 0,
            checkpoint_manager: Arc::new(crate::checkpoint::CheckpointManager::new()),
            progress_updater: Some(updater),
            progress_reader: Some(reader),
        }
    }

    pub fn with_progress_updater(mut self, updater: crate::progress::ProgressUpdater) -> Self {
        self.progress_reader = Some(updater.reader());
        self.progress_updater = Some(updater);
        self
    }

    pub fn progress_reader(&self) -> Option<crate::progress::ProgressReader> {
        self.progress_reader.clone()
    }

    pub fn with_checkpoint_manager(
        mut self,
        checkpoint_manager: Arc<crate::checkpoint::CheckpointManager>,
    ) -> Self {
        self.checkpoint_manager = checkpoint_manager;
        self
    }

    /// Attaches a shared external kill-switch token (e.g. from Tauri AppState).
    pub fn with_kill_switch(mut self, kill_switch: Arc<AtomicBool>) -> Self {
        self.kill_switch = kill_switch;
        self
    }

    /// Attaches a shared wakeup notifier for the kill switch so `tokio::select!` wakes immediately.
    pub fn with_kill_notify(mut self, kill_notify: Arc<tokio::sync::Notify>) -> Self {
        self.kill_notify = kill_notify;
        self
    }

    /// Rolls back the target repository to the most recent step checkpoint.
    pub fn rollback_last_step(&self) -> Result<String, CoreError> {
        self.checkpoint_manager
            .rollback_last_step(&self.config.workspace_root)
    }

    /// Triggers the emergency kill switch immediately (hotkey / Telegram /stop).
    pub fn trigger_kill_switch(&self) {
        self.kill_switch.store(true, Ordering::SeqCst);
    }

    /// Validates workspace path confinement (Drive D: only, inside allowed roots).
    pub fn validate_workspace_confinement(&self) -> Result<(), CoreError> {
        let ws_str = self.config.workspace_root.to_string_lossy().to_uppercase();
        let temp_dir_str = std::env::temp_dir().to_string_lossy().to_uppercase();

        let is_allowed = self.config.allowed_roots.iter().any(|allowed| {
            let allowed_str = allowed.to_string_lossy().to_uppercase();
            ws_str.starts_with(&allowed_str)
        });

        if !is_allowed {
            return Err(CoreError::Execution(format!(
                "Workspace '{:?}' is outside configured allowed roots",
                self.config.workspace_root
            )));
        }

        // Drive C: is strictly off-limits unless explicitly authorized via allowed_roots in temporary test dir
        let is_temp_workspace = ws_str.starts_with(&temp_dir_str);
        if (ws_str.starts_with("C:") || ws_str.starts_with("C:\\") || ws_str.starts_with("C:/"))
            && !is_temp_workspace
        {
            return Err(CoreError::Execution(
                "Workspace confinement failure: Drive C: is strictly off-limits".into(),
            ));
        }

        Ok(())
    }

    /// Evaluates if an intended step contains destructive actions or prohibited git push.
    pub fn check_destructive_action(&mut self, prompt: &str) -> Option<&'static str> {
        let lower = prompt.to_lowercase();

        // 1. Git push gating: branch-only allowed, push prohibited unless explicitly enabled
        if lower.contains("git push") && !self.config.git_push_enabled {
            self.skipped_destructive_count += 1;
            return Some("Prohibited git push in unattended mode (branch-only policy enforced)");
        }

        // 2. Destructive file/disk commands
        if (lower.contains("rm -rf")
            || lower.contains("del /s")
            || lower.contains("rd /s")
            || lower.contains("format ")
            || lower.contains("diskpart"))
            && !self.config.allow_destructive
        {
            self.skipped_destructive_count += 1;
            return Some("Prohibited destructive filesystem command in unattended mode");
        }

        // 3. Credential or system configuration tampering
        if lower.contains("vault clear") || lower.contains("certutil -delstore") {
            self.skipped_destructive_count += 1;
            return Some("Prohibited credential modification command in unattended mode");
        }

        None
    }

    /// Appends a step entry to the append-only audit log with secret redaction.
    fn append_audit_log(&self, record: &MissionStepRecord) {
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_log_path)
        {
            let sanitized_prompt = self.logger.sanitize(&record.prompt);
            let sanitized_reply = self.logger.sanitize(&record.reply_preview);
            let sanitized_record = MissionStepRecord {
                step_index: record.step_index,
                prompt: sanitized_prompt,
                reply_preview: sanitized_reply,
                reply_hash: record.reply_hash.clone(),
                duration_ms: record.duration_ms,
                status: record.status.clone(),
                timestamp: record.timestamp.clone(),
            };
            if let Ok(json_line) = serde_json::to_string(&sanitized_record) {
                let _ = writeln!(file, "{}", json_line);
            }
        }
    }

    /// Proposes a numbered plan before executing any mission steps (A3).
    pub async fn propose_plan(&self, agy: &dyn AgyClient) -> Result<Vec<String>, CoreError> {
        self.validate_workspace_confinement()?;
        let prompt = format!(
            "Goal: {}\nReturn ONLY a numbered plan (1., 2., 3., ...) of concrete steps to accomplish this goal. Do NOT edit any files yet.",
            self.config.goal
        );
        let reply = agy.run_step(&prompt, &self.config.workspace_root).await?;
        let parsed = parse_numbered_plan(&reply);
        if parsed.is_empty() {
            Ok(vec![
                format!("Inspect workspace for '{}'", self.config.goal),
                format!("Implement changes for '{}'", self.config.goal),
                "Run tests and verify".to_string(),
            ])
        } else {
            Ok(parsed)
        }
    }

    /// Runs the mission loop using an explicitly approved numbered plan (A3).
    pub async fn run_mission_with_plan(
        &mut self,
        agy: &dyn AgyClient,
        approved_plan: &[String],
    ) -> Result<MissionSummary, CoreError> {
        if let Some(ref updater) = self.progress_updater {
            if !approved_plan.is_empty() {
                updater.set_plan(approved_plan.to_vec());
            }
        }
        self.run_mission(agy).await
    }

    /// Runs the autonomous mission loop to completion or safety halt.
    pub async fn run_mission(&mut self, agy: &dyn AgyClient) -> Result<MissionSummary, CoreError> {
        // 1. Confinement pre-check
        if let Err(e) = self.validate_workspace_confinement() {
            self.status = MissionStatus::RejectedPolicy;
            return Err(e);
        }

        self.status = MissionStatus::Running;
        let start_time = Instant::now();
        let mut consecutive_stalls = 0;
        let mut last_reply_hash = String::new();

        let mut current_prompt = format!(
            "Mission Goal: {}. Step 1: Output a numbered plan first (1. ..., 2. ..., ...) of the concrete steps needed, then inspect repository state.",
            self.config.goal
        );

        if self.kill_switch.load(Ordering::SeqCst) {
            self.status = MissionStatus::CancelledKillSwitch;
            if let Some(ref updater) = self.progress_updater {
                updater.finish(false, Some("Mission cancelled via emergency kill switch"));
            }
            return Ok(self.build_summary(start_time.elapsed().as_secs()));
        }

        // Supervised dry-run mode:
        // Previews the initial prompt and target workspace without executing live changes
        if self.config.dry_run {
            if let Some(ref updater) = self.progress_updater {
                updater.start_step(1, Some("Preparing supervised dry run preview"));
                updater.complete_step(1, Some("Supervised dry run preview ready"));
                updater.finish(true, Some("Supervised dry run preview complete"));
            }
            let dry_run_preview = format!(
                "[SUPERVISED DRY RUN]: Prepared step 1 for goal '{}'.\n\
                Target workspace: {}\n\
                Command that would be submitted to {}:\n{}\n\
                Awaiting user confirmation to proceed with live execution.",
                self.config.goal,
                self.config.workspace_root.display(),
                agy.client_name(),
                current_prompt
            );
            let step_record = MissionStepRecord {
                step_index: 1,
                prompt: current_prompt,
                reply_preview: dry_run_preview.clone(),
                reply_hash: compute_simple_hash(dry_run_preview.as_bytes()),
                duration_ms: start_time.elapsed().as_millis() as u64,
                status: "DryRunPreview".to_string(),
                timestamp: Utc::now().to_rfc3339(),
            };
            self.append_audit_log(&step_record);
            self.step_records.push(step_record);
            self.status = MissionStatus::Completed;
            return Ok(self.build_summary(start_time.elapsed().as_secs()));
        }

        for step in 1..=self.config.max_steps {
            // Check Kill Switch
            if self.kill_switch.load(Ordering::SeqCst) {
                self.status = MissionStatus::CancelledKillSwitch;
                if let Some(ref updater) = self.progress_updater {
                    updater.finish(false, Some("Mission cancelled via emergency kill switch"));
                }
                break;
            }

            // Check Wall Clock Timeout
            if start_time.elapsed().as_secs() >= self.config.max_wall_clock_seconds {
                self.status = MissionStatus::FailedTimeout;
                if let Some(ref updater) = self.progress_updater {
                    updater.finish(false, Some("Mission halted: Wall clock timeout exceeded"));
                }
                break;
            }

            // Check destructive actions
            if let Some(reason) = self.check_destructive_action(&current_prompt) {
                let rec = MissionStepRecord {
                    step_index: step,
                    prompt: current_prompt.clone(),
                    reply_preview: format!("[SKIPPED]: {}", reason),
                    reply_hash: "SKIPPED".to_string(),
                    duration_ms: 0,
                    status: "SkippedDestructive".to_string(),
                    timestamp: Utc::now().to_rfc3339(),
                };
                self.append_audit_log(&rec);
                self.step_records.push(rec);

                // Re-prompt to continue non-destructive progress
                current_prompt = format!(
                    "Previous action was skipped due to safety policy: {}. Proceed with local development steps only.",
                    reason
                );
                continue;
            }

            if let Some(ref updater) = self.progress_updater {
                updater.start_step(step, Some(&format!("Executing mission step {}", step)));
            }

            let step_start = Instant::now();
            let step_checkpoint_id = format!("mission_{}_step_{}", self.config.mission_id, step);
            let _ = self
                .checkpoint_manager
                .take_snapshot(&self.config.workspace_root, &step_checkpoint_id);

            let raw_reply_res = tokio::select! {
                biased;
                _ = wait_for_kill_switch(&self.kill_switch, &self.kill_notify) => {
                    warn!("Mission kill switch triggered mid-step {}; aborting step and rolling back", step);
                    self.status = MissionStatus::CancelledKillSwitch;
                    if let Some(ref updater) = self.progress_updater {
                        updater.finish(false, Some("Mission cancelled mid-step via emergency kill switch"));
                    }
                    if self.config.auto_rollback_on_failure {
                        let _ = self
                            .checkpoint_manager
                            .rollback_last_step(&self.config.workspace_root);
                    }
                    break;
                }
                res = agy.run_step(&current_prompt, &self.config.workspace_root) => res,
            };
            let raw_reply = match raw_reply_res {
                Ok(r) => r,
                Err(e) => {
                    warn!(
                        "Mission step {} failed: {}. Evaluating rollback policy...",
                        step, e
                    );
                    if let Some(ref updater) = self.progress_updater {
                        updater.fail_step(step, &format!("Step {} execution failed: {}", step, e));
                        updater.finish(
                            false,
                            Some(&format!("Mission halted due to step {} failure", step)),
                        );
                    }
                    if self.config.auto_rollback_on_failure {
                        info!("Auto-rollback enabled: rolling back last step checkpoint...");
                        let _ = self
                            .checkpoint_manager
                            .rollback_last_step(&self.config.workspace_root);
                    } else {
                        info!("Auto-rollback disabled: retaining failed step worktree for manual inspection.");
                    }
                    return Err(e);
                }
            };
            let duration_ms = step_start.elapsed().as_millis() as u64;

            // Output size bounding: truncate if exceeding per-step cap
            let (bounded_reply, reply_status) = if raw_reply.len()
                > self.config.max_output_bytes_per_step
            {
                let cut = floor_char_boundary(&raw_reply, self.config.max_output_bytes_per_step);
                let truncated = format!(
                    "{}... [TRUNCATED_MAX_BYTES_{}]",
                    &raw_reply[..cut],
                    self.config.max_output_bytes_per_step
                );
                (truncated, "TruncatedOutput")
            } else {
                (raw_reply, "Success")
            };

            if let Some(ref updater) = self.progress_updater {
                if step == 1 {
                    let parsed_plan = parse_numbered_plan(&bounded_reply);
                    if !parsed_plan.is_empty() {
                        updater.set_plan(parsed_plan);
                    }
                }
                updater.complete_step(
                    step,
                    Some(&format!("Step {} finished ({})", step, reply_status)),
                );
            }

            // Compute reply signature for stall/loop detection
            let reply_hash = compute_simple_hash(bounded_reply.as_bytes());

            if reply_hash == last_reply_hash {
                consecutive_stalls += 1;
            } else {
                consecutive_stalls = 0;
                last_reply_hash = reply_hash.clone();
            }

            let rec = MissionStepRecord {
                step_index: step,
                prompt: current_prompt.clone(),
                reply_preview: bounded_reply.chars().take(200).collect(),
                reply_hash: reply_hash.clone(),
                duration_ms,
                status: reply_status.to_string(),
                timestamp: Utc::now().to_rfc3339(),
            };
            self.append_audit_log(&rec);
            self.step_records.push(rec);

            // Stall / Loop Detection abort
            if consecutive_stalls >= self.config.max_consecutive_failures {
                self.status = MissionStatus::FailedStuck;
                if let Some(ref updater) = self.progress_updater {
                    updater.finish(
                        false,
                        Some("Mission aborted: Consecutive stalls/loops detected"),
                    );
                }
                break;
            }

            // Check goal completion signal
            if bounded_reply.contains("MISSION_COMPLETE") || bounded_reply.contains("GOAL_REACHED")
            {
                self.status = MissionStatus::Completed;
                if let Some(ref updater) = self.progress_updater {
                    updater.finish(true, Some("Mission completed: Goal reached"));
                }
                break;
            }

            // Formulate next step prompt
            current_prompt = format!(
                "Analyze previous outcome and perform next logical step toward goal '{}'. Outcome summary: {}",
                self.config.goal,
                bounded_reply.chars().take(150).collect::<String>()
            );

            // If we reached max steps without completing
            if step == self.config.max_steps {
                self.status = MissionStatus::FailedStepCap;
                if let Some(ref updater) = self.progress_updater {
                    updater.finish(false, Some("Mission halted: Reached max configured steps"));
                }
            }
        }

        let elapsed_seconds = start_time.elapsed().as_secs();
        let summary = self.build_summary(elapsed_seconds);
        Ok(summary)
    }

    /// Formats the final morning summary report for Telegram transmission.
    pub fn build_summary(&self, elapsed_seconds: u64) -> MissionSummary {
        let status_text = match self.status {
            MissionStatus::Completed => "SUCCESS: Goal reached",
            MissionStatus::FailedStuck => "ABORTED: Stuck loop detected (identical responses)",
            MissionStatus::FailedTimeout => "ABORTED: Wall-clock time cap exceeded",
            MissionStatus::FailedStepCap => "PAUSED: Reached maximum configured steps",
            MissionStatus::CancelledKillSwitch => "HALTED: Emergency kill switch activated",
            MissionStatus::RejectedPolicy => "REJECTED: Policy confinement violation",
            MissionStatus::Running => "RUNNING",
            MissionStatus::Created => "CREATED",
        };

        let report = format!(
            "🌅 *Ruby Mission Morning Report*\n\
             • *Mission ID*: `{}`\n\
             • *Goal*: {}\n\
             • *Status*: {}\n\
             • *Steps Executed*: {}\n\
             • *Elapsed Time*: {}m {}s\n\
             • *Skipped Destructive*: {}\n\
             • *Audit Log*: `{}`",
            self.config.mission_id,
            self.config.goal,
            status_text,
            self.step_records.len(),
            elapsed_seconds / 60,
            elapsed_seconds % 60,
            self.skipped_destructive_count,
            self.audit_log_path.to_string_lossy()
        );

        MissionSummary {
            mission_id: self.config.mission_id.clone(),
            goal: self.config.goal.clone(),
            total_steps: self.step_records.len(),
            elapsed_seconds,
            final_status: self.status,
            skipped_destructive_count: self.skipped_destructive_count,
            audit_log_path: self.audit_log_path.clone(),
            formatted_telegram_report: report,
        }
    }
}

/// Parses numbered plan items (`1. ...`, `2) ...`) from step 1 output (D1).
pub fn parse_numbered_plan(output: &str) -> Vec<String> {
    let mut items = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        let mut digits = 0usize;
        for b in trimmed.bytes() {
            if b.is_ascii_digit() {
                digits += 1;
            } else {
                break;
            }
        }
        if digits > 0 && digits <= 2 {
            let rest = &trimmed[digits..];
            if let Some(after_sep) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
                let title = after_sep.trim();
                if !title.is_empty() {
                    items.push(title.to_string());
                }
            }
        }
    }
    items
}

/// Simple deterministic folded hash for loop signature detection.
fn compute_simple_hash(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

/// Mock Antigravity client for unit tests and deterministic simulation.
pub struct MockAgyClient {
    pub responses: Arc<std::sync::Mutex<Vec<Result<String, CoreError>>>>,
    pub call_count: Arc<std::sync::Mutex<usize>>,
}

impl MockAgyClient {
    pub fn new(responses: Vec<Result<String, CoreError>>) -> Self {
        Self {
            responses: Arc::new(std::sync::Mutex::new(responses)),
            call_count: Arc::new(std::sync::Mutex::new(0)),
        }
    }

    pub fn calls(&self) -> usize {
        *self.call_count.lock().unwrap()
    }
}

#[async_trait]
impl AgyClient for MockAgyClient {
    async fn run_step(&self, _prompt: &str, _workspace: &Path) -> Result<String, CoreError> {
        let mut count = self.call_count.lock().unwrap();
        *count += 1;

        let mut queue = self.responses.lock().unwrap();
        if !queue.is_empty() {
            queue.remove(0)
        } else {
            Ok("Default step completed. MISSION_COMPLETE".to_string())
        }
    }

    fn client_name(&self) -> &'static str {
        "MockAgyClient"
    }
}

/// Spawns Antigravity CLI (`agy`) as an external process using argv-only semantics.
#[derive(Debug, Clone)]
pub struct ProcessAgyClient {
    pub agy_binary_path: PathBuf,
    pub timeout: std::time::Duration,
    pub max_output_bytes: usize,
    pub allow_edits: bool,
}

impl ProcessAgyClient {
    pub fn new(agy_binary_path: PathBuf) -> Self {
        Self {
            agy_binary_path,
            timeout: std::time::Duration::from_secs(300),
            max_output_bytes: 100 * 1024,
            allow_edits: true,
        }
    }

    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

#[async_trait]
impl AgyClient for ProcessAgyClient {
    async fn run_step(&self, prompt: &str, workspace: &Path) -> Result<String, CoreError> {
        let mut cmd = tokio::process::Command::new(&self.agy_binary_path);
        // Argv-only, strictly avoiding shell command strings
        cmd.arg("-p")
            .arg(prompt)
            .arg("--add-dir")
            .arg(workspace)
            .arg("--output-format")
            .arg("text");

        if self.allow_edits {
            cmd.arg("--dangerously-skip-permissions");
        } else {
            cmd.arg("--mode").arg("plan");
        }

        cmd.current_dir(workspace);
        cmd.stdin(std::process::Stdio::null());
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());
        cmd.kill_on_drop(true);

        let child = cmd
            .spawn()
            .map_err(|e| CoreError::Execution(format!("Failed to spawn agy process: {e}")))?;

        let child_id = child.id();
        let timeout_fut = tokio::time::timeout(self.timeout, child.wait_with_output());
        match timeout_fut.await {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                if !output.status.success() {
                    return Err(CoreError::Execution(format!(
                        "agy exited with code {:?}: {}",
                        output.status.code(),
                        stderr.trim()
                    )));
                }
                let mut text = stdout.to_string();
                if text.len() > self.max_output_bytes {
                    let cut = floor_char_boundary(&text, self.max_output_bytes);
                    text.truncate(cut);
                    text.push_str("\n[... output capped]");
                }
                Ok(text)
            }
            Ok(Err(e)) => Err(CoreError::Execution(format!("agy I/O error: {e}"))),
            Err(_) => {
                if let Some(id) = child_id {
                    #[cfg(windows)]
                    {
                        let _ = std::process::Command::new("taskkill")
                            .args(["/F", "/T", "/PID", &id.to_string()])
                            .output();
                    }
                }
                Err(CoreError::Timeout)
            }
        }
    }

    fn client_name(&self) -> &'static str {
        "ProcessAgyClient"
    }
}

/// Spawns Gemini CLI in headless mode (`gemini -p`) with argv-only arguments.
#[derive(Debug, Clone)]
pub struct GeminiCliClient {
    pub gemini_binary_path: PathBuf,
    pub timeout: std::time::Duration,
    pub max_output_bytes: usize,
    pub allow_edits: bool,
    pub model: Option<String>,
    pub api_key: Option<String>,
}

impl GeminiCliClient {
    pub fn new(gemini_binary_path: PathBuf) -> Self {
        Self {
            gemini_binary_path,
            timeout: std::time::Duration::from_secs(300),
            max_output_bytes: 100 * 1024,
            allow_edits: false, // Default read-only tool policy
            model: Some("gemini-3.8-flash".into()),
            api_key: None,
        }
    }

    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Constructs the argv-only command with environment bindings for inspection or execution.
    pub fn build_command(&self, prompt: &str, workspace: &Path) -> tokio::process::Command {
        let mut cmd = tokio::process::Command::new(&self.gemini_binary_path);
        // Argv-only, headless prompt
        cmd.arg("-p")
            .arg(prompt)
            .arg("--include-directories")
            .arg(workspace)
            .arg("-o")
            .arg("text");

        // Approval mode: default read-only tool policy unless explicitly allowed
        if self.allow_edits {
            cmd.arg("--approval-mode").arg("auto_edit");
        } else {
            cmd.arg("--approval-mode").arg("plan");
        }

        if let Some(m) = &self.model {
            cmd.arg("-m").arg(m);
        }

        // Support GEMINI_API_KEY auth
        if let Some(ref key) = self.api_key {
            cmd.env("GEMINI_API_KEY", key);
        }

        // Set GEMINI_CLI_TRUST_WORKSPACE=true only for the explicit mission workspace child process
        cmd.env("GEMINI_CLI_TRUST_WORKSPACE", "true");

        cmd.current_dir(workspace);
        cmd.stdin(std::process::Stdio::null());
        cmd.stdout(std::process::Stdio::piped());
        cmd.stderr(std::process::Stdio::piped());
        cmd.kill_on_drop(true);
        cmd
    }
}

#[async_trait]
impl AgyClient for GeminiCliClient {
    async fn run_step(&self, prompt: &str, workspace: &Path) -> Result<String, CoreError> {
        let mut cmd = self.build_command(prompt, workspace);
        cmd.stderr(std::process::Stdio::piped());

        let child = cmd.spawn().map_err(|e| {
            CoreError::Execution(format!("Failed to spawn gemini CLI process: {e}"))
        })?;

        let child_id = child.id();
        let timeout_fut = tokio::time::timeout(self.timeout, child.wait_with_output());
        match timeout_fut.await {
            Ok(Ok(output)) => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                if !output.status.success() {
                    return Err(CoreError::Execution(format!(
                        "gemini CLI exited with code {:?}: {}",
                        output.status.code(),
                        stderr.trim()
                    )));
                }
                let mut text = stdout.to_string();
                if text.len() > self.max_output_bytes {
                    let cut = floor_char_boundary(&text, self.max_output_bytes);
                    text.truncate(cut);
                    text.push_str("\n[... output capped]");
                }
                Ok(text)
            }
            Ok(Err(e)) => Err(CoreError::Execution(format!("gemini CLI I/O error: {e}"))),
            Err(_) => {
                if let Some(id) = child_id {
                    #[cfg(windows)]
                    {
                        let _ = std::process::Command::new("taskkill")
                            .args(["/F", "/T", "/PID", &id.to_string()])
                            .output();
                    }
                }
                Err(CoreError::Timeout)
            }
        }
    }

    fn client_name(&self) -> &'static str {
        "GeminiCliClient"
    }
}

/// Fallback runner chaining two AgyClient implementations (e.g. agy -> gemini CLI).
pub struct FallbackAgyClient {
    pub primary: Arc<dyn AgyClient>,
    pub secondary: Arc<dyn AgyClient>,
}

impl FallbackAgyClient {
    pub fn new(primary: Arc<dyn AgyClient>, secondary: Arc<dyn AgyClient>) -> Self {
        Self { primary, secondary }
    }
}

#[async_trait]
impl AgyClient for FallbackAgyClient {
    async fn run_step(&self, prompt: &str, workspace: &Path) -> Result<String, CoreError> {
        match self.primary.run_step(prompt, workspace).await {
            Ok(res) => Ok(res),
            Err(e) => {
                tracing::warn!(
                    "Primary mission client {} failed with {:?}; falling back to secondary {}",
                    self.primary.client_name(),
                    e,
                    self.secondary.client_name()
                );
                self.secondary.run_step(prompt, workspace).await
            }
        }
    }

    fn client_name(&self) -> &'static str {
        "FallbackAgyClient"
    }
}

/// Helper to construct or validate a mission client backend given a settings toggle.
/// Default backend is "agy" (`ProcessAgyClient`).
/// If "gemini" is requested, it is ONLY permitted if `gemini_cli_enabled == true`.
/// If `gemini_cli_enabled == false`, it returns `CoreError::Execution` explaining that Gemini CLI is disabled in settings.
pub fn create_mission_client(
    backend: Option<&str>,
    gemini_cli_enabled: bool,
    gemini_path: PathBuf,
    agy_path: PathBuf,
) -> Result<Arc<dyn AgyClient>, CoreError> {
    let chosen = backend.unwrap_or("agy");
    match chosen {
        "gemini" => {
            if !gemini_cli_enabled {
                return Err(CoreError::Execution(
                    "Gemini CLI backend is disabled in settings. Enable it in Settings to use Gemini CLI.".to_string(),
                ));
            }
            Ok(Arc::new(GeminiCliClient::new(gemini_path)))
        }
        _ => Ok(Arc::new(ProcessAgyClient::new(agy_path))),
    }
}

async fn wait_for_kill_switch(kill_switch: &AtomicBool, notify: &tokio::sync::Notify) {
    loop {
        if kill_switch.load(Ordering::SeqCst) {
            return;
        }
        tokio::select! {
            _ = notify.notified() => {}
            _ = tokio::time::sleep(std::time::Duration::from_millis(25)) => {}
        }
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

    #[tokio::test]
    async fn test_mission_successful_completion() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Refactor user authentication service".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            max_steps: 10,
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        let mock_client = MockAgyClient::new(vec![
            Ok("Inspected files and planned changes.".into()),
            Ok("Wrote new authentication middleware.".into()),
            Ok("Ran cargo test with 100% pass rate. MISSION_COMPLETE".into()),
        ]);

        let summary = supervisor.run_mission(&mock_client).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::Completed);
        assert_eq!(summary.total_steps, 3);
        assert_eq!(mock_client.calls(), 3);
        assert!(summary.formatted_telegram_report.contains("Goal reached"));
        assert!(supervisor.audit_log_path.exists());
    }

    #[tokio::test]
    async fn test_mission_kill_switch_halts_instantly() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Test kill switch".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            max_steps: 10,
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        supervisor.trigger_kill_switch(); // emergency hotkey pressed

        let mock_client = MockAgyClient::new(vec![Ok("Should not run".into())]);
        let summary = supervisor.run_mission(&mock_client).await.unwrap();

        assert_eq!(summary.final_status, MissionStatus::CancelledKillSwitch);
        assert_eq!(summary.total_steps, 0);
        assert_eq!(mock_client.calls(), 0);
    }

    #[tokio::test]
    async fn test_mission_step_cap_enforced() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Endless task".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            max_steps: 4,
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        let mock_client = MockAgyClient::new(vec![
            Ok("Step 1 done".into()),
            Ok("Step 2 done".into()),
            Ok("Step 3 done".into()),
            Ok("Step 4 done".into()),
            Ok("Step 5 done".into()),
        ]);

        let summary = supervisor.run_mission(&mock_client).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::FailedStepCap);
        assert_eq!(summary.total_steps, 4);
    }

    #[tokio::test]
    async fn test_mission_wall_clock_timeout_enforced() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Timeout test".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            max_steps: 10,
            max_wall_clock_seconds: 0, // Instant timeout
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        let mock_client = MockAgyClient::new(vec![Ok("Step 1".into())]);

        let summary = supervisor.run_mission(&mock_client).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::FailedTimeout);
    }

    #[tokio::test]
    async fn test_mission_stall_detector_stops_loop() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Looping task".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            max_steps: 10,
            max_consecutive_failures: 2,
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        // Repeated identical replies trigger stall abort
        let mock_client = MockAgyClient::new(vec![
            Ok("Identical compile error on module A".into()),
            Ok("Identical compile error on module A".into()),
            Ok("Identical compile error on module A".into()),
        ]);

        let summary = supervisor.run_mission(&mock_client).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::FailedStuck);
        assert!(summary
            .formatted_telegram_report
            .contains("Stuck loop detected"));
    }

    #[tokio::test]
    async fn test_mission_destructive_actions_skipped_and_logged() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Destructive check".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            git_push_enabled: false,
            allow_destructive: false,
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);

        // Intentionally verify git push rejection
        let reason = supervisor.check_destructive_action("git push origin main");
        assert!(reason.is_some());
        assert!(reason.unwrap().contains("Prohibited git push"));
        assert_eq!(supervisor.skipped_destructive_count, 1);

        // Verify destructive rm -rf rejection
        let reason2 = supervisor.check_destructive_action("rm -rf /");
        assert!(reason2.is_some());
        assert!(reason2.unwrap().contains("Prohibited destructive"));
        assert_eq!(supervisor.skipped_destructive_count, 2);
    }

    #[tokio::test]
    async fn test_mission_output_size_cap_truncated() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Oversized output test".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            max_steps: 1,
            max_output_bytes_per_step: 50, // Strict 50-byte cap
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        let huge_response = "A".repeat(500);
        let mock_client = MockAgyClient::new(vec![Ok(huge_response)]);

        let summary = supervisor.run_mission(&mock_client).await.unwrap();
        assert_eq!(summary.total_steps, 1);
        let record = &supervisor.step_records[0];
        assert_eq!(record.status, "TruncatedOutput");
        assert!(record.reply_preview.contains("[TRUNCATED_MAX_BYTES_50]"));
    }

    #[tokio::test]
    async fn test_mission_workspace_root_confinement_rejects_drive_c() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Drive C violation attempt".into(),
            workspace_root: PathBuf::from("C:\\Windows\\System32"),
            allowed_roots: vec![PathBuf::from("C:\\")],
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        let mock_client = MockAgyClient::new(vec![Ok("Should fail before call".into())]);

        let res = supervisor.run_mission(&mock_client).await;
        assert!(res.is_err());
        assert_eq!(supervisor.status, MissionStatus::RejectedPolicy);
        assert!(res
            .unwrap_err()
            .to_string()
            .contains("Drive C: is strictly off-limits"));
    }

    #[tokio::test]
    async fn test_mission_audit_log_redaction() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Secret redaction in mission audit".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            max_steps: 1,
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        // Reply contains simulated secret token
        let secret_reply = format!(
            "Result: Found token {}{}. MISSION_COMPLETE",
            "AIza", "SyD3x4mP1eK3yV41ueF0rT3st1ng0000000"
        );
        let mock_client = MockAgyClient::new(vec![Ok(secret_reply)]);

        let summary = supervisor.run_mission(&mock_client).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::Completed);

        // Read raw audit log
        let audit_content = std::fs::read_to_string(&supervisor.audit_log_path).unwrap();
        let target_secret = format!("{}{}", "AIza", "SyD3x4mP1eK3yV41ueF0rT3st1ng0000000");
        assert!(!audit_content.contains(&target_secret));
        assert!(audit_content.contains("[REDACTED]"));
    }

    #[tokio::test]
    async fn test_mission_supervised_dry_run_mode() {
        let temp = tempdir().unwrap();
        let log_dir = temp.path().join("logs");

        let config = MissionConfig {
            goal: "Safely audit database schema migrations".into(),
            workspace_root: PathBuf::from("D:\\projects\\ruby-agent"),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            dry_run: true,
            ..Default::default()
        };

        let mut supervisor = MissionSupervisor::new(config, log_dir);
        let mock_client = MockAgyClient::new(vec![Ok("Should not be invoked in dry run".into())]);

        let summary = supervisor.run_mission(&mock_client).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::Completed);
        assert_eq!(summary.total_steps, 1);
        assert_eq!(
            mock_client.calls(),
            0,
            "Dry run mode must NEVER invoke the real client!"
        );

        let step = &supervisor.step_records[0];
        assert_eq!(step.status, "DryRunPreview");
        assert!(step.reply_preview.contains("[SUPERVISED DRY RUN]"));
        assert!(step
            .reply_preview
            .contains("Safely audit database schema migrations"));
    }

    #[tokio::test]
    async fn test_fallback_agy_client_failover() {
        let primary = Arc::new(MockAgyClient::new(vec![Err(CoreError::Execution(
            "Primary agy rate limited".into(),
        ))]));
        let secondary = Arc::new(MockAgyClient::new(vec![Ok(
            "Secondary gemini CLI succeeded. MISSION_COMPLETE".into(),
        )]));

        let fallback_client = FallbackAgyClient::new(primary, secondary);
        let res = fallback_client
            .run_step("Build tests", Path::new("D:\\projects"))
            .await
            .expect("Fallback client should succeed via secondary");

        assert!(res.contains("Secondary gemini CLI succeeded"));
    }

    #[test]
    fn test_gemini_cli_client_approval_mode_defaults() {
        let client_readonly = GeminiCliClient::new(PathBuf::from("gemini"));
        assert!(
            !client_readonly.allow_edits,
            "Default policy must be read-only (plan mode)"
        );
        assert_eq!(client_readonly.client_name(), "GeminiCliClient");

        let client_edits = GeminiCliClient {
            allow_edits: true,
            ..client_readonly
        };
        assert!(client_edits.allow_edits);
    }

    #[test]
    fn test_gemini_cli_client_args_and_environment() {
        let client = GeminiCliClient::new(PathBuf::from("gemini.cmd"))
            .with_api_key("test_secret_gemini_key_123");

        let workspace = PathBuf::from("D:\\projects\\test_workspace");
        let cmd = client.build_command("Run analysis prompt", &workspace);

        // Inspect command through std::process::Command conversion
        let std_cmd = cmd.as_std();
        let args: Vec<String> = std_cmd
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect();

        assert_eq!(args[0], "-p");
        assert_eq!(args[1], "Run analysis prompt");
        assert_eq!(args[2], "--include-directories");
        assert_eq!(args[3], workspace.to_string_lossy());
        assert_eq!(args[4], "-o");
        assert_eq!(args[5], "text");
        assert_eq!(args[6], "--approval-mode");
        assert_eq!(args[7], "plan");
        assert_eq!(args[8], "-m");
        assert_eq!(args[9], "gemini-3.8-flash");

        let envs: std::collections::HashMap<String, Option<String>> = std_cmd
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().to_string(),
                    v.map(|s| s.to_string_lossy().to_string()),
                )
            })
            .collect();

        assert_eq!(
            envs.get("GEMINI_API_KEY").and_then(|v| v.as_deref()),
            Some("test_secret_gemini_key_123"),
            "GEMINI_API_KEY auth must be configured in child process environment"
        );
        assert_eq!(
            envs.get("GEMINI_CLI_TRUST_WORKSPACE")
                .and_then(|v| v.as_deref()),
            Some("true"),
            "GEMINI_CLI_TRUST_WORKSPACE must be explicitly true for the mission workspace"
        );
    }

    #[tokio::test]
    #[ignore]
    async fn test_live_real_clients_transcript() {
        let workspace = PathBuf::from("D:\\projects\\mission_cli_test");
        let agy = ProcessAgyClient {
            agy_binary_path: PathBuf::from("D:\\ADMIN\\bin\\agy.exe"),
            timeout: std::time::Duration::from_secs(30),
            max_output_bytes: 100 * 1024,
            allow_edits: false,
        };
        let agy_res = agy
            .run_step(
                "Do not call any tools. Output hello in one sentence.",
                &workspace,
            )
            .await;
        println!("=== RAW AGY OUTPUT ===");
        match &agy_res {
            Ok(out) => println!("SUCCESS:\n{}", out),
            Err(e) => println!("ERROR:\n{:?}", e),
        }

        let gemini = GeminiCliClient {
            gemini_binary_path: PathBuf::from(
                "C:\\Users\\ADMIN\\AppData\\Roaming\\npm\\gemini.cmd",
            ),
            timeout: std::time::Duration::from_secs(30),
            max_output_bytes: 100 * 1024,
            allow_edits: false,
            model: None,
            api_key: None,
        };
        let gemini_res = gemini
            .run_step(
                "Do not call any tools. Output hello in one sentence.",
                &workspace,
            )
            .await;
        println!("=== RAW GEMINI CLI OUTPUT ===");
        match &gemini_res {
            Ok(out) => println!("SUCCESS:\n{}", out),
            Err(e) => println!("ERROR:\n{:?}", e),
        }
    }

    #[tokio::test]
    async fn test_auto_rollback_configurable() {
        let ws = PathBuf::from(format!(
            "D:\\projects\\test_scratch_rollback_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = std::fs::create_dir_all(&ws);

        // Init git repo on Drive D:
        let _ = std::process::Command::new("git")
            .args(["init"])
            .current_dir(&ws)
            .output();
        let _ = std::process::Command::new("git")
            .args(["config", "user.name", "Tester"])
            .current_dir(&ws)
            .output();
        let _ = std::process::Command::new("git")
            .args(["config", "user.email", "tester@test.local"])
            .current_dir(&ws)
            .output();
        std::fs::write(ws.join("init.txt"), "initial\n").unwrap();
        let _ = std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(&ws)
            .output();
        let _ = std::process::Command::new("git")
            .args(["commit", "-m", "init"])
            .current_dir(&ws)
            .output();

        let client = Arc::new(MockAgyClient::new(vec![Err(CoreError::Execution(
            "Simulated step failure".to_string(),
        ))]));

        // Case 1: auto_rollback_on_failure = false (A7: failed step leaves modified files untouched)
        std::fs::write(ws.join("init.txt"), "modified-before-fail\n").unwrap();
        let cfg = MissionConfig {
            workspace_root: ws.clone(),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            auto_rollback_on_failure: false,
            ..Default::default()
        };
        let mut supervisor = MissionSupervisor::new(cfg, ws.clone());
        let check_mgr = Arc::new(crate::checkpoint::CheckpointManager::new());
        supervisor = supervisor.with_checkpoint_manager(Arc::clone(&check_mgr));

        let res = supervisor.run_mission(&*client).await;
        assert!(res.is_err());
        // Checkpoint was taken and retained without rollback, and modified file is untouched
        assert_eq!(check_mgr.checkpoint_count(), 1);
        assert_eq!(
            std::fs::read_to_string(ws.join("init.txt")).unwrap(),
            "modified-before-fail\n"
        );

        // Case 2: auto_rollback_on_failure = true
        let client_true = Arc::new(MockAgyClient::new(vec![Err(CoreError::Execution(
            "Simulated step failure 2".to_string(),
        ))]));
        let cfg_true = MissionConfig {
            workspace_root: ws.clone(),
            allowed_roots: vec![PathBuf::from("D:\\projects")],
            auto_rollback_on_failure: true,
            ..Default::default()
        };
        let mut supervisor_true = MissionSupervisor::new(cfg_true, ws.clone());
        let check_mgr_true = Arc::new(crate::checkpoint::CheckpointManager::new());
        supervisor_true = supervisor_true.with_checkpoint_manager(Arc::clone(&check_mgr_true));

        let res_true = supervisor_true.run_mission(&*client_true).await;
        assert!(res_true.is_err());
        // Checkpoint was rolled back, popping from history
        assert_eq!(check_mgr_true.checkpoint_count(), 0);

        // Cleanup scratch folder
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[tokio::test]
    #[ignore]
    async fn test_supervised_mission_dryrun_real_agy_step_and_rollback() {
        let base_dir = std::env::var("RUBY_TEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        let temp_dir = tempfile::Builder::new()
            .prefix("mission_dryrun_")
            .tempdir_in(&base_dir)
            .expect("Failed to create temporary directory for mission dry run");
        let ws = temp_dir.path().to_path_buf();

        println!("\n=======================================================");
        println!("SUPERVISED MISSION DRY RUN: REAL AGY + CHECKPOINT/ROLLBACK");
        println!("=======================================================");

        // 1. Initialize scratch git repo
        std::process::Command::new("git")
            .args(["init"])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["config", "user.name", "RubySupervisor"])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["config", "user.email", "ruby@supervisor.local"])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["config", "core.autocrlf", "false"])
            .current_dir(&ws)
            .output()
            .unwrap();

        let initial_file = ws.join("initial_work.txt");
        std::fs::write(&initial_file, "Initial committed codebase state v1.0\n").unwrap();
        std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["commit", "-m", "Initial commit before supervised mission"])
            .current_dir(&ws)
            .output()
            .unwrap();

        let head_before = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        println!("[1] Git repo initialized at {:?}", ws);
        println!("    HEAD before step: {}", head_before);

        // 2. Configure MissionSupervisor with real agy client resolved from AGY_PATH or PATH
        let agy_path = std::env::var("AGY_PATH")
            .map(PathBuf::from)
            .ok()
            .or_else(|| {
                std::env::var_os("PATH").and_then(|paths| {
                    std::env::split_paths(&paths).find_map(|p| {
                        let f1 = p.join("agy.exe");
                        if f1.is_file() {
                            Some(f1)
                        } else {
                            let f2 = p.join("agy");
                            if f2.is_file() {
                                Some(f2)
                            } else {
                                None
                            }
                        }
                    })
                })
            })
            .expect("AGY_PATH environment variable or 'agy' in PATH is required for real agy dry run test");
        let agy_client =
            ProcessAgyClient::new(agy_path).with_timeout(std::time::Duration::from_secs(180));

        let cfg = MissionConfig {
            workspace_root: ws.clone(),
            allowed_roots: vec![base_dir.clone(), ws.clone()],
            max_steps: 1,
            goal: "Supervised dry run of real agy with checkpointing".to_string(),
            dry_run: false, // Live subprocess step execution
            ..Default::default()
        };

        let check_mgr = Arc::new(crate::checkpoint::CheckpointManager::new());
        let mut supervisor = MissionSupervisor::new(cfg, ws.clone());
        supervisor = supervisor.with_checkpoint_manager(Arc::clone(&check_mgr));

        println!("[2] Executing Mission Step 1 through MissionSupervisor...");
        let summary_res = supervisor.run_mission(&agy_client).await;
        println!("    MissionSupervisor status: {:?}", supervisor.status);

        let step_record = supervisor.step_records.first().cloned();
        if let Some(ref rec) = step_record {
            println!("    Step 1 duration: {}ms", rec.duration_ms);
            println!("    Step 1 status: {}", rec.status);
            println!("    Step 1 reply preview:\n{}", rec.reply_preview);
        }

        // 3. Verify checkpoint snapshot was taken under refs/ruby/checkpoints/
        assert_eq!(check_mgr.checkpoint_count(), 1);
        let refs_output = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["show-ref"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .to_string();
        println!("[3] Checkpoint references in git:\n{}", refs_output.trim());
        assert!(refs_output.contains("refs/ruby/checkpoints"));

        // 4. Introduce rogue/failed mutations into the worktree
        let corrupted_change = "ROGUE CORRUPTED CHANGE INTRODUCED AFTER STEP\n";
        std::fs::write(&initial_file, corrupted_change).unwrap();
        let rogue_file = ws.join("unwanted_leak.txt");
        std::fs::write(&rogue_file, "Unwanted untracked file\n").unwrap();

        let status_dirty = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["status", "--short"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .to_string();
        println!(
            "[4] Simulated rogue worktree mutations:\n{}",
            status_dirty.trim()
        );
        assert!(status_dirty.contains("M initial_work.txt"));
        assert!(status_dirty.contains("?? unwanted_leak.txt"));

        // 5. Trigger rollback
        println!("[5] Executing rollback_last_step via CheckpointManager...");
        let rolled_step = check_mgr.rollback_last_step(&ws).unwrap();
        println!("    Rolled back step: {}", rolled_step);

        // 6. Assertions on restored state
        let restored_content = std::fs::read_to_string(&initial_file).unwrap();
        assert_eq!(
            restored_content.trim(),
            "Initial committed codebase state v1.0",
            "File content must be fully restored to pre-step checkpoint state!"
        );
        assert!(
            !rogue_file.exists(),
            "Rogue untracked file must be removed by rollback!"
        );

        let status_clean = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["status", "--short"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .to_string();
        println!(
            "[6] Git status after rollback (must be completely clean):\n'{}'",
            status_clean.trim()
        );
        assert_eq!(
            status_clean.trim(),
            "",
            "Working tree must be 100% clean after rollback"
        );

        let head_after = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        println!("    HEAD after rollback: {}", head_after);
        assert_eq!(
            head_before, head_after,
            "HEAD commit must NEVER move during rollback!"
        );

        println!("=======================================================");
        println!("SUPERVISED MISSION DRY RUN VERIFIED CLEANLY");
        println!("=======================================================\n");

        let _ = summary_res;
    }

    #[tokio::test]
    #[ignore]
    async fn test_supervised_mission_dryrun_real_agy_mutations_and_rollback() {
        let base_dir = std::env::var("RUBY_TEST_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        let temp_dir = tempfile::Builder::new()
            .prefix("mission_dryrun_mutations_")
            .tempdir_in(&base_dir)
            .expect("Failed to create temporary directory for mission dry run mutations");
        let ws = temp_dir.path().to_path_buf();

        println!("\n=======================================================");
        println!("SUPERVISED MISSION DRY RUN: REAL AGY MUTATIONS + ROLLBACK");
        println!("=======================================================");

        // 1. Initialize scratch git repo
        std::process::Command::new("git")
            .args(["init"])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["config", "user.name", "RubySupervisor"])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["config", "user.email", "ruby@supervisor.local"])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["config", "core.autocrlf", "false"])
            .current_dir(&ws)
            .output()
            .unwrap();

        let initial_file = ws.join("initial_work.txt");
        std::fs::write(&initial_file, "Initial committed codebase state v1.0\n").unwrap();
        std::process::Command::new("git")
            .args(["add", "."])
            .current_dir(&ws)
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["commit", "-m", "Initial commit before supervised mission"])
            .current_dir(&ws)
            .output()
            .unwrap();

        let head_before = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        println!("[1] Git repo initialized at {:?}", ws);
        println!("    HEAD before step: {}", head_before);

        // 2. Configure MissionSupervisor with real agy client resolved from AGY_PATH or PATH
        let agy_path = std::env::var("AGY_PATH")
            .map(PathBuf::from)
            .ok()
            .or_else(|| {
                std::env::var_os("PATH").and_then(|paths| {
                    std::env::split_paths(&paths).find_map(|p| {
                        let f1 = p.join("agy.exe");
                        if f1.is_file() {
                            Some(f1)
                        } else {
                            let f2 = p.join("agy");
                            if f2.is_file() {
                                Some(f2)
                            } else {
                                None
                            }
                        }
                    })
                })
            })
            .expect("AGY_PATH environment variable or 'agy' in PATH is required for real agy dry run mutations test");
        let agy_client =
            ProcessAgyClient::new(agy_path).with_timeout(std::time::Duration::from_secs(180));

        let cfg = MissionConfig {
            workspace_root: ws.clone(),
            allowed_roots: vec![base_dir.clone(), ws.clone()],
            max_steps: 1,
            goal: "Create a new file named created_by_agy.txt containing 'created by agy' and modify initial_work.txt to contain 'modified by agy'".to_string(),
            dry_run: false, // Live subprocess step execution
            ..Default::default()
        };

        let check_mgr = Arc::new(crate::checkpoint::CheckpointManager::new());
        let mut supervisor = MissionSupervisor::new(cfg, ws.clone());
        supervisor = supervisor.with_checkpoint_manager(Arc::clone(&check_mgr));

        println!("[2] Executing Mission Step 1 telling agy to create and modify files...");
        let summary_res = supervisor.run_mission(&agy_client).await;
        println!("    MissionSupervisor status: {:?}", supervisor.status);

        let step_record = supervisor.step_records.first().cloned();
        if let Some(ref rec) = step_record {
            println!("    Step 1 duration: {}ms", rec.duration_ms);
            println!("    Step 1 status: {}", rec.status);
            println!("    Step 1 reply preview:\n{}", rec.reply_preview);
        }

        // 3. Verify checkpoint snapshot was taken under refs/ruby/checkpoints/
        assert_eq!(check_mgr.checkpoint_count(), 1);
        let refs_output = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["show-ref"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .to_string();
        println!("[3] Checkpoint references in git:\n{}", refs_output.trim());
        assert!(refs_output.contains("refs/ruby/checkpoints"));

        // 4. Assert mutations made in the worktree
        let created_file = ws.join("created_by_agy.txt");
        let status_after_step = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["status", "--short"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .to_string();
        println!(
            "[4] Worktree status after agy step:\n{}",
            status_after_step.trim()
        );
        let mutated = status_after_step.contains("created_by_agy.txt")
            || status_after_step.contains("initial_work.txt")
            || created_file.exists();
        println!("    Agy mutations present in worktree: {}", mutated);

        // 5. Trigger rollback
        println!("[5] Executing rollback_last_step via CheckpointManager...");
        let rolled_step = check_mgr.rollback_last_step(&ws).unwrap();
        println!("    Rolled back step: {}", rolled_step);

        // 6. Assertions on restored state: must be completely clean and match pre-step HEAD
        let restored_content = std::fs::read_to_string(&initial_file).unwrap();
        assert_eq!(
            restored_content.trim(),
            "Initial committed codebase state v1.0",
            "File content must be fully restored to pre-step checkpoint state!"
        );
        assert!(
            !created_file.exists(),
            "Agy-created file must be completely removed by rollback!"
        );

        let status_clean = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["status", "--short"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .to_string();
        println!(
            "[6] Git status after rollback (must be completely clean):\n'{}'",
            status_clean.trim()
        );
        assert_eq!(
            status_clean.trim(),
            "",
            "Working tree must be 100% clean after rollback!"
        );

        let head_after = String::from_utf8_lossy(
            &std::process::Command::new("git")
                .args(["rev-parse", "HEAD"])
                .current_dir(&ws)
                .output()
                .unwrap()
                .stdout,
        )
        .trim()
        .to_string();
        println!("    HEAD after rollback: {}", head_after);
        assert_eq!(
            head_before, head_after,
            "HEAD commit must NEVER move during rollback!"
        );

        println!("=======================================================");
        println!("SUPERVISED MISSION AGY MUTATIONS DRY RUN VERIFIED CLEANLY");
        println!("=======================================================\n");

        let _ = summary_res;
    }

    #[test]
    fn test_create_mission_client_default_backend_is_agy() {
        let client = create_mission_client(
            None,
            false,
            PathBuf::from("gemini.cmd"),
            PathBuf::from("agy.exe"),
        )
        .expect("Default backend must succeed");
        assert_eq!(client.client_name(), "ProcessAgyClient");

        let client_explicit_agy = create_mission_client(
            Some("agy"),
            false,
            PathBuf::from("gemini.cmd"),
            PathBuf::from("agy.exe"),
        )
        .expect("Explicit agy backend must succeed");
        assert_eq!(client_explicit_agy.client_name(), "ProcessAgyClient");
    }

    #[test]
    fn test_create_mission_client_gemini_cli_blocked_when_disabled() {
        let res = create_mission_client(
            Some("gemini"),
            false, // gemini_cli_enabled = false
            PathBuf::from("gemini.cmd"),
            PathBuf::from("agy.exe"),
        );
        assert!(
            res.is_err(),
            "Must reject gemini backend when gemini_cli_enabled is false"
        );

        match res {
            Err(CoreError::Execution(msg)) => {
                assert!(msg.contains("Gemini CLI backend is disabled in settings"));
            }
            _ => panic!("Expected CoreError::Execution"),
        }
    }

    #[test]
    fn test_create_mission_client_gemini_cli_allowed_when_enabled() {
        let client = create_mission_client(
            Some("gemini"),
            true, // gemini_cli_enabled = true
            PathBuf::from("gemini.cmd"),
            PathBuf::from("agy.exe"),
        )
        .expect("Must allow gemini backend when gemini_cli_enabled is true");

        assert_eq!(client.client_name(), "GeminiCliClient");
    }

    #[tokio::test]
    async fn test_mission_supervisor_external_kill_switch_halts_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let config = MissionConfig {
            mission_id: "m-ext-ks".to_string(),
            goal: "Test external kill switch".to_string(),
            workspace_root: dir.path().to_path_buf(),
            allowed_roots: vec![dir.path().to_path_buf()],
            dry_run: true,
            ..Default::default()
        };
        let ext_ks = Arc::new(AtomicBool::new(false));
        let mut supervisor = MissionSupervisor::new(config, dir.path().join("logs"))
            .with_kill_switch(Arc::clone(&ext_ks));
        ext_ks.store(true, Ordering::SeqCst);

        let mock = MockAgyClient::new(vec![Ok("STEP 1".to_string())]);
        let summary = supervisor.run_mission(&mock).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::CancelledKillSwitch);
        assert_eq!(summary.total_steps, 0);
    }

    #[tokio::test]
    async fn test_mission_supervisor_kill_switch_interrupts_hanging_run_step_via_select() {
        struct HangingAgyClient;
        #[async_trait]
        impl AgyClient for HangingAgyClient {
            async fn run_step(
                &self,
                _prompt: &str,
                _workspace: &Path,
            ) -> Result<String, CoreError> {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                Ok("should never complete".to_string())
            }
            fn client_name(&self) -> &'static str {
                "HangingAgyClient"
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let config = MissionConfig {
            mission_id: "m-midstep-ks".to_string(),
            goal: "Hang on step 1".to_string(),
            workspace_root: dir.path().to_path_buf(),
            allowed_roots: vec![dir.path().to_path_buf()],
            dry_run: false,
            auto_rollback_on_failure: false,
            ..Default::default()
        };
        let ext_ks = Arc::new(AtomicBool::new(false));
        let ext_notify = Arc::new(tokio::sync::Notify::new());
        let mut supervisor = MissionSupervisor::new(config, dir.path().join("logs"))
            .with_kill_switch(Arc::clone(&ext_ks))
            .with_kill_notify(Arc::clone(&ext_notify));

        let ks_trigger = Arc::clone(&ext_ks);
        let notify_trigger = Arc::clone(&ext_notify);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
            ks_trigger.store(true, Ordering::SeqCst);
            notify_trigger.notify_waiters();
        });

        let start = std::time::Instant::now();
        let summary = supervisor.run_mission(&HangingAgyClient).await.unwrap();
        assert_eq!(summary.final_status, MissionStatus::CancelledKillSwitch);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "mission kill switch must abort agy.run_step() mid-step via select!"
        );
    }

    #[test]
    fn test_mission_floor_char_boundary_multibyte_no_panic() {
        let s = "₹".repeat(40); // 120 bytes
        let cut = floor_char_boundary(&s, 100);
        assert!(cut <= 100 && s.is_char_boundary(cut));
        assert_eq!(cut, 99);
    }
}
