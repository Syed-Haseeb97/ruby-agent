//! Shared Progress Tracker for Ruby Agent Autonomous Runners.
//!
//! Provides a strict runner/observer split:
//! - `ProgressUpdater`: Exclusive mutation handle held by active task runners
//!   (Computer Use, Background Tasks, and Mission Mode).
//! - `ProgressReader`: Read-only snapshot & formatting interface exposed to observers
//!   (Telegram Remote, Console UI, Doctor, and chat commands). Observers cannot mutate
//!   or disrupt active tasks.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

/// Status of an individual task step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStatus {
    Pending,
    Running,
    Done,
    Failed,
}

impl std::fmt::Display for StepStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepStatus::Pending => write!(f, "pending"),
            StepStatus::Running => write!(f, "running"),
            StepStatus::Done => write!(f, "done"),
            StepStatus::Failed => write!(f, "failed"),
        }
    }
}

/// Metadata and state for an individual step in a tracked task.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProgressStep {
    pub index: usize,
    pub name: String,
    pub status: StepStatus,
}

/// Event notification emitted on step state transitions (completion or failure).
#[derive(Debug, Clone)]
pub struct StepEvent {
    pub goal: String,
    pub step_index: usize,
    pub step_name: String,
    pub status: StepStatus,
    pub message: Option<String>,
    pub done_count: usize,
    pub remaining_count: usize,
    pub total_steps: usize,
    pub total_unknown: bool,
}

/// Read-only snapshot of current progress tracker state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressSnapshot {
    pub goal: String,
    pub steps: Vec<ProgressStep>,
    pub current_step: Option<usize>,
    pub elapsed_secs: u64,
    pub last_3_events: Vec<String>,
    pub is_active: bool,
    pub is_completed: bool,
    pub done_count: usize,
    pub remaining_count: usize,
    pub failed_count: usize,
    pub total_unknown: bool,
}

struct ProgressTrackerState {
    goal: String,
    steps: Vec<ProgressStep>,
    current_step: Option<usize>,
    start_time: Instant,
    events: VecDeque<String>,
    is_active: bool,
    is_completed: bool,
    total_unknown: bool,
    listener: Option<Arc<dyn Fn(StepEvent) + Send + Sync>>,
}

/// Factory for ProgressTracker updater and reader pairs.
pub struct ProgressTracker;

impl ProgressTracker {
    /// Creates a new split pair: `(ProgressUpdater, ProgressReader)`.
    pub fn new_split(goal: &str, step_names: &[&str]) -> (ProgressUpdater, ProgressReader) {
        let steps = step_names
            .iter()
            .enumerate()
            .map(|(idx, name)| ProgressStep {
                index: idx + 1,
                name: name.to_string(),
                status: StepStatus::Pending,
            })
            .collect();

        let state = Arc::new(RwLock::new(ProgressTrackerState {
            goal: goal.to_string(),
            steps,
            current_step: None,
            start_time: Instant::now(),
            events: VecDeque::new(),
            is_active: true,
            is_completed: false,
            total_unknown: false,
            listener: None,
        }));

        (
            ProgressUpdater {
                state: Arc::clone(&state),
            },
            ProgressReader { state },
        )
    }

    /// Convenience constructor pre-configured for Mode A Computer Use tasks.
    pub fn for_computer_use(goal: &str, max_steps: usize) -> (ProgressUpdater, ProgressReader) {
        let step_names: Vec<String> = (1..=max_steps)
            .map(|i| format!("Step {}: Observe & Execute Action", i))
            .collect();
        let refs: Vec<&str> = step_names.iter().map(|s| s.as_str()).collect();
        Self::new_split(goal, &refs)
    }

    /// Convenience constructor pre-configured for Mode B Background jobs.
    pub fn for_background_job(goal: &str) -> (ProgressUpdater, ProgressReader) {
        Self::new_split(
            goal,
            &[
                "Acquire Concurrency Permit",
                "Execute Task Pipeline",
                "Verify Output Artifacts",
            ],
        )
    }

    /// Convenience constructor pre-configured for Mission Mode orchestration.
    /// Starts with `total_unknown = true` and zero pre-allocated steps so it never
    /// reports a fake "30 remaining" before `agy` outputs a numbered plan (D1).
    pub fn for_mission(goal: &str, _max_steps: usize) -> (ProgressUpdater, ProgressReader) {
        let state = Arc::new(RwLock::new(ProgressTrackerState {
            goal: goal.to_string(),
            steps: Vec::new(),
            current_step: None,
            start_time: Instant::now(),
            events: VecDeque::new(),
            is_active: true,
            is_completed: false,
            total_unknown: true,
            listener: None,
        }));

        (
            ProgressUpdater {
                state: Arc::clone(&state),
            },
            ProgressReader { state },
        )
    }
}

/// Exclusive updater handle held by runners.
#[derive(Clone)]
pub struct ProgressUpdater {
    state: Arc<RwLock<ProgressTrackerState>>,
}

impl ProgressUpdater {
    /// Sets a concrete plan of step names (e.g. parsed from agy's numbered plan),
    /// clearing `total_unknown` so remaining counts are exact (D1).
    pub fn set_plan(&self, plan_steps: Vec<String>) {
        if plan_steps.is_empty() {
            return;
        }
        let mut state = self.state.write().unwrap();
        let done_count = state
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Done)
            .count();
        state.steps = plan_steps
            .into_iter()
            .enumerate()
            .map(|(idx, name)| ProgressStep {
                index: idx + 1,
                name,
                status: if idx < done_count {
                    StepStatus::Done
                } else {
                    StepStatus::Pending
                },
            })
            .collect();
        state.total_unknown = false;
        let total = state.steps.len();
        state
            .events
            .push_back(format!("Plan established: {} steps", total));
        if state.events.len() > 30 {
            state.events.pop_front();
        }
    }

    /// Appends a new step dynamically to the end of the tracker.
    pub fn add_step(&self, name: &str) -> usize {
        let mut state = self.state.write().unwrap();
        let idx = state.steps.len() + 1;
        state.steps.push(ProgressStep {
            index: idx,
            name: name.to_string(),
            status: StepStatus::Pending,
        });
        idx
    }

    /// Updates the task goal text.
    pub fn set_goal(&self, goal: &str) {
        let mut state = self.state.write().unwrap();
        state.goal = goal.to_string();
    }

    /// Registers a notification callback for step events (completion or failure).
    pub fn set_listener(&self, listener: Arc<dyn Fn(StepEvent) + Send + Sync>) {
        let mut state = self.state.write().unwrap();
        state.listener = Some(listener);
    }

    /// Marks a step as running.
    pub fn start_step(&self, index: usize, event_msg: Option<&str>) {
        let mut state = self.state.write().unwrap();
        state.is_active = true;
        state.current_step = Some(index);
        if !state.steps.iter().any(|s| s.index == index) {
            state.steps.push(ProgressStep {
                index,
                name: format!("Step {}", index),
                status: StepStatus::Running,
            });
        }
        let mut step_name = format!("Step {}", index);
        if let Some(step) = state.steps.iter_mut().find(|s| s.index == index) {
            step.status = StepStatus::Running;
            step_name = step.name.clone();
        }
        let ev = event_msg
            .map(|m| m.to_string())
            .unwrap_or_else(|| format!("Started step {}: {}", index, step_name));
        state.events.push_back(ev);
        if state.events.len() > 30 {
            state.events.pop_front();
        }
    }

    /// Marks a step as successfully completed and dispatches listener notification.
    pub fn complete_step(&self, index: usize, event_msg: Option<&str>) {
        let mut event_to_fire = None;
        {
            let mut state = self.state.write().unwrap();
            if !state.steps.iter().any(|s| s.index == index) {
                state.steps.push(ProgressStep {
                    index,
                    name: format!("Step {}", index),
                    status: StepStatus::Done,
                });
            }
            let mut step_name = format!("Step {}", index);
            if let Some(step) = state.steps.iter_mut().find(|s| s.index == index) {
                step.status = StepStatus::Done;
                step_name = step.name.clone();
            }
            if state.current_step == Some(index) {
                state.current_step = None;
            }
            let ev = event_msg
                .map(|m| m.to_string())
                .unwrap_or_else(|| format!("Completed step {}: {}", index, step_name));
            state.events.push_back(ev.clone());
            if state.events.len() > 30 {
                state.events.pop_front();
            }

            let done = state
                .steps
                .iter()
                .filter(|s| s.status == StepStatus::Done)
                .count();
            let remaining = state
                .steps
                .iter()
                .filter(|s| s.status == StepStatus::Pending)
                .count();
            let total = state.steps.len();

            if let Some(ref listener) = state.listener {
                event_to_fire = Some((
                    Arc::clone(listener),
                    StepEvent {
                        goal: state.goal.clone(),
                        step_index: index,
                        step_name,
                        status: StepStatus::Done,
                        message: Some(ev),
                        done_count: done,
                        remaining_count: remaining,
                        total_steps: total,
                        total_unknown: state.total_unknown,
                    },
                ));
            }
        }
        if let Some((listener, ev)) = event_to_fire {
            listener(ev);
        }
    }

    /// Marks a step as failed and dispatches listener notification.
    pub fn fail_step(&self, index: usize, error: &str) {
        let mut event_to_fire = None;
        {
            let mut state = self.state.write().unwrap();
            if !state.steps.iter().any(|s| s.index == index) {
                state.steps.push(ProgressStep {
                    index,
                    name: format!("Step {}", index),
                    status: StepStatus::Failed,
                });
            }
            let mut step_name = format!("Step {}", index);
            if let Some(step) = state.steps.iter_mut().find(|s| s.index == index) {
                step.status = StepStatus::Failed;
                step_name = step.name.clone();
            }
            if state.current_step == Some(index) {
                state.current_step = None;
            }
            state.is_active = false;
            let ev = format!("Failed step {}: {}", index, error);
            state.events.push_back(ev.clone());
            if state.events.len() > 30 {
                state.events.pop_front();
            }

            let done = state
                .steps
                .iter()
                .filter(|s| s.status == StepStatus::Done)
                .count();
            let remaining = state
                .steps
                .iter()
                .filter(|s| s.status == StepStatus::Pending)
                .count();
            let total = state.steps.len();

            if let Some(ref listener) = state.listener {
                event_to_fire = Some((
                    Arc::clone(listener),
                    StepEvent {
                        goal: state.goal.clone(),
                        step_index: index,
                        step_name,
                        status: StepStatus::Failed,
                        message: Some(ev),
                        done_count: done,
                        remaining_count: remaining,
                        total_steps: total,
                        total_unknown: state.total_unknown,
                    },
                ));
            }
        }
        if let Some((listener, ev)) = event_to_fire {
            listener(ev);
        }
    }

    /// Records an arbitrary diagnostic event in the recent event log.
    pub fn add_event(&self, event: &str) {
        let mut state = self.state.write().unwrap();
        state.events.push_back(event.to_string());
        if state.events.len() > 30 {
            state.events.pop_front();
        }
    }

    /// Marks the overall task execution finished.
    pub fn finish(&self, success: bool, final_msg: Option<&str>) {
        let mut state = self.state.write().unwrap();
        state.is_active = false;
        state.is_completed = true;
        state.current_step = None;
        if let Some(msg) = final_msg {
            state.events.push_back(msg.to_string());
            if state.events.len() > 30 {
                state.events.pop_front();
            }
        } else if success {
            state
                .events
                .push_back("Task completed successfully".to_string());
        } else {
            state
                .events
                .push_back("Task ended with failure".to_string());
        }
    }

    /// Obtains a read-only reader handle from this updater.
    pub fn reader(&self) -> ProgressReader {
        ProgressReader {
            state: Arc::clone(&self.state),
        }
    }
}

/// Read-only observer handle. Exposed to observers; cannot modify task state.
#[derive(Clone)]
pub struct ProgressReader {
    state: Arc<RwLock<ProgressTrackerState>>,
}

impl ProgressReader {
    /// Returns the goal of the tracked task.
    pub fn goal(&self) -> String {
        self.state.read().unwrap().goal.clone()
    }

    /// Returns the steps and their current statuses.
    pub fn steps(&self) -> Vec<ProgressStep> {
        self.state.read().unwrap().steps.clone()
    }

    /// Returns index of the currently executing step, if any.
    pub fn current_step_index(&self) -> Option<usize> {
        self.state.read().unwrap().current_step
    }

    /// Returns the name and index of the currently executing step, if any.
    pub fn current_step(&self) -> Option<ProgressStep> {
        let state = self.state.read().unwrap();
        let idx = state.current_step?;
        state.steps.iter().find(|s| s.index == idx).cloned()
    }

    /// Returns the elapsed duration since tracker creation.
    pub fn elapsed(&self) -> Duration {
        self.state.read().unwrap().start_time.elapsed()
    }

    /// Returns the last 3 events recorded in chronological order.
    pub fn last_3_events(&self) -> Vec<String> {
        let state = self.state.read().unwrap();
        let len = state.events.len();
        if len <= 3 {
            state.events.iter().cloned().collect()
        } else {
            state.events.range(len - 3..).cloned().collect()
        }
    }

    /// Checks if the task is currently active (running).
    pub fn is_active(&self) -> bool {
        self.state.read().unwrap().is_active
    }

    /// Checks if the task has reached completion.
    pub fn is_completed(&self) -> bool {
        self.state.read().unwrap().is_completed
    }

    /// Returns the count of steps marked `Done`.
    pub fn done_count(&self) -> usize {
        self.state
            .read()
            .unwrap()
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Done)
            .count()
    }

    /// Returns the count of steps still `Pending`.
    pub fn remaining_count(&self) -> usize {
        self.state
            .read()
            .unwrap()
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Pending)
            .count()
    }

    /// Returns the count of steps marked `Failed`.
    pub fn failed_count(&self) -> usize {
        self.state
            .read()
            .unwrap()
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Failed)
            .count()
    }

    /// Produces a complete immutable snapshot of tracker state.
    pub fn snapshot(&self) -> ProgressSnapshot {
        let state = self.state.read().unwrap();
        let elapsed_secs = state.start_time.elapsed().as_secs();
        let len = state.events.len();
        let last_3_events = if len <= 3 {
            state.events.iter().cloned().collect()
        } else {
            state.events.range(len - 3..).cloned().collect()
        };

        let done_count = state
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Done)
            .count();
        let remaining_count = state
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Pending)
            .count();
        let failed_count = state
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Failed)
            .count();

        ProgressSnapshot {
            goal: state.goal.clone(),
            steps: state.steps.clone(),
            current_step: state.current_step,
            elapsed_secs,
            last_3_events,
            is_active: state.is_active,
            is_completed: state.is_completed,
            done_count,
            remaining_count,
            failed_count,
            total_unknown: state.total_unknown,
        }
    }

    /// Formats the tracker status view required for remote /status, /progress, and query responses.
    /// When `total_unknown` is true (no numbered plan yet), reports "step N done, total unknown"
    /// instead of a fake remaining count (D1).
    pub fn format_view(&self) -> String {
        let snap = self.snapshot();
        let current_desc = match snap.current_step {
            Some(idx) => {
                let name = snap
                    .steps
                    .iter()
                    .find(|s| s.index == idx)
                    .map(|s| s.name.as_str())
                    .unwrap_or("Running");
                format!("Step {} ({})", idx, name)
            }
            None => {
                if snap.is_completed {
                    "Completed".to_string()
                } else if snap.failed_count > 0 {
                    "Failed".to_string()
                } else {
                    "Idle / Awaiting start".to_string()
                }
            }
        };

        let current_count = if snap.current_step.is_some() { 1 } else { 0 };
        let steps_line = if snap.total_unknown {
            format!("step {} done, total unknown", snap.done_count)
        } else {
            format!(
                "{} done / {} current / {} remaining (total: {})",
                snap.done_count,
                current_count,
                snap.remaining_count,
                snap.steps.len()
            )
        };

        let mut out = format!(
            "📊 Task Progress:\n\
            • Goal: \"{}\"\n\
            • Steps: {}\n\
            • Current: {}\n\
            • Elapsed: {}s",
            snap.goal, steps_line, current_desc, snap.elapsed_secs
        );

        if !snap.last_3_events.is_empty() {
            out.push_str("\n• Recent Events:");
            for ev in &snap.last_3_events {
                out.push_str(&format!("\n  - {}", ev));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn test_progress_tracker_initialization() {
        let (updater, reader) = ProgressTracker::new_split(
            "Compile release binary",
            &["Clean workspace", "Build crates", "Run sanity checks"],
        );

        assert_eq!(reader.goal(), "Compile release binary");
        assert_eq!(reader.steps().len(), 3);
        assert_eq!(reader.current_step_index(), None);
        assert_eq!(reader.done_count(), 0);
        assert_eq!(reader.remaining_count(), 3);
        assert_eq!(reader.failed_count(), 0);
        assert!(reader.is_active());
        assert!(!reader.is_completed());
        assert!(reader.last_3_events().is_empty());

        let snap = reader.snapshot();
        assert_eq!(snap.steps[0].status, StepStatus::Pending);
        assert_eq!(snap.steps[1].status, StepStatus::Pending);
        assert_eq!(snap.steps[2].status, StepStatus::Pending);

        // Updater can add an extra step
        let idx = updater.add_step("Package release archive");
        assert_eq!(idx, 4);
        assert_eq!(reader.steps().len(), 4);
    }

    #[test]
    fn test_progress_step_lifecycle_and_listener() {
        let (updater, reader) = ProgressTracker::new_split(
            "Migrate database",
            &[
                "Pre-migration backup",
                "Apply SQL migrations",
                "Verify schema",
            ],
        );

        let event_counter = Arc::new(AtomicUsize::new(0));
        let last_status = Arc::new(RwLock::new(None));

        let counter_clone = Arc::clone(&event_counter);
        let status_clone = Arc::clone(&last_status);
        updater.set_listener(Arc::new(move |ev: StepEvent| {
            counter_clone.fetch_add(1, Ordering::SeqCst);
            *status_clone.write().unwrap() = Some(ev.status);
        }));

        // 1. Start step 1
        updater.start_step(1, Some("Initiating backup"));
        assert_eq!(reader.current_step_index(), Some(1));
        assert_eq!(reader.current_step().unwrap().name, "Pre-migration backup");
        assert_eq!(reader.done_count(), 0);
        assert_eq!(reader.remaining_count(), 2);

        // 2. Complete step 1
        updater.complete_step(1, Some("Backup completed"));
        assert_eq!(reader.current_step_index(), None);
        assert_eq!(reader.done_count(), 1);
        assert_eq!(reader.remaining_count(), 2);
        assert_eq!(event_counter.load(Ordering::SeqCst), 1);
        assert_eq!(*last_status.read().unwrap(), Some(StepStatus::Done));

        // 3. Start step 2
        updater.start_step(2, None);
        assert_eq!(reader.current_step_index(), Some(2));
        assert_eq!(reader.remaining_count(), 1);

        // 4. Complete step 2
        updater.complete_step(2, None);
        assert_eq!(reader.done_count(), 2);
        assert_eq!(event_counter.load(Ordering::SeqCst), 2);

        // 5. Fail step 3
        updater.start_step(3, None);
        updater.fail_step(3, "Connection timeout to replica");
        assert_eq!(reader.failed_count(), 1);
        assert_eq!(reader.done_count(), 2);
        assert!(!reader.is_active());
        assert_eq!(event_counter.load(Ordering::SeqCst), 3);
        assert_eq!(*last_status.read().unwrap(), Some(StepStatus::Failed));
    }

    #[test]
    fn test_last_3_events_bounding() {
        let (updater, reader) = ProgressTracker::new_split("Multi-event test", &["Step 1"]);

        updater.add_event("Event 1: initialized");
        updater.add_event("Event 2: checkpoint taken");
        updater.add_event("Event 3: process spawned");
        updater.add_event("Event 4: socket connected");
        updater.add_event("Event 5: payload sent");

        let last_3 = reader.last_3_events();
        assert_eq!(last_3.len(), 3);
        assert_eq!(last_3[0], "Event 3: process spawned");
        assert_eq!(last_3[1], "Event 4: socket connected");
        assert_eq!(last_3[2], "Event 5: payload sent");
    }

    #[test]
    fn test_format_view_contains_done_current_remaining() {
        let (updater, reader) = ProgressTracker::new_split(
            "Refactor auth module",
            &["Inspect repository", "Draft changes", "Verify tests"],
        );

        updater.start_step(1, None);
        updater.complete_step(1, Some("Inspected repository cleanly"));
        updater.start_step(2, Some("Drafting code modifications"));

        let view = reader.format_view();
        assert!(view.contains("• Goal: \"Refactor auth module\""));
        assert!(view.contains("1 done / 1 current / 1 remaining (total: 3)"));
        assert!(view.contains("• Current: Step 2 (Draft changes)"));
        assert!(view.contains("• Recent Events:"));
        assert!(view.contains("Inspected repository cleanly"));
        assert!(view.contains("Drafting code modifications"));
    }

    #[test]
    fn test_convenience_constructors() {
        let (_, cu_reader) = ProgressTracker::for_computer_use("Open calculator", 5);
        assert_eq!(cu_reader.steps().len(), 5);
        assert!(cu_reader.steps()[0].name.contains("Observe & Execute"));

        let (_, bg_reader) = ProgressTracker::for_background_job("Index sqlite database");
        assert_eq!(bg_reader.steps().len(), 3);
        assert_eq!(bg_reader.steps()[1].name, "Execute Task Pipeline");

        let (_, mission_reader) = ProgressTracker::for_mission("Overnight feature build", 4);
        assert!(
            mission_reader.steps().is_empty(),
            "Mission tracker starts with 0 steps until numbered plan is parsed (D1)"
        );
        assert!(mission_reader.snapshot().total_unknown);
    }
}
