//! Mode A Live Computer Use Autonomous Agent Loop with safety boundaries,
//! kill switch integration, stuck detection, and hermetic mock execution.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{info, warn};

use super::action::ComputerAction;
use super::executor::{ComputerUseExecutor, ScreenCapture};
use super::uia::{Observation, UiaInspector};
use ruby_policy::computer_policy::{
    check_secret_typing, detect_consequential_intent, is_window_denylisted_with_custom,
};
use ruby_policy::ConfirmationBroker;

/// Helper to detect if active window belongs to a web browser.
pub fn is_browser_target(proc_name: &str, win_title: &str) -> bool {
    let lower_proc = proc_name.to_ascii_lowercase();
    let lower_title = win_title.to_ascii_lowercase();
    let browser_keywords = [
        "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "arc",
    ];
    for b in browser_keywords {
        if lower_proc.contains(b) || lower_title.contains(b) {
            return true;
        }
    }
    false
}

/// Abstract security and elevation inspector for the active desktop session.
#[async_trait]
pub trait PlatformSecurityInspector: Send + Sync {
    fn inspector_name(&self) -> &'static str {
        "PlatformSecurityInspector"
    }
    async fn is_session_locked(&self) -> bool;
    async fn is_foreground_elevated_or_secure_desktop(&self) -> bool;
    async fn check_type_guardrails(&self, is_browser: bool) -> Result<(), String>;
}

/// Mock Platform Security Inspector for offline and hermetic testing.
#[derive(Default, Clone)]
pub struct MockPlatformSecurityInspector {
    pub session_locked: bool,
    pub foreground_elevated: bool,
    pub password_field_detected: bool,
    pub unverifiable_browser_field: bool,
}

#[async_trait]
impl PlatformSecurityInspector for MockPlatformSecurityInspector {
    fn inspector_name(&self) -> &'static str {
        "MockPlatformSecurityInspector"
    }

    async fn is_session_locked(&self) -> bool {
        self.session_locked
    }

    async fn is_foreground_elevated_or_secure_desktop(&self) -> bool {
        self.foreground_elevated
    }

    async fn check_type_guardrails(&self, is_browser: bool) -> Result<(), String> {
        if self.password_field_detected {
            return Err("Focused control is a password field; typing aborted".into());
        }
        if is_browser && self.unverifiable_browser_field {
            return Err("Unverifiable browser input field: failing closed".into());
        }
        Ok(())
    }
}

/// Trait abstracting the OS input-desktop lock check so `WindowsPlatformSecurityInspector`
/// can be unit-tested with deterministic mock states.
pub trait InputDesktopProbe: Send + Sync {
    /// Returns `Ok(true)` if the active input desktop is unlocked (`"Default"`),
    /// `Ok(false)` if locked / on a secure desktop (e.g. `"Winlogon"` or access denied),
    /// or `Err(reason)` if the state cannot be determined (callers MUST fail closed).
    fn is_input_desktop_unlocked(&self) -> Result<bool, String>;
}

/// Native Windows implementation of `InputDesktopProbe` using `OpenInputDesktop`
/// and `GetUserObjectInformationW(UOI_NAME)`.
#[cfg(windows)]
#[derive(Default)]
pub struct WindowsInputDesktopProbe;

#[cfg(windows)]
impl InputDesktopProbe for WindowsInputDesktopProbe {
    fn is_input_desktop_unlocked(&self) -> Result<bool, String> {
        use std::ffi::c_void;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::StationsAndDesktops::{
            CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_ACCESS_FLAGS,
            DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, UOI_NAME,
        };

        unsafe {
            let hdesk = OpenInputDesktop(
                DESKTOP_CONTROL_FLAGS(0),
                false,
                DESKTOP_ACCESS_FLAGS(DESKTOP_READOBJECTS.0),
            )
            .map_err(|e| format!("OpenInputDesktop failed: {e}"))?;

            let mut buf = [0u16; 256];
            let mut needed: u32 = 0;
            let info_res = GetUserObjectInformationW(
                HANDLE(hdesk.0),
                UOI_NAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                (buf.len() * std::mem::size_of::<u16>()) as u32,
                Some(&mut needed),
            );
            let _ = CloseDesktop(hdesk);
            info_res.map_err(|e| format!("GetUserObjectInformationW(UOI_NAME) failed: {e}"))?;

            let nul_pos = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let name = String::from_utf16_lossy(&buf[..nul_pos]);
            Ok(name.eq_ignore_ascii_case("Default"))
        }
    }
}

/// Native Windows implementation of PlatformSecurityInspector.
#[cfg(windows)]
pub struct WindowsPlatformSecurityInspector {
    probe: Arc<dyn InputDesktopProbe>,
}

#[cfg(windows)]
impl Default for WindowsPlatformSecurityInspector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
impl WindowsPlatformSecurityInspector {
    pub fn new() -> Self {
        Self {
            probe: Arc::new(WindowsInputDesktopProbe),
        }
    }

    pub fn with_probe(probe: Arc<dyn InputDesktopProbe>) -> Self {
        Self { probe }
    }
}

#[cfg(windows)]
#[async_trait]
impl PlatformSecurityInspector for WindowsPlatformSecurityInspector {
    fn inspector_name(&self) -> &'static str {
        "WindowsPlatformSecurityInspector"
    }

    async fn is_session_locked(&self) -> bool {
        match self.probe.is_input_desktop_unlocked() {
            Ok(true) => false,
            Ok(false) => true,
            Err(err) => {
                warn!(
                    "Unable to determine input desktop lock state; failing closed as locked: {err}"
                );
                true
            }
        }
    }

    async fn is_foreground_elevated_or_secure_desktop(&self) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            ruby_platform::elevation_check::is_target_window_elevated(hwnd).unwrap_or(false)
                && !ruby_platform::elevation_check::is_current_process_elevated()
        }
    }

    async fn check_type_guardrails(&self, is_browser: bool) -> Result<(), String> {
        if is_browser {
            match ruby_platform::elevation_check::is_focused_element_password_uia() {
                Ok(true) => Err("Focused control is a password field; typing aborted".into()),
                Ok(false) => Ok(()),
                Err(e) => Err(format!(
                    "Unverifiable browser input field; failing closed: {e}"
                )),
            }
        } else {
            ruby_platform::elevation_check::check_password_guardrails()
                .map_err(|e| format!("Password guardrail triggered: {e}"))
        }
    }
}

/// Async and atomic kill switch cancellation token.
#[derive(Clone, Default)]
pub struct KillSwitchToken {
    cancelled: Arc<AtomicBool>,
    notify: Arc<tokio::sync::Notify>,
}

impl KillSwitchToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    pub fn reset(&self) {
        self.cancelled.store(false, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub async fn cancelled(&self) {
        if self.is_cancelled() {
            return;
        }
        self.notify.notified().await;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepRecord {
    pub step: usize,
    pub timestamp: DateTime<Utc>,
    pub action_type: String,
    pub coordinates: Option<(u32, u32)>,
    pub target_window_title: String,
    pub status: String,
    #[serde(default = "default_observation_mode")]
    pub observation_mode: String,
}

fn default_observation_mode() -> String {
    "Screenshot".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskStatus {
    Completed(Option<String>),
    Failed(String),
    Cancelled,
}

#[async_trait]
pub trait ComputerUseModelClient: Send + Sync {
    async fn propose_action(
        &self,
        goal: &str,
        step: usize,
        step_history: &[StepRecord],
        screen: &ScreenCapture,
    ) -> Result<ComputerAction, String>;

    /// Proposes the next action based on either structured UIA or screenshot observation.
    async fn propose_action_with_observation(
        &self,
        goal: &str,
        step: usize,
        step_history: &[StepRecord],
        observation: &Observation,
    ) -> Result<ComputerAction, String> {
        match observation {
            Observation::Screenshot(sc) => self.propose_action(goal, step, step_history, sc).await,
            Observation::Uia(_) => {
                let empty_screen = ScreenCapture {
                    width: 1920,
                    height: 1080,
                    jpeg_bytes: Vec::new(),
                };
                self.propose_action(goal, step, step_history, &empty_screen)
                    .await
            }
            Observation::Hybrid { screenshot, .. } => {
                self.propose_action(goal, step, step_history, screenshot)
                    .await
            }
        }
    }
}

pub struct ComputerUseAgentConfig {
    pub max_steps: usize,
    pub wall_clock_timeout: Duration,
    pub per_action_timeout: Duration,
    pub dry_run: bool,
    pub denylist: Vec<String>,
}

impl Default for ComputerUseAgentConfig {
    fn default() -> Self {
        Self {
            max_steps: 30,
            wall_clock_timeout: Duration::from_secs(300),
            per_action_timeout: Duration::from_secs(10),
            dry_run: false,
            denylist: Vec::new(),
        }
    }
}

pub struct ComputerUseAgentLoop {
    pub config: ComputerUseAgentConfig,
    pub executor: Arc<dyn ComputerUseExecutor>,
    pub model_client: Arc<dyn ComputerUseModelClient>,
    pub confirmation_broker: Option<Arc<dyn ConfirmationBroker>>,
    pub cancellation_token: KillSwitchToken,
    pub security_inspector: Arc<dyn PlatformSecurityInspector>,
    pub uia_inspector: Arc<dyn UiaInspector>,
    pub audit_log: Arc<std::sync::Mutex<Vec<StepRecord>>>,
    pub window_override: Arc<std::sync::Mutex<Option<(String, String)>>>,
    pub browser_safety_policy: Arc<ruby_policy::BrowserSafetyPolicy>,
}

impl ComputerUseAgentLoop {
    pub fn new(
        config: ComputerUseAgentConfig,
        executor: Arc<dyn ComputerUseExecutor>,
        model_client: Arc<dyn ComputerUseModelClient>,
        confirmation_broker: Option<Arc<dyn ConfirmationBroker>>,
        cancellation_token: KillSwitchToken,
    ) -> Self {
        #[cfg(windows)]
        let (security_inspector, uia_inspector): (
            Arc<dyn PlatformSecurityInspector>,
            Arc<dyn UiaInspector>,
        ) = (
            Arc::new(WindowsPlatformSecurityInspector::new()),
            Arc::new(super::uia::WindowsUiaInspector),
        );
        #[cfg(not(windows))]
        let (security_inspector, uia_inspector): (
            Arc<dyn PlatformSecurityInspector>,
            Arc<dyn UiaInspector>,
        ) = (
            Arc::new(MockPlatformSecurityInspector::default()),
            Arc::new(super::uia::MockUiaInspector::new()),
        );

        Self {
            config,
            executor,
            model_client,
            confirmation_broker,
            cancellation_token,
            security_inspector,
            uia_inspector,
            audit_log: Arc::new(std::sync::Mutex::new(Vec::new())),
            window_override: Arc::new(std::sync::Mutex::new(None)),
            browser_safety_policy: Arc::new(ruby_policy::BrowserSafetyPolicy::default()),
        }
    }

    pub fn with_browser_safety_policy(
        mut self,
        policy: Arc<ruby_policy::BrowserSafetyPolicy>,
    ) -> Self {
        self.browser_safety_policy = policy;
        self
    }

    #[cfg(windows)]
    pub fn with_windows_inspector(mut self) -> Self {
        self.security_inspector = Arc::new(WindowsPlatformSecurityInspector::new());
        self
    }

    pub fn with_security_inspector(
        mut self,
        inspector: Arc<dyn PlatformSecurityInspector>,
    ) -> Self {
        self.security_inspector = inspector;
        self
    }

    pub fn with_uia_inspector(mut self, inspector: Arc<dyn UiaInspector>) -> Self {
        self.uia_inspector = inspector;
        self
    }

    #[cfg(windows)]
    pub fn with_windows_uia(mut self) -> Self {
        self.uia_inspector = Arc::new(super::uia::WindowsUiaInspector);
        self
    }

    pub fn with_window_override(
        self,
        title: impl Into<String>,
        proc_name: impl Into<String>,
    ) -> Self {
        *self.window_override.lock().unwrap() = Some((title.into(), proc_name.into()));
        self
    }

    pub fn get_audit_log(&self) -> Vec<StepRecord> {
        self.audit_log.lock().unwrap().clone()
    }

    /// Helper to get current foreground window title and process name safely.
    fn inspect_active_window(&self) -> (String, String) {
        if let Some(pair) = self.window_override.lock().unwrap().clone() {
            return pair;
        }
        get_active_window_info()
    }
}

/// Helper to get current foreground window title and process name safely on Windows or mock environments.
pub fn get_active_window_info() -> (String, String) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
        unsafe {
            let hwnd: HWND = GetForegroundWindow();
            if hwnd.0.is_null() {
                return ("Unknown".into(), "unknown.exe".into());
            }
            let mut title_buf = [0u16; 512];
            let len = GetWindowTextW(hwnd, &mut title_buf);
            let title = String::from_utf16_lossy(&title_buf[..len as usize]);
            let proc_name = ruby_platform::elevation_check::get_foreground_process_name()
                .unwrap_or_else(|| "active_process.exe".into());
            (title, proc_name)
        }
    }
    #[cfg(not(windows))]
    {
        ("Test Desktop".into(), "test.exe".into())
    }
}

/// Enumerates all currently visible top-level windows and their owning process executable names.
pub fn get_all_visible_windows_info() -> Vec<(String, String)> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
        use windows::Win32::System::ProcessStatus::GetProcessImageFileNameW;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
            IsWindowVisible,
        };

        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let list = &mut *(lparam.0 as *mut Vec<(String, String)>);
            if IsWindowVisible(hwnd).as_bool() {
                let len = GetWindowTextLengthW(hwnd);
                if len > 0 {
                    let mut buf = vec![0u16; (len + 1) as usize];
                    let read = GetWindowTextW(hwnd, &mut buf);
                    let title = String::from_utf16_lossy(&buf[..read as usize]);
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    let mut proc_name = String::new();
                    if pid != 0 {
                        if let Ok(handle) =
                            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                        {
                            let mut img_buf = [0u16; 512];
                            let img_len = GetProcessImageFileNameW(handle, &mut img_buf);
                            let _ = CloseHandle(handle);
                            if img_len > 0 {
                                let full = String::from_utf16_lossy(&img_buf[..img_len as usize]);
                                let fname = full.rsplit('\\').next().unwrap_or(&full);
                                proc_name = fname.to_lowercase();
                            }
                        }
                    }
                    list.push((title, proc_name));
                }
            }
            BOOL(1)
        }

        let mut result = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut result as *mut _ as isize));
        }
        result
    }
    #[cfg(not(windows))]
    {
        vec![("Desktop".to_string(), "explorer.exe".to_string())]
    }
}

impl ComputerUseAgentLoop {
    /// Executes the autonomous Mode A loop until completion, failure, or cancellation.
    pub async fn run(&self, goal: &str) -> TaskStatus {
        info!("Starting Mode A Computer Use Loop for goal: \"{}\"", goal);
        let start_time = Instant::now();
        let mut step_history: Vec<StepRecord> = Vec::new();
        let mut recent_actions: Vec<ComputerAction> = Vec::new();

        for step in 1..=self.config.max_steps {
            // 1. Check Global Kill Switch
            if self.cancellation_token.is_cancelled() {
                warn!("Kill switch activated! Aborting Computer Use task immediately.");
                let _ = self.executor.release_all_held_inputs().await;
                return TaskStatus::Cancelled;
            }

            // 2. Check Wall-Clock Timeout
            if start_time.elapsed() >= self.config.wall_clock_timeout {
                warn!(
                    "Task exceeded wall-clock timeout of {:?}",
                    self.config.wall_clock_timeout
                );
                let _ = self.executor.release_all_held_inputs().await;
                return TaskStatus::Failed("Wall-clock timeout exceeded".into());
            }

            // 3. Platform Security Checks: Session Lock & Elevation / Secure Desktop
            if self.security_inspector.is_session_locked().await {
                warn!("Windows user session is locked. Halting Computer Use.");
                let _ = self.executor.release_all_held_inputs().await;
                return TaskStatus::Failed("Session is locked".into());
            }

            if self
                .security_inspector
                .is_foreground_elevated_or_secure_desktop()
                .await
            {
                warn!("Foreground window is elevated or secure desktop/UAC is active. Halting.");
                let _ = self.executor.release_all_held_inputs().await;
                return TaskStatus::Failed(
                    "Target window is elevated or secure desktop active".into(),
                );
            }

            // 4. Inspect Active Window & Denylist Gate
            let (win_title, proc_name) = self.inspect_active_window();
            if is_window_denylisted_with_custom(&win_title, &proc_name, &self.config.denylist) {
                warn!(
                    "Active window \"{}\" ({}) is in the Security Denylist! Halting.",
                    win_title, proc_name
                );
                let _ = self.executor.release_all_held_inputs().await;
                return TaskStatus::Failed(format!(
                    "Denied: Target window \"{}\" is on the security denylist",
                    win_title
                ));
            }

            // 4. Observation: UIA First with Screenshot Fallback
            let (observation, observation_mode) = match self
                .uia_inspector
                .inspect_window(&win_title, &proc_name)
                .await
            {
                Ok(uia) if !uia.is_empty_or_unsupported && uia.total_nodes > 0 => {
                    info!(
                        "UIA tree obtained successfully ({} nodes). Using UIA-first observation.",
                        uia.total_nodes
                    );
                    (Observation::Uia(uia), "Uia".to_string())
                }
                _ => {
                    // Fall back to screenshot
                    let screen_capture = match self.executor.capture_screen().await {
                        Ok(sc) => sc,
                        Err(e) => {
                            warn!("Screen observation failed (UIA unsupported and screenshot failed): {:?}", e);
                            let _ = self.executor.release_all_held_inputs().await;
                            return TaskStatus::Failed(format!("Screen observation failed: {e}"));
                        }
                    };
                    (
                        Observation::Screenshot(screen_capture),
                        "Screenshot".to_string(),
                    )
                }
            };

            // 5. Query Model Client (with select! on Kill Switch so hangs abort instantly)
            let proposed_action = tokio::select! {
                _ = self.cancellation_token.cancelled() => {
                    warn!("Kill switch triggered while waiting for model reasoning!");
                    let _ = self.executor.release_all_held_inputs().await;
                    return TaskStatus::Cancelled;
                }
                res = self.model_client.propose_action_with_observation(goal, step, &step_history, &observation) => {
                    match res {
                        Ok(act) => act,
                        Err(e) => {
                            warn!("Model reasoning failed on step {}: {}", step, e);
                            let _ = self.executor.release_all_held_inputs().await;
                            return TaskStatus::Failed(format!("Model call failed: {e}"));
                        }
                    }
                }
            };

            // 6. Loop Limit: Stuck Detector (repeated identical action 3x)
            if recent_actions.len() >= 2 && recent_actions.iter().all(|a| a == &proposed_action) {
                warn!(
                    "Stuck Detector triggered: identical action {:?} repeated 3 times. Stopping.",
                    proposed_action
                );
                let _ = self.executor.release_all_held_inputs().await;
                return TaskStatus::Failed("Stuck detector: same action repeated 3 times".into());
            }

            // 7. Security Policy Checks
            match &proposed_action {
                ComputerAction::TypeText { text, .. } => {
                    // Refuse secret typing
                    if let Err(e) = check_secret_typing(text) {
                        warn!("Secret typing blocked by policy: {:?}", e);
                        let _ = self.executor.release_all_held_inputs().await;
                        return TaskStatus::Failed("Policy blocked secret typing".into());
                    }

                    // Password guardrail & browser verification check
                    let is_browser = is_browser_target(&proc_name, &win_title);
                    if is_browser {
                        if let Err(e) = self.browser_safety_policy.record_action_step() {
                            warn!(
                                "BrowserSafetyPolicy limit reached in live computer use: {}",
                                e
                            );
                            let _ = self.executor.release_all_held_inputs().await;
                            return TaskStatus::Failed(format!(
                                "Browser safety limit reached: {e}"
                            ));
                        }
                    }
                    if let Err(e) = self
                        .security_inspector
                        .check_type_guardrails(is_browser)
                        .await
                    {
                        warn!("Type guardrail prevented typing: {}", e);
                        let _ = self.executor.release_all_held_inputs().await;
                        return TaskStatus::Failed(format!(
                            "Security policy prevented typing: {e}"
                        ));
                    }
                }
                ComputerAction::Finish { result } => {
                    info!("Goal achieved on step {}: {:?}", step, result);
                    let _ = self.executor.release_all_held_inputs().await;
                    return TaskStatus::Completed(result.clone());
                }
                ComputerAction::Fail { reason } => {
                    warn!("Agent reported failure on step {}: {}", step, reason);
                    let _ = self.executor.release_all_held_inputs().await;
                    return TaskStatus::Failed(reason.clone());
                }
                _ => {}
            }

            // 8. Consequential Action Confirmation Gating
            let action_desc = format!("{:?} on window \"{}\"", proposed_action, win_title);
            if let Some(kind) = detect_consequential_intent(&action_desc) {
                info!(
                    "Consequential action detected ({:?}) - requesting confirmation",
                    kind
                );
                if let Some(broker) = &self.confirmation_broker {
                    match broker.request_confirmation(&action_desc).await {
                        Ok(true) => {
                            info!("User authorized consequential action.");
                        }
                        _ => {
                            warn!(
                                "User rejected or confirmation timed out for consequential action."
                            );
                            let _ = self.executor.release_all_held_inputs().await;
                            return TaskStatus::Failed(
                                "Consequential action not authorized".into(),
                            );
                        }
                    }
                }
            }

            // 9. Execute Action via Executor
            let exec_status = if self.config.dry_run {
                "DryRun".to_string()
            } else {
                match self.executor.execute_action(&proposed_action).await {
                    Ok(_) => "Executed".to_string(),
                    Err(e) => {
                        warn!("Action execution error on step {}: {:?}", step, e);
                        format!("Error: {e}")
                    }
                }
            };

            // 10. Audit Logging (Zero secrets, zero raw screenshots on disk)
            let record = StepRecord {
                step,
                timestamp: Utc::now(),
                action_type: proposed_action.action_type_str().to_string(),
                coordinates: proposed_action.coordinates(),
                target_window_title: win_title,
                status: exec_status,
                observation_mode,
            };

            step_history.push(record.clone());
            self.audit_log.lock().unwrap().push(record);

            if recent_actions.len() >= 2 {
                recent_actions.remove(0);
            }
            recent_actions.push(proposed_action);

            // Per-action cooperative yield
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let _ = self.executor.release_all_held_inputs().await;
        TaskStatus::Failed(format!(
            "Exceeded maximum step limit ({})",
            self.config.max_steps
        ))
    }
}

/// Mock Model Client for testing agent loop behavior, stuck detection, and aborts.
pub struct MockComputerUseModelClient {
    pub actions_queue: std::sync::Mutex<Vec<ComputerAction>>,
    pub hang_delay: Option<Duration>,
}

impl MockComputerUseModelClient {
    pub fn new(actions: Vec<ComputerAction>) -> Self {
        Self {
            actions_queue: std::sync::Mutex::new(actions),
            hang_delay: None,
        }
    }

    pub fn with_hang(hang_delay: Duration) -> Self {
        Self {
            actions_queue: std::sync::Mutex::new(Vec::new()),
            hang_delay: Some(hang_delay),
        }
    }
}

#[async_trait]
impl ComputerUseModelClient for MockComputerUseModelClient {
    async fn propose_action(
        &self,
        _goal: &str,
        _step: usize,
        _step_history: &[StepRecord],
        _screen: &ScreenCapture,
    ) -> Result<ComputerAction, String> {
        if let Some(delay) = self.hang_delay {
            tokio::time::sleep(delay).await;
        }

        let mut queue = self.actions_queue.lock().unwrap();
        if queue.is_empty() {
            Ok(ComputerAction::Finish {
                result: Some("Completed naturally".into()),
            })
        } else {
            Ok(queue.remove(0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer_use::action::MouseButton;
    use crate::computer_use::executor::MockComputerUseExecutor;

    fn mock_agent(
        config: ComputerUseAgentConfig,
        executor: Arc<dyn ComputerUseExecutor>,
        model_client: Arc<dyn ComputerUseModelClient>,
        confirmation_broker: Option<Arc<dyn ConfirmationBroker>>,
        cancellation_token: KillSwitchToken,
    ) -> ComputerUseAgentLoop {
        ComputerUseAgentLoop::new(
            config,
            executor,
            model_client,
            confirmation_broker,
            cancellation_token,
        )
        .with_security_inspector(Arc::new(MockPlatformSecurityInspector::default()))
        .with_uia_inspector(Arc::new(crate::computer_use::uia::MockUiaInspector::new()))
    }

    #[cfg(windows)]
    #[test]
    fn test_agent_loop_new_uses_real_inspectors_on_windows() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![]));
        let agent = ComputerUseAgentLoop::new(
            ComputerUseAgentConfig::default(),
            executor,
            model,
            None,
            KillSwitchToken::new(),
        );
        assert_eq!(
            agent.security_inspector.inspector_name(),
            "WindowsPlatformSecurityInspector"
        );
        assert_eq!(agent.uia_inspector.inspector_name(), "WindowsUiaInspector");
    }

    #[tokio::test]
    async fn test_agent_loop_success_path() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 100,
                y: 100,
                button: MouseButton::Left,
            },
            ComputerAction::TypeText {
                text: "hello world".into(),
                press_enter: true,
            },
            ComputerAction::Finish {
                result: Some("Done typing".into()),
            },
        ]));

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        let res = agent.run("Type hello world").await;
        assert_eq!(res, TaskStatus::Completed(Some("Done typing".into())));

        let audit = agent.get_audit_log();
        assert_eq!(audit.len(), 2); // 2 steps executed before Finish
        assert_eq!(audit[0].action_type, "click");
        assert_eq!(audit[1].action_type, "type_text");
    }

    #[tokio::test]
    async fn test_kill_switch_aborts_hanging_model_call() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        // Model configured to hang for 10 seconds
        let model = Arc::new(MockComputerUseModelClient::with_hang(Duration::from_secs(
            10,
        )));
        let cancel_token = KillSwitchToken::new();

        let cancel_token_clone = cancel_token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_token_clone.cancel();
        });

        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        let start = Instant::now();
        let res = agent.run("Hanging goal").await;
        assert_eq!(res, TaskStatus::Cancelled);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn test_kill_switch_aborts_loop_instantly() {
        // 1. Immediate pre-cancelled test: loop must not execute even 1 step
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 100,
                y: 100,
                button: MouseButton::Left,
            },
        ]));
        let cancel_token = KillSwitchToken::new();
        assert!(!cancel_token.is_cancelled());
        cancel_token.cancel(); // Pre-cancelled
        assert!(cancel_token.is_cancelled());

        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token.clone(),
        );

        let res = agent.run("Immediate abort goal").await;
        assert_eq!(res, TaskStatus::Cancelled);
        // Zero synthetic input actions must have been executed
        assert_eq!(executor.recorded_actions.lock().unwrap().len(), 0);
        // Zero audit steps recorded
        assert_eq!(agent.get_audit_log().len(), 0);

        // 2. Mid-flight cancellation test: trip kill switch dynamically
        let executor2 = Arc::new(MockComputerUseExecutor::default());
        let model2 = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 50,
                y: 50,
                button: MouseButton::Left,
            },
            ComputerAction::Click {
                x: 60,
                y: 60,
                button: MouseButton::Left,
            },
        ]));
        let cancel_token2 = KillSwitchToken::new();
        let agent2 = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor2) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model2) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token2.clone(),
        );

        // Cancel asynchronously after a slight delay
        let cancel_clone = cancel_token2.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            cancel_clone.cancel();
        });

        let res2 = agent2.run("Mid-flight abort goal").await;
        assert_eq!(res2, TaskStatus::Cancelled);
        // Held inputs must be cleared on cancellation
        assert_eq!(*executor2.release_calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn test_stuck_detector_aborts_loop() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let repeated_action = ComputerAction::Click {
            x: 200,
            y: 200,
            button: MouseButton::Left,
        };
        // 4 identical actions
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            repeated_action.clone(),
            repeated_action.clone(),
            repeated_action.clone(),
            repeated_action.clone(),
        ]));

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        let res = agent.run("Looping goal").await;
        assert!(matches!(res, TaskStatus::Failed(msg) if msg.contains("Stuck detector")));
    }

    #[tokio::test]
    async fn test_secret_typing_refused() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let dummy_key = ["AIza", "SyD-76543210_abcdefghijklmnopqrstuv"].concat();
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::TypeText {
                text: format!("My secret is {dummy_key}"),
                press_enter: true,
            },
        ]));

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        let res = agent.run("Type key").await;
        assert!(matches!(res, TaskStatus::Failed(msg) if msg.contains("secret typing")));
    }

    #[tokio::test]
    async fn test_dry_run_mode_records_without_executing() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 300,
                y: 300,
                button: MouseButton::Left,
            },
            ComputerAction::Finish { result: None },
        ]));

        let config = ComputerUseAgentConfig {
            dry_run: true,
            ..Default::default()
        };

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            config,
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        let res = agent.run("Dry run test").await;
        assert_eq!(res, TaskStatus::Completed(None));

        let audit = agent.get_audit_log();
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0].status, "DryRun");
    }

    #[tokio::test]
    async fn test_max_steps_limit_exceeded() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let actions = vec![
            ComputerAction::Move { x: 10, y: 10 },
            ComputerAction::Move { x: 20, y: 20 },
            ComputerAction::Move { x: 30, y: 30 },
            ComputerAction::Move { x: 40, y: 40 },
        ];
        let model = Arc::new(MockComputerUseModelClient::new(actions));

        let config = ComputerUseAgentConfig {
            max_steps: 3,
            ..Default::default()
        };

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            config,
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        let res = agent.run("Exceed steps").await;
        assert!(
            matches!(res, TaskStatus::Failed(msg) if msg.contains("Exceeded maximum step limit"))
        );
    }

    #[tokio::test]
    async fn test_wall_clock_timeout_exceeded() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let mut model_client = MockComputerUseModelClient::new(vec![
            ComputerAction::Move { x: 10, y: 10 },
            ComputerAction::Move { x: 20, y: 20 },
        ]);
        model_client.hang_delay = Some(Duration::from_millis(100));
        let model = Arc::new(model_client);

        let config = ComputerUseAgentConfig {
            wall_clock_timeout: Duration::from_millis(50),
            ..Default::default()
        };

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            config,
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        let res = agent.run("Timeout test").await;
        assert!(matches!(res, TaskStatus::Failed(msg) if msg.contains("timeout exceeded")));
    }

    #[tokio::test]
    async fn test_kill_switch_during_drag_releases_mouse() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Drag {
                start_x: 100,
                start_y: 100,
                end_x: 600,
                end_y: 600,
            },
            ComputerAction::Move { x: 50, y: 50 },
        ]));

        let cancel_token = KillSwitchToken::new();
        let cancel_token_clone = cancel_token.clone();

        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        // Cancel after step 1
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            cancel_token_clone.cancel();
        });

        let res = agent.run("Drag task").await;
        assert_eq!(res, TaskStatus::Cancelled);
        // Held mouse must be cleared and release_all_held_inputs called
        assert!(!executor.held_inputs.lock().unwrap().mouse_left_down);
        assert!(*executor.release_calls.lock().unwrap() >= 1);
    }

    #[tokio::test]
    async fn test_kill_switch_during_held_key_releases_key() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::KeyDown {
                key: "Shift".into(),
            },
            ComputerAction::Move { x: 10, y: 10 },
        ]));

        let cancel_token = KillSwitchToken::new();
        let cancel_token_clone = cancel_token.clone();

        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        );

        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(30)).await;
            cancel_token_clone.cancel();
        });

        let res = agent.run("Key down task").await;
        assert_eq!(res, TaskStatus::Cancelled);
        // Held keys must be cleared and release_all_held_inputs called
        assert!(executor.held_inputs.lock().unwrap().held_keys.is_empty());
        assert!(*executor.release_calls.lock().unwrap() >= 1);
    }

    #[tokio::test]
    async fn test_session_locked_stops_agent_loop() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 100,
                y: 100,
                button: MouseButton::Left,
            },
        ]));

        let inspector = Arc::new(MockPlatformSecurityInspector {
            session_locked: true,
            ..Default::default()
        });

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_security_inspector(inspector);

        let res = agent.run("Locked session task").await;
        assert_eq!(res, TaskStatus::Failed("Session is locked".into()));
        assert!(*executor.release_calls.lock().unwrap() >= 1);
    }

    #[tokio::test]
    async fn test_elevated_foreground_or_secure_desktop_stops_agent_loop() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 100,
                y: 100,
                button: MouseButton::Left,
            },
        ]));

        let inspector = Arc::new(MockPlatformSecurityInspector {
            foreground_elevated: true,
            ..Default::default()
        });

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_security_inspector(inspector);

        let res = agent.run("Elevated foreground task").await;
        assert_eq!(
            res,
            TaskStatus::Failed("Target window is elevated or secure desktop active".into())
        );
        assert!(*executor.release_calls.lock().unwrap() >= 1);
    }

    #[tokio::test]
    async fn test_password_field_detected_refuses_typing() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::TypeText {
                text: "ordinary_user_input".into(),
                press_enter: false,
            },
        ]));

        let inspector = Arc::new(MockPlatformSecurityInspector {
            password_field_detected: true,
            ..Default::default()
        });

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_security_inspector(inspector);

        let res = agent.run("Password field task").await;
        assert!(matches!(res, TaskStatus::Failed(msg) if msg.contains("password field")));
        assert!(*executor.release_calls.lock().unwrap() >= 1);
    }

    #[tokio::test]
    async fn test_unverifiable_field_in_browser_refuses_typing() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::TypeText {
                text: "browser_search_term".into(),
                press_enter: false,
            },
        ]));

        let inspector = Arc::new(MockPlatformSecurityInspector {
            unverifiable_browser_field: true,
            ..Default::default()
        });

        let cancel_token = KillSwitchToken::new();
        let agent = ComputerUseAgentLoop::new(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_security_inspector(inspector)
        .with_window_override("Google Chrome - New Tab", "chrome.exe");

        let res = agent.run("Browser search task").await;
        assert!(matches!(res, TaskStatus::Failed(msg) if msg.contains("Unverifiable browser")));
        assert!(*executor.release_calls.lock().unwrap() >= 1);
    }

    #[tokio::test]
    async fn test_audit_log_hygiene_never_records_typed_text_or_screenshots() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let sensitive_input = "sensitive_personal_data_xyz987";
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::TypeText {
                text: sensitive_input.into(),
                press_enter: true,
            },
            ComputerAction::Finish {
                result: Some("Done".into()),
            },
        ]));

        let cancel_token = KillSwitchToken::new();
        let agent = ComputerUseAgentLoop::new(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_security_inspector(Arc::new(MockPlatformSecurityInspector::default()));

        let res = agent.run("Audit hygiene goal").await;
        assert_eq!(res, TaskStatus::Completed(Some("Done".into())));

        let logs = agent.get_audit_log();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].action_type, "type_text");

        // Serialize audit log to JSON string and verify absence of sensitive text and screenshot bytes
        let json_str = serde_json::to_string(&logs).unwrap();
        assert!(!json_str.contains(sensitive_input));
        assert!(!json_str.contains("jpeg_bytes"));
        assert!(!json_str.contains("data:image"));
    }

    #[tokio::test]
    async fn test_uia_first_observation_avoids_screenshot_capture() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 150,
                y: 125,
                button: MouseButton::Left,
            },
            ComputerAction::Finish {
                result: Some("Interacted via UIA".into()),
            },
        ]));

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_uia_inspector(Arc::new(crate::computer_use::uia::MockUiaInspector::new()))
        .with_window_override("Untitled - Notepad", "notepad.exe");

        let res = agent.run("Edit Notepad document").await;
        assert_eq!(
            res,
            TaskStatus::Completed(Some("Interacted via UIA".into()))
        );

        let logs = agent.get_audit_log();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].observation_mode, "Uia");
        // Because UIA succeeded, screenshot capture was never invoked!
        assert_eq!(*executor.capture_calls.lock().unwrap(), 0);
    }

    #[tokio::test]
    async fn test_unsupported_uia_falls_back_to_screenshot() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 300,
                y: 400,
                button: MouseButton::Left,
            },
            ComputerAction::Finish {
                result: Some("Interacted via Screenshot fallback".into()),
            },
        ]));

        let cancel_token = KillSwitchToken::new();
        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_uia_inspector(Arc::new(crate::computer_use::uia::MockUiaInspector::new()))
        .with_window_override("DirectX 3D Game", "game.exe");

        let res = agent.run("Interact with custom canvas").await;
        assert_eq!(
            res,
            TaskStatus::Completed(Some("Interacted via Screenshot fallback".into()))
        );

        let logs = agent.get_audit_log();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].observation_mode, "Screenshot");
        // Because UIA reported unsupported across the 2 steps before Finish, screenshot capture was invoked twice
        assert_eq!(*executor.capture_calls.lock().unwrap(), 2);
    }

    #[tokio::test]
    async fn test_live_mode_browser_safety_policy_caps_runaway_actions() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::TypeText {
                text: "first action in browser".into(),
                press_enter: true,
            },
            ComputerAction::TypeText {
                text: "second action in browser".into(),
                press_enter: true,
            },
        ]));

        let cancel_token = KillSwitchToken::new();
        // Cap browser actions at 1
        let browser_policy = Arc::new(ruby_policy::BrowserSafetyPolicy::new(vec!["*".into()], 1));

        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            cancel_token,
        )
        .with_browser_safety_policy(browser_policy)
        .with_window_override(
            "GitHub: Where the world builds software - Microsoft Edge",
            "msedge.exe",
        );

        let res = agent.run("Perform browser task").await;
        // Step 1 records action (count 1 == cap 1 -> Ok), step 2 records action (count 2 > cap 1 -> fails)
        match res {
            TaskStatus::Failed(err) => {
                assert!(
                    err.contains("Browser safety limit reached")
                        || err.contains("action limit reached")
                );
            }
            other => panic!(
                "Expected TaskStatus::Failed with browser limit, got {:?}",
                other
            ),
        }
    }

    struct StubDesktopProbe {
        result: Result<bool, String>,
    }

    impl InputDesktopProbe for StubDesktopProbe {
        fn is_input_desktop_unlocked(&self) -> Result<bool, String> {
            self.result.clone()
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn test_windows_inspector_session_lock_unlocked_locked_and_fail_closed() {
        let unlocked = WindowsPlatformSecurityInspector::with_probe(Arc::new(StubDesktopProbe {
            result: Ok(true),
        }));
        assert!(!unlocked.is_session_locked().await);

        let locked = WindowsPlatformSecurityInspector::with_probe(Arc::new(StubDesktopProbe {
            result: Ok(false),
        }));
        assert!(locked.is_session_locked().await);

        let unknown = WindowsPlatformSecurityInspector::with_probe(Arc::new(StubDesktopProbe {
            result: Err("OpenInputDesktop access denied".into()),
        }));
        assert!(
            unknown.is_session_locked().await,
            "indeterminate desktop state must fail closed as locked"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn test_agent_loop_aborts_when_input_desktop_state_cannot_be_determined() {
        let executor = Arc::new(MockComputerUseExecutor::default());
        let model = Arc::new(MockComputerUseModelClient::new(vec![
            ComputerAction::Click {
                x: 100,
                y: 100,
                button: MouseButton::Left,
            },
        ]));
        let inspector = Arc::new(WindowsPlatformSecurityInspector::with_probe(Arc::new(
            StubDesktopProbe {
                result: Err("GetUserObjectInformationW failed".into()),
            },
        )));

        let agent = mock_agent(
            ComputerUseAgentConfig::default(),
            Arc::clone(&executor) as Arc<dyn ComputerUseExecutor>,
            Arc::clone(&model) as Arc<dyn ComputerUseModelClient>,
            None,
            KillSwitchToken::new(),
        )
        .with_security_inspector(inspector)
        .with_window_override("Notepad", "notepad.exe");

        let res = agent.run("Click something").await;
        assert_eq!(res, TaskStatus::Failed("Session is locked".into()));
        assert!(
            executor.recorded_actions.lock().unwrap().is_empty(),
            "no computer-use action may execute when session lock state is indeterminate"
        );
        assert_eq!(
            *executor.release_calls.lock().unwrap(),
            1,
            "held inputs must be released when failing closed on session lock"
        );
    }
}
