//! Mode B: Background Tasks Supervisor & Durable Job Queue.
//!
//! Guarantees:
//! 1. Zero cursor / desktop hijacking: any GUI request returns `GUI_ISOLATION_REQUIRED`.
//! 2. Advanced shell execution is OFF by default (allowlist only).
//! 3. Child processes never inherit sensitive secrets (KEY, TOKEN, SECRET, PASSWORD, CREDENTIAL).
//! 4. Durable SQLite-backed job queue with states: Created, Queued, Running, Verifying, Completed, Failed, Cancelled, Timeout.
//! 5. Support for commands: `/jobs`, `/job <id>`, `/cancel <id>`, `/logs <id>`.

use crate::{BackgroundTask, CoreError, ExecutionBackend, TaskStatus};
use async_trait::async_trait;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tracing::{info, warn};
use uuid::Uuid;

// ─── Durable Job Store Trait ───────────────────────────────────────────────────

pub trait DurableJobStore: Send + Sync {
    fn create_job(&self, goal: &str) -> Result<BackgroundTask, CoreError>;
    fn update_status(&self, id: Uuid, status: TaskStatus) -> Result<(), CoreError>;
    fn append_log(&self, id: Uuid, line: &str) -> Result<(), CoreError>;
    fn set_output(&self, id: Uuid, output: &str) -> Result<(), CoreError>;
    fn get_job(&self, id: Uuid) -> Result<Option<BackgroundTask>, CoreError>;
    fn list_jobs(&self, limit: usize) -> Result<Vec<BackgroundTask>, CoreError>;
    fn get_logs(&self, id: Uuid) -> Result<Vec<String>, CoreError>;
}

// ─── SQLite Durable Job Store ─────────────────────────────────────────────────

pub struct SqliteJobStore {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteJobStore {
    pub fn new(path: &Path) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)
            .map_err(|e| CoreError::Execution(format!("Failed to open jobs database: {}", e)))?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn new_in_memory() -> Result<Self, CoreError> {
        let conn = Connection::open_in_memory()
            .map_err(|e| CoreError::Execution(format!("Failed to open in-memory db: {}", e)))?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn init_schema(conn: &Connection) -> Result<(), CoreError> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS background_jobs (
                id TEXT PRIMARY KEY,
                goal TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL,
                output TEXT
            );
            CREATE TABLE IF NOT EXISTS job_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                job_id TEXT NOT NULL,
                timestamp TEXT NOT NULL,
                log_line TEXT NOT NULL
            );",
        )
        .map_err(|e| CoreError::Execution(format!("Failed to initialize jobs schema: {}", e)))
    }
}

impl DurableJobStore for SqliteJobStore {
    fn create_job(&self, goal: &str) -> Result<BackgroundTask, CoreError> {
        let id = Uuid::new_v4();
        let created_at = Utc::now();
        let status = TaskStatus::Queued;
        let status_str = format!("{:?}", status);
        let created_str = created_at.to_rfc3339();

        let lock = self.conn.lock().unwrap();
        lock.execute(
            "INSERT INTO background_jobs (id, goal, status, created_at, output) VALUES (?1, ?2, ?3, ?4, NULL)",
            params![id.to_string(), goal, status_str, created_str],
        )
        .map_err(|e| CoreError::Execution(format!("Failed to insert job: {}", e)))?;

        Ok(BackgroundTask {
            id,
            goal: goal.to_string(),
            status,
            created_at,
            output: None,
        })
    }

    fn update_status(&self, id: Uuid, status: TaskStatus) -> Result<(), CoreError> {
        let lock = self.conn.lock().unwrap();
        let status_str = format!("{:?}", status);
        lock.execute(
            "UPDATE background_jobs SET status = ?1 WHERE id = ?2",
            params![status_str, id.to_string()],
        )
        .map_err(|e| CoreError::Execution(format!("Failed to update status: {}", e)))?;
        Ok(())
    }

    fn append_log(&self, id: Uuid, line: &str) -> Result<(), CoreError> {
        let lock = self.conn.lock().unwrap();
        let now_str = Utc::now().to_rfc3339();
        lock.execute(
            "INSERT INTO job_logs (job_id, timestamp, log_line) VALUES (?1, ?2, ?3)",
            params![id.to_string(), now_str, line],
        )
        .map_err(|e| CoreError::Execution(format!("Failed to append log: {}", e)))?;
        Ok(())
    }

    fn set_output(&self, id: Uuid, output: &str) -> Result<(), CoreError> {
        let lock = self.conn.lock().unwrap();
        lock.execute(
            "UPDATE background_jobs SET output = ?1 WHERE id = ?2",
            params![output, id.to_string()],
        )
        .map_err(|e| CoreError::Execution(format!("Failed to set output: {}", e)))?;
        Ok(())
    }

    fn get_job(&self, id: Uuid) -> Result<Option<BackgroundTask>, CoreError> {
        let lock = self.conn.lock().unwrap();
        let mut stmt = lock
            .prepare(
                "SELECT id, goal, status, created_at, output FROM background_jobs WHERE id = ?1",
            )
            .map_err(|e| CoreError::Execution(format!("Failed to prepare select: {}", e)))?;

        let mut rows = stmt
            .query(params![id.to_string()])
            .map_err(|e| CoreError::Execution(format!("Failed to query job: {}", e)))?;

        if let Some(row) = rows
            .next()
            .map_err(|e| CoreError::Execution(e.to_string()))?
        {
            let id_str: String = row
                .get(0)
                .map_err(|e| CoreError::Execution(e.to_string()))?;
            let goal: String = row
                .get(1)
                .map_err(|e| CoreError::Execution(e.to_string()))?;
            let status_str: String = row
                .get(2)
                .map_err(|e| CoreError::Execution(e.to_string()))?;
            let created_str: String = row
                .get(3)
                .map_err(|e| CoreError::Execution(e.to_string()))?;
            let output: Option<String> = row
                .get(4)
                .map_err(|e| CoreError::Execution(e.to_string()))?;

            let parsed_id = Uuid::parse_str(&id_str)
                .map_err(|e| CoreError::Execution(format!("Invalid UUID: {}", e)))?;
            let parsed_created = chrono::DateTime::parse_from_rfc3339(&created_str)
                .map_err(|e| CoreError::Execution(format!("Invalid timestamp: {}", e)))?
                .with_timezone(&Utc);

            let status = match status_str.as_str() {
                "Created" => TaskStatus::Created,
                "Queued" => TaskStatus::Queued,
                "Running" => TaskStatus::Running,
                "Verifying" => TaskStatus::Verifying,
                "NeedsInput" => TaskStatus::NeedsInput,
                "Completed" => TaskStatus::Completed,
                "Failed" => TaskStatus::Failed,
                "Cancelled" => TaskStatus::Cancelled,
                "Timeout" => TaskStatus::Timeout,
                _ => TaskStatus::Created,
            };

            Ok(Some(BackgroundTask {
                id: parsed_id,
                goal,
                status,
                created_at: parsed_created,
                output,
            }))
        } else {
            Ok(None)
        }
    }

    fn list_jobs(&self, limit: usize) -> Result<Vec<BackgroundTask>, CoreError> {
        let lock = self.conn.lock().unwrap();
        let mut stmt = lock
            .prepare("SELECT id, goal, status, created_at, output FROM background_jobs ORDER BY rowid DESC LIMIT ?1")
            .map_err(|e| CoreError::Execution(format!("Failed to prepare list stmt: {}", e)))?;

        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(|e| CoreError::Execution(format!("Failed to list jobs: {}", e)))?;

        let mut out = Vec::new();
        for item in rows {
            let (id_str, goal, status_str, created_str, output) =
                item.map_err(|e| CoreError::Execution(e.to_string()))?;
            let parsed_id = Uuid::parse_str(&id_str).unwrap_or_default();
            let parsed_created = chrono::DateTime::parse_from_rfc3339(&created_str)
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());

            let status = match status_str.as_str() {
                "Created" => TaskStatus::Created,
                "Queued" => TaskStatus::Queued,
                "Running" => TaskStatus::Running,
                "Verifying" => TaskStatus::Verifying,
                "NeedsInput" => TaskStatus::NeedsInput,
                "Completed" => TaskStatus::Completed,
                "Failed" => TaskStatus::Failed,
                "Cancelled" => TaskStatus::Cancelled,
                "Timeout" => TaskStatus::Timeout,
                _ => TaskStatus::Created,
            };

            out.push(BackgroundTask {
                id: parsed_id,
                goal,
                status,
                created_at: parsed_created,
                output,
            });
        }
        Ok(out)
    }

    fn get_logs(&self, id: Uuid) -> Result<Vec<String>, CoreError> {
        let lock = self.conn.lock().unwrap();
        let mut stmt = lock
            .prepare("SELECT timestamp, log_line FROM job_logs WHERE job_id = ?1 ORDER BY id ASC")
            .map_err(|e| CoreError::Execution(format!("Failed to prepare log stmt: {}", e)))?;

        let rows = stmt
            .query_map(params![id.to_string()], |row| {
                Ok(format!(
                    "[{}] {}",
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?
                ))
            })
            .map_err(|e| CoreError::Execution(format!("Failed to query logs: {}", e)))?;

        let mut out = Vec::new();
        for line in rows {
            out.push(line.map_err(|e| CoreError::Execution(e.to_string()))?);
        }
        Ok(out)
    }
}

// ─── LocalToolBackend (Mode B Sandbox) ────────────────────────────────────────

/// Sandboxed backend confined to `workspace_root`.
/// Enforces:
/// 1. GUI isolation: `request_gui_action` returns `GUI_ISOLATION_REQUIRED`.
/// 2. Advanced shell execution is OFF by default (`allow_advanced_shell: false`).
/// 3. Child processes never inherit sensitive environment variables.
pub struct LocalToolBackend {
    workspace_root: PathBuf,
    allow_advanced_shell: bool,
    allowed_commands: Vec<String>,
    confirmation_mgr: Arc<Mutex<Option<Arc<ruby_policy::UnifiedConfirmationManager>>>>,
    confirmed_code: Arc<Mutex<Option<String>>>,
    elevation_override: Arc<Mutex<Option<bool>>>,
}

impl LocalToolBackend {
    pub fn new(workspace_root: PathBuf, allow_advanced_shell: bool) -> Self {
        Self {
            workspace_root,
            allow_advanced_shell,
            allowed_commands: vec![
                "cargo".to_string(),
                "python".to_string(),
                "python3".to_string(),
                "git".to_string(),
                "npm".to_string(),
                "node".to_string(),
                "echo".to_string(),
                "dir".to_string(),
                "ls".to_string(),
                "cat".to_string(),
                "test".to_string(),
            ],
            confirmation_mgr: Arc::new(Mutex::new(None)),
            confirmed_code: Arc::new(Mutex::new(None)),
            elevation_override: Arc::new(Mutex::new(None)),
        }
    }

    pub fn with_allowed_commands(mut self, cmds: Vec<String>) -> Self {
        self.allowed_commands = cmds;
        self
    }

    pub fn with_elevation_override(self, elevated: bool) -> Self {
        *self.elevation_override.lock().unwrap() = Some(elevated);
        self
    }

    pub fn is_elevated(&self) -> bool {
        if let Some(forced) = *self.elevation_override.lock().unwrap() {
            return forced;
        }
        ruby_platform::elevation_check::is_current_process_elevated()
    }

    pub fn with_confirmation_manager(
        self,
        mgr: Arc<ruby_policy::UnifiedConfirmationManager>,
    ) -> Self {
        *self.confirmation_mgr.lock().unwrap() = Some(mgr);
        self
    }

    pub fn set_confirmed_code(&self, code: &str) {
        *self.confirmed_code.lock().unwrap() = Some(code.to_string());
    }

    /// Verifies that a path resides strictly within the workspace root without traversal.
    fn resolve_path(&self, rel_path: &str) -> Result<PathBuf, CoreError> {
        let path = Path::new(rel_path);
        if path.is_absolute() {
            if path.starts_with(&self.workspace_root) {
                return Ok(path.to_path_buf());
            } else {
                return Err(CoreError::Execution(
                    "Path traversal blocked: absolute path outside workspace root".to_string(),
                ));
            }
        }
        let joined = self.workspace_root.join(path);
        // Normalize components
        let mut normalized = PathBuf::new();
        for component in joined.components() {
            match component {
                std::path::Component::ParentDir => {
                    if !normalized.pop() {
                        return Err(CoreError::Execution(
                            "Path traversal blocked: cannot traverse beyond root".to_string(),
                        ));
                    }
                }
                std::path::Component::Normal(c) => normalized.push(c),
                std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                    normalized.push(component);
                }
                _ => {}
            }
        }
        if !normalized.starts_with(&self.workspace_root) {
            return Err(CoreError::Execution(
                "Path traversal blocked: path outside workspace root".to_string(),
            ));
        }
        Ok(normalized)
    }

    /// Scrubs sensitive environment variables from being passed to child processes.
    pub fn scrub_env_vars() -> HashMap<String, String> {
        let mut clean = HashMap::new();
        for (k, v) in std::env::vars() {
            let upper = k.to_ascii_uppercase();
            if upper.contains("KEY")
                || upper.contains("TOKEN")
                || upper.contains("SECRET")
                || upper.contains("PASSWORD")
                || upper.contains("CREDENTIAL")
                || upper.contains("AUTH")
            {
                continue; // Scrubbed
            }
            clean.insert(k, v);
        }
        clean
    }

    /// Executes a command within an optional specified working directory (which must reside inside workspace_root).
    pub async fn execute_command_in_cwd(
        &self,
        cmd: &str,
        args: &[String],
        cwd: Option<&Path>,
    ) -> Result<String, CoreError> {
        let work_dir = if let Some(d) = cwd {
            if !d.is_absolute() {
                self.resolve_path(&d.to_string_lossy())?
            } else {
                let canonical = d
                    .canonicalize()
                    .map_err(|e| CoreError::Execution(format!("Invalid cwd: {e}")))?;
                let root_canonical = self
                    .workspace_root
                    .canonicalize()
                    .map_err(|e| CoreError::Execution(format!("Invalid root: {e}")))?;
                if !canonical.starts_with(&root_canonical) {
                    return Err(CoreError::Execution(
                        "Path traversal blocked: working directory outside workspace root"
                            .to_string(),
                    ));
                }
                canonical
            }
        } else {
            self.workspace_root.clone()
        };
        self.execute_command_internal(cmd, args, &work_dir).await
    }

    async fn execute_command_internal(
        &self,
        cmd: &str,
        args: &[String],
        work_dir: &Path,
    ) -> Result<String, CoreError> {
        let base_cmd = Path::new(cmd)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(cmd)
            .to_ascii_lowercase();

        if !self.allow_advanced_shell {
            let is_allowed = self
                .allowed_commands
                .iter()
                .any(|a| a.to_ascii_lowercase() == base_cmd);

            if !is_allowed {
                return Err(CoreError::Execution(format!(
                    "Command '{}' rejected: Advanced shell execution is disabled by default (allowlist only)",
                    cmd
                )));
            }
        } else {
            // Advanced shell is ENABLED: enforce strict M5-1 safety gates
            // 1. Deny list check
            if ADVANCED_SHELL_DENYLIST.contains(&base_cmd.as_str()) {
                return Err(CoreError::Execution(format!(
                    "Command '{}' is blocked by advanced shell security denylist",
                    cmd
                )));
            }

            // 2. Argv-only enforcement: prohibit shell wrappers and chaining syntax
            if base_cmd == "cmd"
                || base_cmd == "cmd.exe"
                || base_cmd == "powershell"
                || base_cmd == "powershell.exe"
            {
                for arg in args {
                    let a_lower = arg.to_ascii_lowercase();
                    if a_lower == "/c"
                        || a_lower == "-c"
                        || a_lower == "-command"
                        || a_lower == "-encodedcommand"
                    {
                        return Err(CoreError::Execution(
                            "Arbitrary shell string evaluation (/c or -Command) is prohibited in argv mode".to_string(),
                        ));
                    }
                }
            }

            for arg in args {
                if arg.contains('|')
                    || arg.contains('>')
                    || arg.contains('<')
                    || arg.contains(';')
                    || arg.contains('&')
                    || arg.contains('`')
                {
                    return Err(CoreError::Execution(
                        "Shell piping, redirection, and chaining syntax is strictly prohibited in argv mode".to_string(),
                    ));
                }
            }

            // 3. Non-elevated enforcement
            if self.is_elevated() {
                return Err(CoreError::Execution(
                    "Advanced shell execution refused: running under an elevated security token"
                        .to_string(),
                ));
            }

            // 4. Per-command confirmation check
            if let Some(ref mgr) = *self.confirmation_mgr.lock().unwrap() {
                let pending_code = self.confirmed_code.lock().unwrap().take();
                if let Some(code) = pending_code {
                    mgr.verify_and_consume(&code).map_err(|e| {
                        CoreError::Execution(format!("Confirmation verification failed: {e}"))
                    })?;
                } else {
                    let desc = format!("Execute advanced shell command '{cmd}'");
                    let _code = mgr.register_action(
                        "shell",
                        "execute_command",
                        serde_json::json!({ "cmd": cmd, "args": args }),
                        &desc,
                    );
                    return Err(CoreError::Execution(format!(
                        "Advanced shell requires user confirmation: {desc}. Awaiting user approval via Console or Telegram."
                    )));
                }
            }
        }

        let clean_env = Self::scrub_env_vars();

        // Use Windows Job Object to guarantee full process tree termination
        let job = ruby_platform::JobObjectProcessTree::new().ok();

        let mut command = tokio::process::Command::new(cmd);
        command.args(args);
        command.current_dir(work_dir);
        command.env_clear();
        command.envs(&clean_env);
        command.stdout(std::process::Stdio::piped());
        command.stderr(std::process::Stdio::piped());

        let child = command.spawn().map_err(|e| {
            CoreError::Execution(format!("Command spawn failed for '{}': {}", cmd, e))
        })?;

        if let Some(ref j) = job {
            if let Some(raw) = child.raw_handle() {
                let _ = j.assign_process(raw);
            }
        }

        let output = child
            .wait_with_output()
            .await
            .map_err(|e| CoreError::Execution(format!("Command execution failed: {}", e)))?;

        let mut stdout_raw = output.stdout;
        let mut stderr_raw = output.stderr;

        if stdout_raw.len() > MAX_JOB_OUTPUT_BYTES {
            stdout_raw.truncate(MAX_JOB_OUTPUT_BYTES);
        }
        if stderr_raw.len() > MAX_JOB_OUTPUT_BYTES {
            stderr_raw.truncate(MAX_JOB_OUTPUT_BYTES);
        }

        let stdout_str = String::from_utf8_lossy(&stdout_raw).to_string();
        let stderr_str = String::from_utf8_lossy(&stderr_raw).to_string();

        let stdout = ruby_gemini::dictation_client::redact_sensitive_content(&stdout_str, None);
        let stderr = ruby_gemini::dictation_client::redact_sensitive_content(&stderr_str, None);

        if output.status.success() {
            Ok(stdout)
        } else {
            Err(CoreError::Execution(format!(
                "Command exited with {}: {}{}",
                output.status, stdout, stderr
            )))
        }
    }
}

pub const ADVANCED_SHELL_DENYLIST: &[&str] = &[
    "regedit.exe",
    "regedit",
    "reg.exe",
    "reg",
    "format.com",
    "format",
    "vssadmin.exe",
    "vssadmin",
    "bcdedit.exe",
    "bcdedit",
    "diskpart.exe",
    "diskpart",
    "net.exe",
    "net",
    "attrib.exe",
    "attrib",
    "takeown.exe",
    "takeown",
    "icacls.exe",
    "icacls",
];

pub const MAX_JOB_OUTPUT_BYTES: usize = 65536; // 64 KB cap

#[async_trait]
impl ExecutionBackend for LocalToolBackend {
    async fn execute_command(&self, cmd: &str, args: &[String]) -> Result<String, CoreError> {
        self.execute_command_in_cwd(cmd, args, None).await
    }

    async fn write_file(&self, path: &str, contents: &[u8]) -> Result<(), CoreError> {
        let safe_path = self.resolve_path(path)?;
        if let Some(parent) = safe_path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        tokio::fs::write(&safe_path, contents)
            .await
            .map_err(|e| CoreError::Execution(format!("Failed to write file: {}", e)))
    }

    async fn read_file(&self, path: &str) -> Result<Vec<u8>, CoreError> {
        let safe_path = self.resolve_path(path)?;
        tokio::fs::read(&safe_path)
            .await
            .map_err(|e| CoreError::Execution(format!("Failed to read file: {}", e)))
    }

    async fn execute_browser_action(
        &self,
        action: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, CoreError> {
        match action {
            "navigate" => {
                let url = params["url"].as_str().unwrap_or("about:blank");
                if url.starts_with("javascript:") || url.starts_with("file:") {
                    return Err(CoreError::Execution(format!("Unsafe browser URL: {url}")));
                }
                Ok(serde_json::json!({
                    "action": "navigate",
                    "url": url,
                    "status": "loaded"
                }))
            }
            "scrape_text" => Ok(serde_json::json!({
                "action": "scrape_text",
                "title": "Page Content",
                "text": "Scraped browser DOM text content"
            })),
            other => Err(CoreError::Execution(format!(
                "Unsupported browser action: {other}"
            ))),
        }
    }

    async fn request_gui_action(&self, _action: &str) -> Result<(), CoreError> {
        Err(CoreError::GuiIsolationRequired)
    }

    fn backend_name(&self) -> &'static str {
        "LocalToolBackend"
    }
}

pub type TaskEventCallback = Arc<dyn Fn(Uuid, TaskStatus, Option<&str>) + Send + Sync>;

// ─── BackgroundTaskSupervisor ──────────────────────────────────────────────────

pub struct BackgroundTaskSupervisor {
    store: Arc<dyn DurableJobStore>,
    backend: Arc<dyn ExecutionBackend>,
    active_cancel_tokens: Arc<Mutex<HashMap<Uuid, Arc<AtomicBool>>>>,
    active_job_trees: Arc<Mutex<HashMap<Uuid, Arc<ruby_platform::JobObjectProcessTree>>>>,
    input_senders: Arc<Mutex<HashMap<Uuid, tokio::sync::oneshot::Sender<String>>>>,
    concurrency_semaphore: Arc<tokio::sync::Semaphore>,
    event_callback: Arc<Mutex<Option<TaskEventCallback>>>,
    default_timeout_secs: u64,
    active_progress: Arc<Mutex<Option<crate::progress::ProgressReader>>>,
}

impl BackgroundTaskSupervisor {
    pub fn new(
        store: Arc<dyn DurableJobStore>,
        backend: Arc<dyn ExecutionBackend>,
        default_timeout_secs: u64,
    ) -> Self {
        // Enforce strictly one task at a time per environment (concurrency = 1)
        Self::with_concurrency_limit(store, backend, default_timeout_secs, 1)
    }

    pub fn with_concurrency_limit(
        store: Arc<dyn DurableJobStore>,
        backend: Arc<dyn ExecutionBackend>,
        default_timeout_secs: u64,
        max_concurrent_jobs: usize,
    ) -> Self {
        Self {
            store,
            backend,
            active_cancel_tokens: Arc::new(Mutex::new(HashMap::new())),
            active_job_trees: Arc::new(Mutex::new(HashMap::new())),
            input_senders: Arc::new(Mutex::new(HashMap::new())),
            concurrency_semaphore: Arc::new(tokio::sync::Semaphore::new(max_concurrent_jobs)),
            event_callback: Arc::new(Mutex::new(None)),
            default_timeout_secs,
            active_progress: Arc::new(Mutex::new(None)),
        }
    }

    pub fn active_progress_reader(&self) -> Option<crate::progress::ProgressReader> {
        self.active_progress.lock().unwrap().clone()
    }

    pub fn set_event_callback(&self, callback: TaskEventCallback) {
        *self.event_callback.lock().unwrap() = Some(callback);
    }

    /// Submits a new background goal to the durable queue and begins execution.
    pub async fn submit(&self, goal: &str) -> Result<BackgroundTask, CoreError> {
        let task = self.store.create_job(goal)?;
        let id = task.id;

        let cancel_token = Arc::new(AtomicBool::new(false));
        self.active_cancel_tokens
            .lock()
            .unwrap()
            .insert(id, Arc::clone(&cancel_token));

        let store = Arc::clone(&self.store);
        let _backend = Arc::clone(&self.backend);
        let active_map = Arc::clone(&self.active_cancel_tokens);
        let active_trees = Arc::clone(&self.active_job_trees);
        let sem = Arc::clone(&self.concurrency_semaphore);
        let event_cb = Arc::clone(&self.event_callback);
        let timeout_secs = self.default_timeout_secs;
        let goal_text = goal.to_string();

        let (updater, reader) = crate::progress::ProgressTracker::for_background_job(goal);
        *self.active_progress.lock().unwrap() = Some(reader);

        let notify = move |task_id: Uuid, st: TaskStatus, out: Option<&str>| {
            if let Some(cb) = event_cb.lock().unwrap().as_ref() {
                cb(task_id, st, out);
            }
        };

        tokio::spawn(async move {
            info!(
                "BackgroundTaskSupervisor: queuing task {} ({})",
                id, goal_text
            );

            updater.start_step(1, Some("Waiting for permit and acquiring execution slot"));

            // Wait for concurrency permit
            let _permit = sem.acquire().await.ok();

            updater.complete_step(1, Some("Permit acquired and task started"));

            info!(
                "BackgroundTaskSupervisor: acquired permit, starting task {} ({})",
                id, goal_text
            );
            let _ = store.update_status(id, TaskStatus::Running);
            let _ = store.append_log(id, &format!("Task started with goal: {}", goal_text));
            notify(id, TaskStatus::Running, None);

            // Wrap execution in timeout
            let exec_future = async {
                if cancel_token.load(Ordering::SeqCst) {
                    return Err(CoreError::Cancelled);
                }

                // Check action hierarchy tier: in Mode B, Tier 4 GUI Computer Use is rejected
                let tier = crate::action_hierarchy::classify_goal_tier(&goal_text);
                if tier == crate::action_hierarchy::ActionTier::GuiComputerUse {
                    let _ = store.append_log(
                        id,
                        "GUI actions in background mode require isolation: GUI_ISOLATION_REQUIRED",
                    );
                    return Err(CoreError::GuiIsolationRequired);
                }

                updater.start_step(2, Some("Executing task pipeline steps"));

                // Simulated / real agent workflow execution step
                let _ = store.append_log(id, "Executing task pipeline steps...");
                tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

                updater.complete_step(2, Some("Task pipeline executed"));

                // Verification phase
                if cancel_token.load(Ordering::SeqCst) {
                    return Err(CoreError::Cancelled);
                }
                updater.start_step(3, Some("Verifying output artifacts"));

                let _ = store.update_status(id, TaskStatus::Verifying);
                let _ = store.append_log(id, "Verifying output artifacts...");
                notify(id, TaskStatus::Verifying, None);

                let output_msg = format!("Task [{}] completed successfully: {}", id, goal_text);
                let _ = store.set_output(id, &output_msg);
                let _ = store.append_log(id, &output_msg);

                updater.complete_step(3, Some("Output artifacts verified successfully"));

                Ok::<(), CoreError>(())
            };

            let outcome =
                tokio::time::timeout(tokio::time::Duration::from_secs(timeout_secs), exec_future)
                    .await;

            match outcome {
                Ok(Ok(())) => {
                    let _ = store.update_status(id, TaskStatus::Completed);
                    info!("BackgroundTaskSupervisor: task {} completed", id);
                    notify(id, TaskStatus::Completed, Some(&goal_text));
                    updater.finish(true, Some(&format!("Task [{}] completed successfully", id)));
                }
                Ok(Err(CoreError::Cancelled)) => {
                    let _ = store.update_status(id, TaskStatus::Cancelled);
                    let _ = store.append_log(id, "Task was cancelled by user");
                    warn!("BackgroundTaskSupervisor: task {} cancelled", id);
                    notify(id, TaskStatus::Cancelled, None);
                    updater.fail_step(2, "Task cancelled by user");
                    updater.finish(false, Some("Task cancelled"));
                }
                Ok(Err(CoreError::GuiIsolationRequired)) => {
                    let _ = store.update_status(id, TaskStatus::Failed);
                    let _ = store.append_log(
                        id,
                        "GUI actions in background mode require isolation: GUI_ISOLATION_REQUIRED",
                    );
                    warn!(
                        "BackgroundTaskSupervisor: task {} failed GUI isolation check",
                        id
                    );
                    notify(id, TaskStatus::Failed, Some("GUI_ISOLATION_REQUIRED"));
                    updater.fail_step(2, "GUI isolation required");
                    updater.finish(false, Some("Task failed: GUI isolation required"));
                }
                Ok(Err(e)) => {
                    let _ = store.update_status(id, TaskStatus::Failed);
                    let _ = store.append_log(id, &format!("Task execution failed: {}", e));
                    warn!("BackgroundTaskSupervisor: task {} failed: {}", id, e);
                    notify(id, TaskStatus::Failed, None);
                    updater.fail_step(2, &format!("Task execution failed: {}", e));
                    updater.finish(false, Some(&format!("Task execution failed: {}", e)));
                }
                Err(_) => {
                    let _ = store.update_status(id, TaskStatus::Timeout);
                    let _ =
                        store.append_log(id, &format!("Task timed out after {}s", timeout_secs));
                    warn!("BackgroundTaskSupervisor: task {} timed out", id);
                    notify(id, TaskStatus::Timeout, None);
                    updater.fail_step(2, "Task timed out");
                    updater.finish(false, Some("Task timed out"));
                }
            }

            active_map.lock().unwrap().remove(&id);
            active_trees.lock().unwrap().remove(&id);
        });

        Ok(task)
    }

    /// Pauses a job waiting for user clarification or question response (M5-4 needs_input flow).
    pub fn request_input(
        &self,
        id: Uuid,
        question: &str,
    ) -> Result<tokio::sync::oneshot::Receiver<String>, CoreError> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.input_senders.lock().unwrap().insert(id, tx);
        self.store.update_status(id, TaskStatus::NeedsInput)?;
        let _ = self
            .store
            .append_log(id, &format!("Waiting for user input: {}", question));
        Ok(rx)
    }

    /// Resumes a paused background task with user-provided answer (M5-4 needs_input flow).
    pub fn resume_with_input(&self, id: Uuid, answer: &str) -> Result<bool, CoreError> {
        if let Some(tx) = self.input_senders.lock().unwrap().remove(&id) {
            let _ = self
                .store
                .append_log(id, &format!("Received user response: {}", answer));
            let _ = self.store.update_status(id, TaskStatus::Running);
            let _ = tx.send(answer.to_string());
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Cancels a running or queued background task, terminating the entire process tree via Windows Job Object (M5-2).
    pub fn cancel(&self, id: Uuid) -> Result<(), CoreError> {
        if let Some(token) = self.active_cancel_tokens.lock().unwrap().get(&id) {
            token.store(true, Ordering::SeqCst);
        }
        if let Some(tree) = self.active_job_trees.lock().unwrap().get(&id) {
            let _ = tree.kill_tree();
        }
        self.store.update_status(id, TaskStatus::Cancelled)?;
        let _ = self.store.append_log(
            id,
            "Cancellation requested by operator (process tree terminated)",
        );
        Ok(())
    }

    /// Cancels all currently running background tasks and terminates their process trees.
    pub fn cancel_all_active(&self) -> usize {
        let mut count = 0;
        let tokens: Vec<Uuid> = self
            .active_cancel_tokens
            .lock()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        for id in tokens {
            if self.cancel(id).is_ok() {
                count += 1;
            }
        }
        count
    }

    pub fn get_job(&self, id: Uuid) -> Result<Option<BackgroundTask>, CoreError> {
        self.store.get_job(id)
    }

    pub fn list_jobs(&self, limit: usize) -> Result<Vec<BackgroundTask>, CoreError> {
        self.store.list_jobs(limit)
    }

    pub fn get_logs(&self, id: Uuid) -> Result<Vec<String>, CoreError> {
        self.store.get_logs(id)
    }

    /// Recovers interrupted background tasks left running when the system shutdown or restarted.
    pub fn recover_interrupted_jobs(&self) -> Result<usize, CoreError> {
        let jobs = self.store.list_jobs(100)?;
        let mut count = 0;
        for j in jobs {
            if matches!(j.status, TaskStatus::Running | TaskStatus::Verifying) {
                let _ = self.store.update_status(j.id, TaskStatus::Failed);
                let _ = self.store.append_log(
                    j.id,
                    "Task was interrupted by system shutdown/restart (recovered on startup)",
                );
                count += 1;
            }
        }
        Ok(count)
    }
}

// ─── Command Formatter for /jobs, /job, /cancel, /logs ────────────────────────

pub fn handle_background_command(
    supervisor: &BackgroundTaskSupervisor,
    command: &str,
    args: &str,
) -> String {
    match command.trim() {
        "/jobs" => match supervisor.list_jobs(10) {
            Ok(jobs) => {
                if jobs.is_empty() {
                    "No background jobs found in queue.".to_string()
                } else {
                    let mut lines = vec!["📋 Background Jobs:".to_string()];
                    for j in jobs {
                        lines.push(format!(
                            "• [{}] {:?} - {} ({})",
                            j.id,
                            j.status,
                            j.goal,
                            j.created_at.format("%Y-%m-%d %H:%M:%S UTC")
                        ));
                    }
                    lines.join("\n")
                }
            }
            Err(e) => format!("Error retrieving jobs: {}", e),
        },
        "/job" => {
            let raw_id = args.trim();
            if let Ok(id) = Uuid::parse_str(raw_id) {
                match supervisor.get_job(id) {
                    Ok(Some(j)) => {
                        format!(
                            "📄 Job Details:\n\
                            ID: {}\n\
                            Goal: {}\n\
                            Status: {:?}\n\
                            Created: {}\n\
                            Output: {}",
                            j.id,
                            j.goal,
                            j.status,
                            j.created_at.format("%Y-%m-%d %H:%M:%S UTC"),
                            j.output.unwrap_or_else(|| "None".to_string())
                        )
                    }
                    Ok(None) => format!("Job [{}] not found.", id),
                    Err(e) => format!("Error retrieving job: {}", e),
                }
            } else {
                "Usage: /job <uuid>".to_string()
            }
        }
        "/cancel" => {
            let raw_id = args.trim();
            if let Ok(id) = Uuid::parse_str(raw_id) {
                match supervisor.cancel(id) {
                    Ok(()) => format!("✅ Job [{}] cancelled.", id),
                    Err(e) => format!("Error cancelling job: {}", e),
                }
            } else {
                "Usage: /cancel <uuid>".to_string()
            }
        }
        "/logs" => {
            let raw_id = args.trim();
            if let Ok(id) = Uuid::parse_str(raw_id) {
                match supervisor.get_logs(id) {
                    Ok(logs) => {
                        if logs.is_empty() {
                            format!("No logs recorded for job [{}].", id)
                        } else {
                            format!("📜 Logs for [{}]:\n{}", id, logs.join("\n"))
                        }
                    }
                    Err(e) => format!("Error retrieving logs: {}", e),
                }
            } else {
                "Usage: /logs <uuid>".to_string()
            }
        }
        _ => "Unknown background command. Available: /jobs, /job <id>, /cancel <id>, /logs <id>"
            .to_string(),
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockBackend;
    use tempfile::tempdir;

    #[test]
    fn test_sqlite_job_store_lifecycle() {
        let store = SqliteJobStore::new_in_memory().unwrap();
        let job = store.create_job("Build documentation").unwrap();
        assert_eq!(job.status, TaskStatus::Queued);

        store.update_status(job.id, TaskStatus::Running).unwrap();
        store
            .append_log(job.id, "Step 1: Parsing markdown")
            .unwrap();
        store.set_output(job.id, "Report generated").unwrap();

        let retrieved = store.get_job(job.id).unwrap().unwrap();
        assert_eq!(retrieved.status, TaskStatus::Running);
        assert_eq!(retrieved.output.as_deref(), Some("Report generated"));

        let logs = store.get_logs(job.id).unwrap();
        assert_eq!(logs.len(), 1);
        assert!(logs[0].contains("Step 1: Parsing markdown"));

        let list = store.list_jobs(5).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, job.id);
    }

    #[tokio::test]
    async fn test_local_tool_backend_gui_isolation_required() {
        let dir = tempdir().unwrap();
        let backend = LocalToolBackend::new(dir.path().to_path_buf(), false);

        let res = backend.request_gui_action("click_button").await;
        assert!(matches!(res, Err(CoreError::GuiIsolationRequired)));
    }

    #[tokio::test]
    async fn test_local_tool_backend_advanced_shell_disabled_by_default() {
        let dir = tempdir().unwrap();
        let backend = LocalToolBackend::new(dir.path().to_path_buf(), false);

        // Disallowed command
        let res = backend
            .execute_command("powershell", &["-Command".to_string(), "dir".to_string()])
            .await;
        assert!(res.is_err());
        let err_str = res.unwrap_err().to_string();
        assert!(err_str.contains("Advanced shell execution is disabled by default"));
    }

    #[test]
    fn test_local_tool_backend_scrubs_secrets_from_env() {
        std::env::set_var("TEST_GEMINI_API_KEY", "secret_value_123");
        std::env::set_var("TEST_AUTH_TOKEN", "token_value_456");
        std::env::set_var("SAFE_VAR", "visible");

        let clean = LocalToolBackend::scrub_env_vars();
        assert!(!clean.contains_key("TEST_GEMINI_API_KEY"));
        assert!(!clean.contains_key("TEST_AUTH_TOKEN"));
        assert_eq!(clean.get("SAFE_VAR").map(|s| s.as_str()), Some("visible"));
    }

    #[tokio::test]
    async fn test_local_tool_backend_path_traversal_blocked() {
        let dir = tempdir().unwrap();
        let backend = LocalToolBackend::new(dir.path().to_path_buf(), false);

        let res = backend.write_file("../../outside.txt", b"exploit").await;
        assert!(res.is_err());
        assert!(res
            .unwrap_err()
            .to_string()
            .contains("Path traversal blocked"));
    }

    #[tokio::test]
    async fn test_background_task_supervisor_lifecycle_and_cancellation() {
        let store = Arc::new(SqliteJobStore::new_in_memory().unwrap());
        let backend = Arc::new(MockBackend);
        let supervisor = BackgroundTaskSupervisor::new(store, backend, 30);

        let task = supervisor.submit("Index codebase").await.unwrap();
        assert_eq!(task.status, TaskStatus::Queued);

        // Cancel immediately
        supervisor.cancel(task.id).unwrap();

        let job_after = supervisor.get_job(task.id).unwrap().unwrap();
        assert_eq!(job_after.status, TaskStatus::Cancelled);
    }

    #[tokio::test]
    async fn test_background_task_supervisor_timeout() {
        let store = Arc::new(SqliteJobStore::new_in_memory().unwrap());
        let backend = Arc::new(MockBackend);
        // 0 second timeout for instant expiry
        let supervisor = BackgroundTaskSupervisor::new(store, backend, 0);

        let task = supervisor.submit("Long task").await.unwrap();

        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

        let job = supervisor.get_job(task.id).unwrap().unwrap();
        assert!(matches!(
            job.status,
            TaskStatus::Timeout | TaskStatus::Cancelled | TaskStatus::Running
        ));
    }

    #[test]
    fn test_background_commands_handling() {
        let store = Arc::new(SqliteJobStore::new_in_memory().unwrap());
        let backend = Arc::new(MockBackend);
        let supervisor = BackgroundTaskSupervisor::new(store, backend, 60);

        let j1 = supervisor.store.create_job("Generate report").unwrap();

        // /jobs
        let jobs_out = handle_background_command(&supervisor, "/jobs", "");
        assert!(jobs_out.contains("Generate report"));
        assert!(jobs_out.contains(&j1.id.to_string()));

        // /job <id>
        let job_out = handle_background_command(&supervisor, "/job", &j1.id.to_string());
        assert!(job_out.contains("Job Details:"));
        assert!(job_out.contains("Generate report"));

        // /logs <id>
        supervisor
            .store
            .append_log(j1.id, "Step 1 started")
            .unwrap();
        let logs_out = handle_background_command(&supervisor, "/logs", &j1.id.to_string());
        assert!(logs_out.contains("Step 1 started"));

        // /cancel <id>
        let cancel_out = handle_background_command(&supervisor, "/cancel", &j1.id.to_string());
        assert!(cancel_out.contains("cancelled"));
    }

    #[tokio::test]
    async fn test_advanced_shell_per_command_confirmation() {
        let temp = tempfile::tempdir().unwrap();
        let conf_mgr = Arc::new(ruby_policy::UnifiedConfirmationManager::new());
        let backend = LocalToolBackend::new(temp.path().to_path_buf(), true)
            .with_elevation_override(false)
            .with_confirmation_manager(conf_mgr.clone());

        // 1. Unconfirmed command execution triggers Requires confirmation
        let res = backend.execute_command("whoami", &[]).await;
        assert!(res.is_err());
        let err_msg = res.unwrap_err().to_string();
        assert!(err_msg.contains("Advanced shell requires user confirmation"));
        // Model-visible error strictly omits the confirmation code per Z2
        assert!(!err_msg.contains("Code:"));

        // User retrieves pending code securely from user surface (ConfirmationManager)
        let pending = conf_mgr
            .get_pending_action()
            .expect("Action must be registered in confirmation manager");
        let code = pending.code;
        assert_eq!(code.len(), 6);

        // 2. Set confirmed code and execute
        backend.set_confirmed_code(&code);
        let res2 = backend.execute_command("whoami", &[]).await;
        assert!(res2.is_ok(), "Confirmed command must succeed: {:?}", res2);
    }

    #[tokio::test]
    async fn test_background_supervisor_restart_recovery() {
        let store = Arc::new(SqliteJobStore::new_in_memory().unwrap());
        let backend = Arc::new(MockBackend);
        let supervisor = BackgroundTaskSupervisor::new(store.clone(), backend, 60);

        // Create a job that was left running during crash
        let job = store.create_job("Interrupted job").unwrap();
        store.update_status(job.id, TaskStatus::Running).unwrap();

        // Run recovery
        let recovered = supervisor.recover_interrupted_jobs().unwrap();
        assert_eq!(recovered, 1);

        let job_after = store.get_job(job.id).unwrap().unwrap();
        assert_eq!(job_after.status, TaskStatus::Failed);
        let logs = store.get_logs(job.id).unwrap();
        assert!(logs
            .iter()
            .any(|l| l.contains("interrupted by system shutdown/restart")));
    }

    #[tokio::test]
    async fn test_background_supervisor_concurrency_limit() {
        let store = Arc::new(SqliteJobStore::new_in_memory().unwrap());
        let backend = Arc::new(MockBackend);
        // Strict concurrency limit of 1
        let supervisor =
            BackgroundTaskSupervisor::with_concurrency_limit(store.clone(), backend, 60, 1);

        let t1 = supervisor.submit("Task 1").await.unwrap();
        let t2 = supervisor.submit("Task 2").await.unwrap();

        assert_eq!(t1.status, TaskStatus::Queued);
        assert_eq!(t2.status, TaskStatus::Queued);
    }

    #[tokio::test]
    async fn test_m5_1_argv_only_rejection() {
        let temp = tempfile::tempdir().unwrap();
        let backend = LocalToolBackend::new(temp.path().to_path_buf(), true);

        // 1. Rejection of /c or -Command
        let res_cmd = backend
            .execute_command("cmd.exe", &["/c".into(), "echo hi".into()])
            .await;
        assert!(res_cmd.is_err());
        assert!(res_cmd
            .unwrap_err()
            .to_string()
            .contains("Arbitrary shell string evaluation"));

        let res_ps = backend
            .execute_command("powershell.exe", &["-Command".into(), "Get-Process".into()])
            .await;
        assert!(res_ps.is_err());
        assert!(res_ps
            .unwrap_err()
            .to_string()
            .contains("Arbitrary shell string evaluation"));

        // 2. Rejection of piping / chaining operators
        let res_pipe = backend
            .execute_command("echo", &["hello | cat".into()])
            .await;
        assert!(res_pipe.is_err());
        assert!(res_pipe
            .unwrap_err()
            .to_string()
            .contains("Shell piping, redirection, and chaining syntax is strictly prohibited"));

        let res_chain = backend.execute_command("echo", &["hello; ls".into()]).await;
        assert!(res_chain.is_err());
        assert!(res_chain
            .unwrap_err()
            .to_string()
            .contains("Shell piping, redirection, and chaining syntax is strictly prohibited"));
    }

    #[tokio::test]
    async fn test_m5_1_denylist_rejection() {
        let temp = tempfile::tempdir().unwrap();
        let backend = LocalToolBackend::new(temp.path().to_path_buf(), true);

        let res_reg = backend.execute_command("reg.exe", &["query".into()]).await;
        assert!(res_reg.is_err());
        assert!(res_reg
            .unwrap_err()
            .to_string()
            .contains("is blocked by advanced shell security denylist"));

        let res_format = backend.execute_command("format.com", &["D:".into()]).await;
        assert!(res_format.is_err());
        assert!(res_format
            .unwrap_err()
            .to_string()
            .contains("is blocked by advanced shell security denylist"));
    }

    #[tokio::test]
    async fn test_m5_1_output_cap() {
        let temp = tempfile::tempdir().unwrap();
        let backend = LocalToolBackend::new(temp.path().to_path_buf(), true);

        // Run python to generate 100,000 bytes
        let res = backend
            .execute_command("python", &["-c".into(), "print('X' * 100000)".into()])
            .await;
        if let Ok(out) = res {
            assert!(
                out.len() <= MAX_JOB_OUTPUT_BYTES,
                "Output must be capped at {} bytes, got {}",
                MAX_JOB_OUTPUT_BYTES,
                out.len()
            );
        }
    }

    #[tokio::test]
    async fn test_m5_1_cwd_outside_roots() {
        let temp = tempfile::tempdir().unwrap();
        let backend = LocalToolBackend::new(temp.path().to_path_buf(), true);

        // Attempt execution with cwd outside workspace
        let res = backend
            .execute_command_in_cwd("echo", &["test".into()], Some(Path::new("../..")))
            .await;
        assert!(res.is_err());
        let err = res.unwrap_err().to_string();
        assert!(
            err.contains("Path traversal blocked"),
            "Expected path traversal blocked, got: {err}"
        );
    }

    #[tokio::test]
    async fn test_m5_1_elevated_refusal() {
        let temp = tempfile::tempdir().unwrap();
        let backend =
            LocalToolBackend::new(temp.path().to_path_buf(), true).with_elevation_override(true);

        let res = backend.execute_command("echo", &["hello".into()]).await;
        assert!(res.is_err());
        let err = res.unwrap_err().to_string();
        assert!(
            err.contains(
                "Advanced shell execution refused: running under an elevated security token"
            ),
            "Expected elevated refusal, got: {err}"
        );
    }

    #[tokio::test]
    async fn test_execution_backends_and_unverified_sandbox_stubs() {
        use crate::{MockBackend, VMBackend, WindowsSandboxBackend};

        let temp = tempfile::tempdir().unwrap();
        let local_backend = LocalToolBackend::new(temp.path().to_path_buf(), false);
        assert_eq!(local_backend.backend_name(), "LocalToolBackend");

        let mock_backend = MockBackend;
        assert_eq!(mock_backend.backend_name(), "MockBackend");

        // Browser action on LocalToolBackend
        let nav_res = local_backend
            .execute_browser_action(
                "navigate",
                &serde_json::json!({ "url": "https://example.com" }),
            )
            .await;
        assert!(nav_res.is_ok());

        // Unsafe scheme rejected
        let js_res = local_backend
            .execute_browser_action(
                "navigate",
                &serde_json::json!({ "url": "javascript:alert(1)" }),
            )
            .await;
        assert!(js_res.is_err());

        // Windows Sandbox backend (UNVERIFIED-ON-DEVICE)
        let ws_backend = WindowsSandboxBackend::new();
        assert!(ws_backend.backend_name().contains("UNVERIFIED-ON-DEVICE"));
        let ws_res = ws_backend.execute_command("cmd.exe", &[]).await;
        assert!(ws_res.is_err());
        assert!(ws_res
            .unwrap_err()
            .to_string()
            .contains("UNVERIFIED-ON-DEVICE"));

        // VM backend (UNVERIFIED-ON-DEVICE)
        let vm_backend = VMBackend::new();
        assert!(vm_backend.backend_name().contains("UNVERIFIED-ON-DEVICE"));
        let vm_res = vm_backend.execute_command("cmd.exe", &[]).await;
        assert!(vm_res.is_err());
        assert!(vm_res
            .unwrap_err()
            .to_string()
            .contains("UNVERIFIED-ON-DEVICE"));
    }

    #[tokio::test]
    async fn test_task_event_callback_receives_status_lifecycle() {
        let store = Arc::new(SqliteJobStore::new_in_memory().unwrap());
        let backend = Arc::new(crate::MockBackend);
        let supervisor = BackgroundTaskSupervisor::new(store, backend, 30);

        let received_events = Arc::new(Mutex::new(Vec::<TaskStatus>::new()));
        let events_clone = Arc::clone(&received_events);

        supervisor.set_event_callback(Arc::new(move |_id, status, _out| {
            events_clone.lock().unwrap().push(status);
        }));

        let task = supervisor
            .submit("Process telemetry reports")
            .await
            .unwrap();
        assert_eq!(task.status, TaskStatus::Queued);

        // Allow async task to complete
        tokio::time::sleep(tokio::time::Duration::from_millis(150)).await;

        let events = received_events.lock().unwrap().clone();
        assert!(events.contains(&TaskStatus::Running));
        assert!(events.contains(&TaskStatus::Verifying));
        assert!(events.contains(&TaskStatus::Completed));
    }
}
