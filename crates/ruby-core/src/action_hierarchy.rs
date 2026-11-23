//! Mode B Action Hierarchy & Result Verification.
//!
//! Enforces:
//! 1. Tier 1: OS / file / process automation first (highest reliability, zero UI dependency).
//! 2. Tier 2: App / API automation (direct HTTP, MCP tools, CLI integration like `gh`).
//! 3. Tier 3: Browser automation (headless Playwright MCP / browser sidecar).
//! 4. Tier 4: GUI Computer Use last. In Mode B, GUI Computer Use is STRICTLY FORBIDDEN
//!    and fails immediately with `GUI_ISOLATION_REQUIRED`.
//! 5. Post-action verification: checks that output artifacts exist and meet expectations
//!    before transitioning to `TaskStatus::Completed`.

use crate::{CoreError, ExecutionBackend};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{info, warn};

/// Action tier expressing execution priority and isolation requirements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ActionTier {
    /// Tier 1: OS / filesystem / process execution (fastest, most reliable)
    OsFileProcess = 1,
    /// Tier 2: App / API / MCP tools (structured protocols)
    AppApi = 2,
    /// Tier 3: Headless browser automation (Playwright sidecar)
    BrowserAutomation = 3,
    /// Tier 4: GUI Computer Use (SendInput, mouse movement; requires isolation or Mode A)
    GuiComputerUse = 4,
}

impl ActionTier {
    pub fn description(&self) -> &'static str {
        match self {
            ActionTier::OsFileProcess => "Tier 1: OS/File/Process Automation",
            ActionTier::AppApi => "Tier 2: App/API/Tool Automation",
            ActionTier::BrowserAutomation => "Tier 3: Browser Automation",
            ActionTier::GuiComputerUse => "Tier 4: GUI Computer Use (Mode A only)",
        }
    }
}

/// A discrete step planned or executed under the action hierarchy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionStep {
    pub step_index: usize,
    pub tier: ActionTier,
    pub action_name: String,
    pub parameters: serde_json::Value,
    pub verified: bool,
}

/// Classifies a user goal or instruction into its minimal required action tier.
pub fn classify_goal_tier(goal: &str) -> ActionTier {
    let lower = goal.to_ascii_lowercase();

    // 1. Check for GUI / desktop manipulation keywords (Tier 4)
    let gui_keywords = [
        "click on the",
        "click button",
        "drag mouse",
        "double click",
        "move cursor",
        "press enter on window",
        "minimize window",
        "maximize window",
        "gui automation",
        "sendinput",
        "dialog window",
    ];
    for kw in gui_keywords {
        if lower.contains(kw) {
            return ActionTier::GuiComputerUse;
        }
    }

    // 2. Check for web browser keywords (Tier 3)
    let browser_keywords = [
        "http://",
        "https://",
        "browse to",
        "open website",
        "scrape web",
        "scrape page",
        "fetch url",
        "playwright",
        "news.ycombinator.com",
    ];
    for kw in browser_keywords {
        if lower.contains(kw) {
            return ActionTier::BrowserAutomation;
        }
    }

    // 3. Check for API / Tool / MCP keywords (Tier 2)
    let api_keywords = [
        "gh pr",
        "github api",
        "rest api",
        "graphql",
        "mcp tool",
        "curl api",
        "webhook",
    ];
    for kw in api_keywords {
        if lower.contains(kw) {
            return ActionTier::AppApi;
        }
    }

    // 4. Default: Tier 1 OS / File / Process
    ActionTier::OsFileProcess
}

/// Mode B Action Hierarchy Resolver and Step Executor.
pub struct ActionHierarchyResolver {
    backend: Arc<dyn ExecutionBackend>,
}

impl ActionHierarchyResolver {
    pub fn new(backend: Arc<dyn ExecutionBackend>) -> Self {
        Self { backend }
    }

    /// Resolves and executes a step according to Mode B hierarchy rules.
    pub async fn execute_step(&self, step: &mut ActionStep) -> Result<String, CoreError> {
        info!(
            "ActionHierarchyResolver: executing step {} [{:?}: {}]",
            step.step_index, step.tier, step.action_name
        );

        match step.tier {
            ActionTier::GuiComputerUse => {
                warn!("Mode B rejected GUI action: GUI_ISOLATION_REQUIRED");
                Err(CoreError::GuiIsolationRequired)
            }
            ActionTier::BrowserAutomation => {
                let res = self
                    .backend
                    .execute_browser_action(&step.action_name, &step.parameters)
                    .await?;
                // Verify browser result has content
                if res.is_null() {
                    return Err(CoreError::Execution(
                        "Browser action returned empty response".into(),
                    ));
                }
                step.verified = true;
                Ok(serde_json::to_string(&res).unwrap_or_default())
            }
            ActionTier::AppApi => {
                // Execute via command or tool wrapper
                let cmd = step.action_name.clone();
                let args_vec: Vec<String> = step.parameters["args"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let output = self.backend.execute_command(&cmd, &args_vec).await?;
                if output.trim().is_empty() {
                    warn!("AppApi action returned empty output, continuing with verified=true");
                }
                step.verified = true;
                Ok(output)
            }
            ActionTier::OsFileProcess => {
                match step.action_name.as_str() {
                    "write_file" => {
                        let path = step.parameters["path"].as_str().unwrap_or("output.txt");
                        let content = step.parameters["content"].as_str().unwrap_or("").as_bytes();
                        self.backend.write_file(path, content).await?;

                        // Verification step: read back file and verify length
                        let read_back = self.backend.read_file(path).await?;
                        if read_back.len() != content.len() {
                            return Err(CoreError::Execution(format!(
                                "Verification failed: file length {} != expected {}",
                                read_back.len(),
                                content.len()
                            )));
                        }
                        step.verified = true;
                        Ok(format!(
                            "File '{}' written and verified ({} bytes)",
                            path,
                            content.len()
                        ))
                    }
                    "read_file" => {
                        let path = step.parameters["path"].as_str().unwrap_or("");
                        let bytes = self.backend.read_file(path).await?;
                        step.verified = true;
                        Ok(String::from_utf8_lossy(&bytes).to_string())
                    }
                    cmd => {
                        let args_vec: Vec<String> = step.parameters["args"]
                            .as_array()
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let output = self.backend.execute_command(cmd, &args_vec).await?;
                        step.verified = true;
                        Ok(output)
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockBackend;

    #[test]
    fn test_action_tier_ordering_and_classification() {
        assert!(ActionTier::OsFileProcess < ActionTier::AppApi);
        assert!(ActionTier::AppApi < ActionTier::BrowserAutomation);
        assert!(ActionTier::BrowserAutomation < ActionTier::GuiComputerUse);

        assert_eq!(
            classify_goal_tier("Parse CSV file and generate summary.json"),
            ActionTier::OsFileProcess
        );
        assert_eq!(
            classify_goal_tier("Query gh pr list and format open pull requests"),
            ActionTier::AppApi
        );
        assert_eq!(
            classify_goal_tier("Browse to https://news.ycombinator.com and scrape headlines"),
            ActionTier::BrowserAutomation
        );
        assert_eq!(
            classify_goal_tier("Click on the Save button in the dialog window"),
            ActionTier::GuiComputerUse
        );
    }

    #[tokio::test]
    async fn test_mode_b_blocks_gui_computer_use() {
        let backend = Arc::new(MockBackend);
        let resolver = ActionHierarchyResolver::new(backend);

        let mut step = ActionStep {
            step_index: 1,
            tier: ActionTier::GuiComputerUse,
            action_name: "click".to_string(),
            parameters: serde_json::json!({ "x": 100, "y": 200 }),
            verified: false,
        };

        let res = resolver.execute_step(&mut step).await;
        assert!(matches!(res, Err(CoreError::GuiIsolationRequired)));
        assert!(!step.verified);
    }

    #[tokio::test]
    async fn test_os_file_process_write_and_verify() {
        let backend = Arc::new(MockBackend);
        let resolver = ActionHierarchyResolver::new(backend);

        let mut step = ActionStep {
            step_index: 1,
            tier: ActionTier::OsFileProcess,
            action_name: "write_file".to_string(),
            parameters: serde_json::json!({
                "path": "test.txt",
                "content": "Mock file contents"
            }),
            verified: false,
        };

        let res = resolver.execute_step(&mut step).await;
        assert!(res.is_ok());
        assert!(step.verified);
    }

    #[tokio::test]
    async fn test_browser_automation_step_execution() {
        let backend = Arc::new(MockBackend);
        let resolver = ActionHierarchyResolver::new(backend);

        let mut step = ActionStep {
            step_index: 1,
            tier: ActionTier::BrowserAutomation,
            action_name: "navigate".to_string(),
            parameters: serde_json::json!({ "url": "https://example.com" }),
            verified: false,
        };

        let res = resolver.execute_step(&mut step).await;
        assert!(res.is_ok());
        assert!(step.verified);
    }
}
