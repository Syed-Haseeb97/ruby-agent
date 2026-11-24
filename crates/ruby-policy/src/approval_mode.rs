//! Milestone M8: Approval Modes & Tool Confirmation Policy (borrowed from Gemini CLI).
//!
//! Provides the 4 core approval modes:
//! - `Default`: Prompts for confirmation on mutating actions, auto-approves read-only tools.
//! - `AutoEdit`: Auto-approves safe file edits within the allowed workspace, prompts for shell/network.
//! - `Plan`: Strictly read-only; blocks any mutating, destructive, or execution tools.
//! - `Yolo`: Auto-approves all actions, strictly gated behind an active sandbox requirement.

use crate::PolicyError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ApprovalMode {
    #[default]
    Default,
    AutoEdit,
    Plan,
    Yolo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolActionClass {
    ReadOnly,
    FileEdit,
    ShellExecution,
    Network,
    Destructive,
}

/// Evaluates whether a tool execution requires user confirmation, is auto-approved, or is blocked.
/// Returns Ok(true) if confirmation is required.
/// Returns Ok(false) if auto-approved.
/// Returns Err(PolicyError) if blocked by policy.
pub fn evaluate_tool_approval(
    mode: ApprovalMode,
    action_class: ToolActionClass,
    is_sandboxed: bool,
) -> Result<bool, PolicyError> {
    match mode {
        ApprovalMode::Plan => {
            if action_class == ToolActionClass::ReadOnly {
                Ok(false) // Read-only tools proceed without prompt
            } else {
                Err(PolicyError::ToolBlocked(
                    "Plan mode is strictly read-only; mutating or execution tool is blocked".into(),
                ))
            }
        }
        ApprovalMode::AutoEdit => {
            match action_class {
                ToolActionClass::ReadOnly | ToolActionClass::FileEdit => Ok(false),
                ToolActionClass::Destructive => Err(PolicyError::ToolBlocked(
                    "Destructive action is blocked in AutoEdit mode".into(),
                )),
                ToolActionClass::ShellExecution | ToolActionClass::Network => Ok(true), // Prompts user
            }
        }
        ApprovalMode::Yolo => {
            if !is_sandboxed {
                return Err(PolicyError::PermissionDenied(
                    "YOLO mode strictly requires an active isolated sandbox environment".into(),
                ));
            }
            if action_class == ToolActionClass::Destructive {
                return Err(PolicyError::ToolBlocked(
                    "Destructive system-level actions are prohibited even in YOLO mode".into(),
                ));
            }
            Ok(false) // Auto-approved within sandbox
        }
        ApprovalMode::Default => {
            match action_class {
                ToolActionClass::ReadOnly => Ok(false),
                ToolActionClass::Destructive => Err(PolicyError::ToolBlocked(
                    "Destructive action is blocked by default policy".into(),
                )),
                ToolActionClass::FileEdit
                | ToolActionClass::ShellExecution
                | ToolActionClass::Network => Ok(true), // Prompts user
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plan_mode_allows_read_only_and_blocks_edits() {
        assert!(
            !evaluate_tool_approval(ApprovalMode::Plan, ToolActionClass::ReadOnly, false).unwrap(),
            "Read-only tool must be auto-approved in Plan mode"
        );

        let edit_res = evaluate_tool_approval(ApprovalMode::Plan, ToolActionClass::FileEdit, false);
        assert!(edit_res.is_err(), "FileEdit must be blocked in Plan mode");

        let shell_res =
            evaluate_tool_approval(ApprovalMode::Plan, ToolActionClass::ShellExecution, false);
        assert!(
            shell_res.is_err(),
            "ShellExecution must be blocked in Plan mode"
        );
    }

    #[test]
    fn test_auto_edit_mode_auto_approves_edits_and_prompts_shell() {
        assert!(
            !evaluate_tool_approval(ApprovalMode::AutoEdit, ToolActionClass::FileEdit, false)
                .unwrap(),
            "FileEdit must be auto-approved in AutoEdit mode"
        );

        assert!(
            evaluate_tool_approval(
                ApprovalMode::AutoEdit,
                ToolActionClass::ShellExecution,
                false
            )
            .unwrap(),
            "ShellExecution must require confirmation in AutoEdit mode"
        );

        let dest_res =
            evaluate_tool_approval(ApprovalMode::AutoEdit, ToolActionClass::Destructive, false);
        assert!(
            dest_res.is_err(),
            "Destructive must be blocked in AutoEdit mode"
        );
    }

    #[test]
    fn test_yolo_mode_requires_sandbox() {
        // Without sandbox: must fail
        let unsandboxed =
            evaluate_tool_approval(ApprovalMode::Yolo, ToolActionClass::FileEdit, false);
        assert!(unsandboxed.is_err());
        assert!(matches!(
            unsandboxed.unwrap_err(),
            PolicyError::PermissionDenied(_)
        ));

        // With sandbox: auto-approves
        let sandboxed = evaluate_tool_approval(ApprovalMode::Yolo, ToolActionClass::FileEdit, true);
        assert!(!sandboxed.unwrap());
    }

    #[test]
    fn test_default_mode_prompts_edits_and_allows_reads() {
        assert!(
            !evaluate_tool_approval(ApprovalMode::Default, ToolActionClass::ReadOnly, false)
                .unwrap()
        );
        assert!(
            evaluate_tool_approval(ApprovalMode::Default, ToolActionClass::FileEdit, false)
                .unwrap()
        );
        assert!(evaluate_tool_approval(
            ApprovalMode::Default,
            ToolActionClass::ShellExecution,
            false
        )
        .unwrap());
    }
}
