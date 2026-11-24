# Antigravity CLI (`agy`) & Gemini CLI Execution Contract Notes

Recorded from live inspection on this machine (`agy.exe` v1.5.14 at `D:\ADMIN\bin\agy.exe` and `gemini` v0.59.0 at `C:\Users\ADMIN\AppData\Roaming\npm\gemini.cmd`).

## 1. Antigravity CLI (`agy`) CLI Contract

### Non-Interactive Execution Flag
- Non-interactive flag: `--print <prompt>` (or alias `-p <prompt>` or `--prompt <prompt>`).
- Enforces non-interactive batch turnaround: runs a single prompt and prints response to stdout.
- Optional timeout flag: `--print-timeout <duration>` (e.g. `120s`). Default `0s` waits until completion.

### Output Formatting
- Flag: `--output-format <format>`
- Supported choices:
  - `text`: Plain text output to stdout (default).
  - `json`: Structured JSON containing execution metadata and response payload.
  - `stream-json`: NDJSON stream for turn-by-turn event streaming.

### Conversation & Session Resume
- Resume previous conversation: `--conversation <conversation_id>` (resumes by conversation UUID).
- Continue latest: `-c` or `--continue` (continues the most recent session).
- Mode selection: `--mode <accept-edits | auto | plan>` (sets execution mode).
- Tool approval: `--dangerously-skip-permissions` (auto-approves tool requests without prompt; only enabled when explicit user configuration allows).
- Directory scope: `--add-dir <directory>` (repeatable, bounds workspace access).

---

## 2. Gemini CLI (`gemini`) Headless Mode Contract

### Non-Interactive Execution Flag
- Non-interactive flag: `-p <prompt>` or `--prompt <prompt>`.
- Runs in headless mode with the provided prompt and terminates on completion.

### Output Formatting
- Flag: `-o <format>` or `--output-format <format>`.
- Supported choices:
  - `text`: Plain text stdout.
  - `json`: Structured JSON with session details and turn telemetry.
  - `stream-json`: Turn-by-turn stream.

### Session Resume & Worktree
- Resume session: `-r <session_index | "latest">` or `--resume <value>`.
- Manual session ID: `--session-id <uuid>`.
- Approval mode: `--approval-mode <default | auto_edit | yolo | plan>`.
  - Default for Ruby Mission Mode: `plan` (read-only tool policy).
  - Only upgraded to `auto_edit` if mission config explicitly enables write actions (`allow_destructive: false, allow_edits: true`).
  - `yolo` is strictly forbidden in unattended execution.

---

## 3. Ruby Process Execution & Safety Invariants
1. **Argv-Only Invariant**: All process invocations use `tokio::process::Command::new(program).args(&argv)` without `cmd.exe /c` or shell strings, eliminating shell command injection risks.
2. **Process Tree Termination**: On cancellation or kill switch trigger, `taskkill.exe /F /T /PID <pid>` or Win32 Job Object ensures the spawned process tree is killed immediately.
3. **Output Cap**: Stdout/stderr reading is capped at `max_output_bytes_per_step` (default 100 KB) using bounded buffer limits to prevent memory exhaustion.
4. **Timeouts**: Wall-clock timeout is enforced via `tokio::time::timeout`.
