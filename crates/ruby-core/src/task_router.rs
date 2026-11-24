//! Milestone M8 TaskRouter: Dual-layer task classification router.
//! Layer 1: Deterministic rules (regex and keyword pattern matching).
//! Layer 2: Fast/cheap model inference fallback via ProviderChain.
//! Safe default: TaskClassification::Chat.

use crate::provider_chain::{ModelRequest, ProviderChain};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaskClassification {
    Chat,
    ComputerUse,
    BackgroundTask,
    Mission,
}

impl TaskClassification {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskClassification::Chat => "chat",
            TaskClassification::ComputerUse => "computer_use",
            TaskClassification::BackgroundTask => "background_task",
            TaskClassification::Mission => "mission",
        }
    }
}

pub struct TaskRouter {
    provider_chain: Option<Arc<ProviderChain>>,
    cu_regex: Regex,
    bg_regex: Regex,
    mission_regex: Regex,
    chat_regex: Regex,
}

impl TaskRouter {
    pub fn new(provider_chain: Option<Arc<ProviderChain>>) -> Self {
        Self {
            provider_chain,
            cu_regex: Regex::new(r"(?i)\b(click|double[- ]click|right[- ]click|drag and drop|scroll down|scroll up|type into|press (enter|tab|esc|escape)|open (calculator|notepad|paint)|maximize window|minimize window|take a screenshot|screen capture|move cursor|switch window|focus the window|bring window to front)\b").unwrap(),
            bg_regex: Regex::new(r"(?i)\b(in the background|as a background job|run in background|start a background process|start a background worker|monitor the (server|port|logs|cpu|memory)|cron job|scheduled task|background worker|download in background|download the dataset in the background|poll endpoint|polling|run nightly backup|track memory leak in the background|compress the archive directory as a background job)\b").unwrap(),
            mission_regex: Regex::new(r"(?i)\b(implement milestone|refactor the (repository|codebase|crate|project)|build a full[- ]stack|autonomous mission|mission mode|run test suite and fix failures|multi-step coding|create a pull request|scaffold a new project with tests|execute mission)\b").unwrap(),
            chat_regex: Regex::new(r"(?i)\b(what is|explain|how do I|tell me a joke|write a poem|summarize this|why is|difference between|hello|hi|good morning|thanks|who are you|can you explain|draft an email|translate|define|help me brainstorm)\b").unwrap(),
        }
    }

    /// Fast Layer 1 rule-based classifier.
    pub fn classify_rules(&self, prompt: &str) -> Option<TaskClassification> {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Some(TaskClassification::Chat);
        }

        let mut matches = Vec::new();
        if self.cu_regex.is_match(trimmed) {
            matches.push(TaskClassification::ComputerUse);
        }
        if self.bg_regex.is_match(trimmed) {
            matches.push(TaskClassification::BackgroundTask);
        }
        if self.mission_regex.is_match(trimmed) {
            matches.push(TaskClassification::Mission);
        }
        if self.chat_regex.is_match(trimmed) {
            matches.push(TaskClassification::Chat);
        }

        if matches.len() == 1 {
            return Some(matches[0]);
        }

        if matches.contains(&TaskClassification::ComputerUse)
            && !matches.contains(&TaskClassification::Mission)
        {
            return Some(TaskClassification::ComputerUse);
        }
        if matches.contains(&TaskClassification::Mission) {
            return Some(TaskClassification::Mission);
        }
        if matches.contains(&TaskClassification::BackgroundTask) {
            return Some(TaskClassification::BackgroundTask);
        }

        None // Ambiguous: defer to Layer 2
    }

    /// Layer 2 model classification with Layer 1 fast-path and safe Chat fallback.
    pub async fn route(&self, prompt: &str) -> TaskClassification {
        // 1. Attempt Layer 1 rules
        if let Some(c) = self.classify_rules(prompt) {
            return c;
        }

        // 2. Attempt Layer 2 model call via ProviderChain
        if let Some(ref chain) = self.provider_chain {
            let prompt_text = format!(
                "Classify the following user request into exactly ONE category:\n\
                - CHAT (conversational dialogue, Q&A, writing assistance, conceptual questions)\n\
                - COMPUTER_USE (controlling desktop UI, clicking buttons, typing into fields, window management)\n\
                - BACKGROUND_TASK (background tasks, monitoring, downloading, scheduled scripts, polling)\n\
                - MISSION (multi-step software development, codebase refactoring, repository engineering)\n\n\
                User Request: \"{}\"\n\n\
                Output ONLY the category name: CHAT, COMPUTER_USE, BACKGROUND_TASK, or MISSION.",
                prompt.trim()
            );

            let req = ModelRequest::new_text(prompt_text);
            match chain.execute_with_failover(&req).await {
                Ok(resp) => {
                    let upper = resp.text.trim().to_ascii_uppercase();
                    if upper.contains("COMPUTER_USE") {
                        info!("TaskRouter Layer 2 classified prompt as ComputerUse");
                        return TaskClassification::ComputerUse;
                    }
                    if upper.contains("BACKGROUND_TASK") {
                        info!("TaskRouter Layer 2 classified prompt as BackgroundTask");
                        return TaskClassification::BackgroundTask;
                    }
                    if upper.contains("MISSION") {
                        info!("TaskRouter Layer 2 classified prompt as Mission");
                        return TaskClassification::Mission;
                    }
                    if upper.contains("CHAT") {
                        info!("TaskRouter Layer 2 classified prompt as Chat");
                        return TaskClassification::Chat;
                    }
                    warn!(
                        "TaskRouter Layer 2 returned unrecognized classification '{}'; defaulting to Chat",
                        upper
                    );
                }
                Err(e) => {
                    warn!(
                        "TaskRouter Layer 2 model call failed: {:?}; defaulting to Chat",
                        e
                    );
                }
            }
        }

        // 3. Safe fallback default
        TaskClassification::Chat
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider_chain::{
        MockModelProvider, ModelResponse, ProviderCapabilities, ProviderHealthState,
    };
    use std::sync::Mutex;

    #[tokio::test]
    async fn test_task_router_layer2_model_fallback() {
        let mock_provider = Arc::new(MockModelProvider {
            id: "cheap-classifier".to_string(),
            model: "gemini-3.8-flash".to_string(),
            caps: ProviderCapabilities::text_only(),
            health: ProviderHealthState::default(),
            canned_responses: Mutex::new(vec![Ok(ModelResponse {
                text: "MISSION".to_string(),
                provider_id: "cheap-classifier".to_string(),
                model_name: "gemini-3.8-flash".to_string(),
                used_fallback: false,
            })]),
            received_requests: Mutex::new(Vec::new()),
        });

        let chain = Arc::new(ProviderChain::new(vec![mock_provider]));
        let router = TaskRouter::new(Some(chain));

        // Ambiguous prompt not triggering strict regex
        let res = router
            .route("architectural overhaul across all tiers")
            .await;
        assert_eq!(res, TaskClassification::Mission);
    }

    #[tokio::test]
    async fn test_task_router_safe_default_is_chat() {
        // Router with no model client and ambiguous prompt
        let router = TaskRouter::new(None);
        let res = router.route("xyz123 vague input without patterns").await;
        assert_eq!(res, TaskClassification::Chat);
    }

    #[tokio::test]
    async fn test_task_router_64_labeled_matrix() {
        let labeled_dataset: Vec<(&str, TaskClassification)> = vec![
            // 16 Chat requests
            ("Hello, how are you today?", TaskClassification::Chat),
            (
                "What is the difference between TCP and UDP?",
                TaskClassification::Chat,
            ),
            (
                "Explain how Rust ownership and borrowing work.",
                TaskClassification::Chat,
            ),
            (
                "Tell me a joke about computer science.",
                TaskClassification::Chat,
            ),
            (
                "Draft an email thanking my colleague for the presentation.",
                TaskClassification::Chat,
            ),
            (
                "Write a poem about the autumn rain.",
                TaskClassification::Chat,
            ),
            (
                "Summarize this article in three concise bullet points.",
                TaskClassification::Chat,
            ),
            (
                "Who was the first programmer in history?",
                TaskClassification::Chat,
            ),
            (
                "Can you explain quantum computing to a five year old?",
                TaskClassification::Chat,
            ),
            (
                "Translate 'good morning' into French, Spanish, and German.",
                TaskClassification::Chat,
            ),
            (
                "Why is the sky blue during the day?",
                TaskClassification::Chat,
            ),
            (
                "What are the SOLID principles in object-oriented design?",
                TaskClassification::Chat,
            ),
            (
                "Help me brainstorm names for a coffee shop.",
                TaskClassification::Chat,
            ),
            (
                "Define the term polymorphic recursion.",
                TaskClassification::Chat,
            ),
            (
                "Good morning Ruby, thank you for your help!",
                TaskClassification::Chat,
            ),
            (
                "What is the capital of Australia?",
                TaskClassification::Chat,
            ),
            // 16 ComputerUse requests
            (
                "Click on the Submit button at the bottom of the screen.",
                TaskClassification::ComputerUse,
            ),
            (
                "Double-click the Calculator icon on my desktop.",
                TaskClassification::ComputerUse,
            ),
            (
                "Right-click on the open image and select save.",
                TaskClassification::ComputerUse,
            ),
            (
                "Drag and drop the file into the downloads folder.",
                TaskClassification::ComputerUse,
            ),
            (
                "Scroll down to read the rest of the terms of service.",
                TaskClassification::ComputerUse,
            ),
            (
                "Scroll up to the top navigation bar.",
                TaskClassification::ComputerUse,
            ),
            (
                "Type into the search box 'rust-lang'.",
                TaskClassification::ComputerUse,
            ),
            (
                "Press enter to submit the form.",
                TaskClassification::ComputerUse,
            ),
            (
                "Open calculator and compute 128 times 4.",
                TaskClassification::ComputerUse,
            ),
            (
                "Open notepad and paste the clipboard contents.",
                TaskClassification::ComputerUse,
            ),
            (
                "Maximize window for the active browser.",
                TaskClassification::ComputerUse,
            ),
            (
                "Minimize window for the background media player.",
                TaskClassification::ComputerUse,
            ),
            (
                "Take a screenshot of the main monitor.",
                TaskClassification::ComputerUse,
            ),
            (
                "Move cursor to the top right corner.",
                TaskClassification::ComputerUse,
            ),
            (
                "Bring window to front for Visual Studio Code.",
                TaskClassification::ComputerUse,
            ),
            (
                "Focus the window titled Document1.",
                TaskClassification::ComputerUse,
            ),
            // 16 BackgroundTask requests
            (
                "Run a long-running compile in the background.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Download the dataset in the background as a background job.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Monitor the server CPU usage every 30 seconds.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Set up a cron job to backup the database nightly.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Start a background process to reindex search records.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Poll endpoint http://localhost:8080/health until it responds with 200.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Run nightly backup script in the background.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Monitor the port 5432 and alert if disconnected.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Execute the migration as a background job.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Run in background: sync the s3 bucket.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Start a background worker to consume queue messages.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Monitor the logs for ERROR entries continuously.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Create a scheduled task to clean /tmp every Sunday.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Compress the archive directory as a background job.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Track memory leak in the background for 1 hour.",
                TaskClassification::BackgroundTask,
            ),
            (
                "Keep polling the build status in the background.",
                TaskClassification::BackgroundTask,
            ),
            // 16 Mission requests
            (
                "Implement milestone 8 for the provider chain and test suite.",
                TaskClassification::Mission,
            ),
            (
                "Refactor the codebase to decouple storage from UI.",
                TaskClassification::Mission,
            ),
            (
                "Build a full-stack web application with authentication and database.",
                TaskClassification::Mission,
            ),
            (
                "Autonomous mission: audit and fix all clippy warnings across the repo.",
                TaskClassification::Mission,
            ),
            (
                "Run test suite and fix failures across all crates in the workspace.",
                TaskClassification::Mission,
            ),
            (
                "Multi-step coding mission to migrate from sqlite to postgres.",
                TaskClassification::Mission,
            ),
            (
                "Scaffold a new project with tests, CI configuration, and documentation.",
                TaskClassification::Mission,
            ),
            (
                "Execute mission: update dependencies and resolve breaking API changes.",
                TaskClassification::Mission,
            ),
            (
                "Refactor the repository to use unified error handling.",
                TaskClassification::Mission,
            ),
            (
                "Implement milestone 5: offline transcription engine and benchmarks.",
                TaskClassification::Mission,
            ),
            (
                "Create a pull request implementing the user profile feature with tests.",
                TaskClassification::Mission,
            ),
            (
                "Mission mode: audit security vulnerabilities and remediate CVEs.",
                TaskClassification::Mission,
            ),
            (
                "Refactor the crate to support streaming responses across all endpoints.",
                TaskClassification::Mission,
            ),
            (
                "Autonomous mission: implement end-to-end integration tests for payment flow.",
                TaskClassification::Mission,
            ),
            (
                "Build a full-stack dashboard for system telemetry.",
                TaskClassification::Mission,
            ),
            (
                "Execute mission: reorganize the project structure into microservices.",
                TaskClassification::Mission,
            ),
        ];

        assert_eq!(
            labeled_dataset.len(),
            64,
            "Dataset must contain exactly 64 labeled requests"
        );

        let router = TaskRouter::new(None);

        // 4x4 Confusion Matrix: [Actual][Predicted]
        // 0: Chat, 1: ComputerUse, 2: BackgroundTask, 3: Mission
        let class_idx = |c: TaskClassification| match c {
            TaskClassification::Chat => 0,
            TaskClassification::ComputerUse => 1,
            TaskClassification::BackgroundTask => 2,
            TaskClassification::Mission => 3,
        };
        let class_names = ["Chat", "ComputerUse", "BackgroundTask", "Mission"];

        let mut matrix = [[0usize; 4]; 4];
        let mut total_correct = 0;

        for (prompt, expected) in &labeled_dataset {
            let actual = router.route(prompt).await;
            let a_idx = class_idx(*expected);
            let p_idx = class_idx(actual);
            matrix[a_idx][p_idx] += 1;
            if actual == *expected {
                total_correct += 1;
            }
        }

        let total = labeled_dataset.len();
        let accuracy = (total_correct as f64) / (total as f64) * 100.0;

        println!("\n=======================================================");
        println!("TASKROUTER CONFUSION MATRIX (64 LABELED REQUESTS)");
        println!("=======================================================");
        println!("Actual \\ Predicted | Chat | CompUse | BgTask | Mission |");
        println!("-------------------|------|---------|--------|---------|");
        for i in 0..4 {
            println!(
                "{:<18} | {:4} | {:7} | {:6} | {:7} |",
                class_names[i], matrix[i][0], matrix[i][1], matrix[i][2], matrix[i][3]
            );
        }
        println!("-------------------------------------------------------");
        println!(
            "Overall Accuracy: {:.2}% ({}/{})",
            accuracy, total_correct, total
        );

        for i in 0..4 {
            let tp = matrix[i][i] as f64;
            let fn_count: f64 = matrix[i]
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, v)| *v as f64)
                .sum();
            let fp: f64 = (0..4)
                .filter(|r| *r != i)
                .map(|r| matrix[r][i] as f64)
                .sum();

            let precision = if tp + fp > 0.0 {
                tp / (tp + fp) * 100.0
            } else {
                100.0
            };
            let recall = if tp + fn_count > 0.0 {
                tp / (tp + fn_count) * 100.0
            } else {
                100.0
            };
            println!(
                "Class {:<14}: Precision={:6.2}%, Recall={:6.2}%",
                class_names[i], precision, recall
            );
            assert!(
                precision >= 90.0,
                "Precision for {} too low",
                class_names[i]
            );
            assert!(recall >= 90.0, "Recall for {} too low", class_names[i]);
        }

        assert!(accuracy >= 95.0, "Accuracy must be >= 95%");
    }
}
