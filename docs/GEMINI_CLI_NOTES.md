# Gemini CLI Architecture Analysis & Ruby Assistant Borrowings

**Upstream Repository:** `https://github.com/google-gemini/gemini-cli`  
**License:** Apache-2.0  
**Pinned Commit SHA:** `03862c4164844c6cf8063b4cc48546ec1609cf2e`  
**Inspected Date:** 2026-11-24  

---

## NOTICE (Apache-2.0)
This project incorporates architectural patterns, safety invariants, and policy concepts adapted from Google's Gemini CLI (`@google/gemini-cli`), licensed under the Apache License, Version 2.0.
Copyright (c) 2024-2026 Google LLC.

---

## Detailed Gap Analysis & Implementation Log

### a) Browser-Agent Safety Defaults
- **What Gemini CLI Does (`packages/core/src/policy/` & browser subagent docs):**
  - Restricts navigation to an allowed-domains whitelist or prompts when crossing origin boundaries.
  - Enforces a hard maximum actions per task budget (default: 100 actions) to prevent runaway loops.
  - Strictly blocks dangerous and internal URL schemes: `file:`, `javascript:`, `data:`, `chrome://settings`, `chrome://password-manager`, `edge://settings`, `about:config`.
  - Enforces mandatory user confirmation (`always-confirm`) on sensitive form fills (logins, password inputs, payments).
- **What Ruby Did Before M8:**
  - Ruby had Playwright MCP sidecar integration (`crates/ruby-mcp/src/playwright.rs`) with basic SSRF IP filtering, but lacked domain allowlisting, action-count budgeting, and scheme-level denylists.
- **The Gap:**
  - A compromised or misaligned browser agent could navigate to local file URLs (`file:///C:/...`) or browser settings/password manager pages, or exceed action limits in an infinite click loop.
- **What Was Implemented in M8:**
  - Added `ruby-policy::BrowserSafetyPolicy` (`crates/ruby-policy/src/browser_policy.rs`):
    - `validate_url`: Blocks `file:`, `javascript:`, `data:`, `chrome://`, `edge://`, `about:`, `brave://`, and credential/password internal pages. Enforces domain allowlists.
    - `record_action_step`: Enforces `max_actions_per_task` (default: 100) and returns `PermissionDenied` if exceeded.
    - `requires_confirmation_for_action`: Flags form fills, inputs, uploads, and submissions for confirmation.
    - Tested by 4 unit tests in `ruby-policy`.

---

### b) Git Checkpointing & Rollback
- **What Gemini CLI Does (`packages/core/src/` worktree & checkpointing):**
  - Isolates execution using Git worktrees (`--worktree`) or takes snapshot commits before mutating steps so developers can cleanly revert failed turns.
- **What Ruby Did Before M8:**
  - Ruby checked allowed roots on Drive D:, but if an unattended step made unwanted modifications, there was no automatic snapshot or rollback mechanism.
- **The Gap:**
  - Unattended overnight mission steps that broke code required manual developer intervention to revert.
- **What Was Implemented in M8:**
  - Added `ruby-core::CheckpointManager` (`crates/ruby-core/src/checkpoint.rs`):
    - `take_snapshot`: Uses an isolated temporary index (`GIT_INDEX_FILE`), `git write-tree`, and `git commit-tree` to capture worktree state non-destructively under `refs/ruby/checkpoints/<id>`, never mutating the real index or moving HEAD.
    - `rollback_last_step`: Restores the repository via `git restore --source=<sha> --worktree --staged -- .` and `git clean -fd` (respecting `.gitignore`), never calling `git reset --hard` and preserving HEAD.
    - Tested by integration tests `test_checkpoint_and_rollback_on_temp_repo` and `test_checkpoint_manager_temp_index_and_uncommitted_untracked_and_ignored_files`.

---

### c) Trusted Folders + Per-Folder Context (`RUBY.md`)
- **What Gemini CLI Does (`packages/cli/src/config/`, `GEMINI.md`):**
  - Checks if the current workspace is trusted (`--skip-trust` / workspace trust dialog).
  - Loads project instructions from `GEMINI.md` only for trusted workspaces. Untrusted workspaces ignore project instruction files to prevent prompt injection.
- **What Ruby Did Before M8:**
  - Ruby loaded a global system prompt (`system_prompt.txt`), but lacked per-project instruction files and folder trust gating.
- **The Gap:**
  - Untrusted directories (e.g. downloaded zip archives or untrusted git repos) could smuggle prompt injection instructions.
- **What Was Implemented in M8:**
  - Added `ruby-config::project_context` (`crates/ruby-config/src/project_context.rs`):
    - `is_folder_trusted`: Verifies folder residency against configured allowed roots and rejects sensitive system paths.
    - `load_project_instructions`: Loads `RUBY.md` if and only if `is_trusted` is `true`. Untrusted folders return `None` and log a security warning.
    - Tested by 3 unit tests in `ruby-config`.

---

### d) Policy Engine & Approval Modes
- **What Gemini CLI Does (`packages/core/src/policy/policy-engine.ts`):**
  - Supports 4 approval modes:
    - `default`: Prompts on write/shell/external actions.
    - `auto_edit`: Auto-approves safe file edits in workspace; prompts for shell/network.
    - `plan`: Read-only mode where mutating tools are strictly disabled.
    - `yolo`: Auto-approves all actions without prompting (requires active sandbox).
- **What Ruby Did Before M8:**
  - Ruby had `UnifiedConfirmationManager` using 6-digit codes, but all actions were treated identically without distinct approval modes.
- **The Gap:**
  - In plan/inspection mode, the model could attempt file edits; during routine edits, developers were prompted for every single file edit.
- **What Was Implemented in M8:**
  - Added `ruby-policy::approval_mode` (`crates/ruby-policy/src/approval_mode.rs`):
    - `ApprovalMode::{Default, AutoEdit, Plan, Yolo}`
    - `ToolActionClass::{ReadOnly, FileEdit, ShellExecution, Network, Destructive}`
    - `evaluate_tool_approval`: Correctly auto-approves read-only actions, gates edits under AutoEdit, blocks mutating actions in Plan mode, and enforces sandbox isolation for YOLO mode.
    - Tested by 4 unit tests in `ruby-policy`.

---

### e) Extension & MCP Manifest
- **What Gemini CLI Does:**
  - Defines `gemini.extension.json` for managing skills, commands, and MCP servers.
- **Ruby Implementation:**
  - Authored comprehensive architectural specification in `docs/RUBY_EXTENSIONS.md` covering schema, lifecycle, Drive D: confinement, and security boundaries.

---

### f) Context & Token Handling (Conversation Compression)
- **What Gemini CLI Does (`packages/core/src/agents/local-executor.ts`):**
  - `ChatCompressionService`: Triggers when conversation history exceeds token thresholds (e.g. 50% budget), keeping the most recent K turns verbatim and compressing older turns into a structured summary turn (`[Prior conversation summary]`).
- **What Ruby Did Before M8:**
  - Appended all messages unbounded into history until model context limit.
- **What Was Implemented in M8:**
  - Added `compress_conversation_history` (`crates/ruby-core/src/chat.rs`):
    - Evaluates history length. When exceeding `max_turns`, retains the latest `keep_recent_turns` verbatim and condenses preceding messages into a clean `[Prior conversation summary]` system message.
    - Tested by unit test `test_compress_conversation_history`.

---

### f) Workstation Checkpointing & Remote Push Protection
- **Architecture & Invariant:**
  - `CheckpointManager` records non-destructive step snapshots into Git references stored under `refs/ruby/checkpoints/<step_id>`.
  - **CRITICAL SECURITY REQUIREMENT:** These checkpoint references are strictly workstation-local and ephemeral. They **MUST NEVER** be pushed to remote repositories (`git push --all` or `git push origin refs/ruby/*`).
  - Rollback applies `git restore --source=<sha> --worktree -- .` and cleans untracked files with `git clean -fd`. It strictly does **NOT** stage the real index, ensuring local staging changes remain separate.
  - Automatic rollback on mission step failure is configurable via `MissionConfig::auto_rollback_on_failure` (default: `true`).
