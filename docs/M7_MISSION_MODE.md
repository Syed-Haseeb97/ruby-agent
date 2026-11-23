# Milestone M7: Mission Mode Architecture & Safety Specification

**Status**: Design Specification Only  
**Target Milestone**: M7 (Autonomous Overnight Development & Antigravity Agent Orchestration)  
**Security Boundary**: `ruby-policy` + CSPRNG Confirmation + %LOCALAPPDATA% Audit Logging  

---

## 1. System Overview

**Mission Mode** is Ruby's autonomous overnight execution engine designed for unattended multi-step development campaigns. It orchestrates coding tasks by invoking developer CLI tools (such as the `agy` CLI or subagent runners), capturing structured execution traces, parsing tool requests and outcomes, running unit test verification loops, and advancing toward a high-level goal without human intervention—under rigorous deterministic fail-safe boundaries.

```
       +-----------------------------------------------------------+
       |                  Mission Mode Supervisor                  |
       |  - Wall-Clock Cap (8h)             - Step Limit (50 max)  |
       |  - Stuck Detector (3x stall abort) - 1200ms Esc Kill Switch|
       +-----------------------------+-----------------------------+
                                     |
              +----------------------+----------------------+
              |                                             |
              v                                             v
+-----------------------------+               +-----------------------------+
|    ruby-policy Gating       |               | Structured Audit Logging    |
| - Read-only: Auto (in D:\)  |               | - %LOCALAPPDATA%\Ruby\logs  |
| - Write/Modify: Auto (in D:)|               |   \mission.jsonl            |
| - Destructive/Push: Refused |               | - S10 Secret Redaction      |
|   or paired token required  |               | - Tracing without prompts   |
+-----------------------------+               +-----------------------------+
              |                                             |
              +----------------------+----------------------+
                                     |
                                     v
       +-----------------------------------------------------------+
       |               Sandboxed Agent Execution                   |
       |  - Workspaces strictly on Drive D: (`D:\projects\...`)    |
       |  - Drive C: off-limits                                    |
       |  - Zero unverified OS mutations                           |
       +-----------------------------------------------------------+
```

---

## 2. Hard Execution Caps & Fail-Safe Mechanics

Unattended autonomy requires strict bounding conditions to prevent runaway loops, infinite billing burn, or disk exhaustion:

| Guardrail | Default Value | Hard Limit | Enforcement Action |
| :--- | :--- | :--- | :--- |
| **Wall-Clock Time Cap** | 8.0 hours ($28,800\text{ s}$) | 12.0 hours ($43,200\text{ s}$) | `SIGTERM` followed by `SIGKILL` to entire child process tree; state saved to `mission_state.json`. |
| **Step Limit** | 50 iterations | 100 iterations | Gracefully pauses loop in `needs_input` state; notifies paired Telegram client. |
| **Stuck Detector** | 3 consecutive failures | 3 consecutive stalls | If 3 identical tool invocations or compilation errors occur without state progress, the loop immediately halts with `STUCK_LOOP_DETECTED`. |
| **Emergency Kill Switch** | 1200 ms held `Esc` | Instantaneous | Low-level keyboard hook terminates runner immediately, releases OS hooks, and writes crash-dump breadcrumb. |

---

## 3. Security & Policy Gating (`ruby-policy`)

Mission Mode runs under an unattended policy profile derived from `ruby-policy`:

1. **Workspace Confinement**:
   - Execution is strictly restricted to designated project directories on **Drive D:** (`D:\projects\<target>`).
   - Any attempt to access, read, or write outside these project roots or touch **Drive C:** is blocked with `PathTraversalBlocked` / `PolicyDecision::Denied`.
2. **Autonomous vs Consequential Actions**:
   - **Allowed Automatically**: File reads, file edits within workspace bounds, running localized tests (`cargo test`, `pytest`, `npm test`), and git status/diff inspections.
   - **Denied or Blocked Unattended**: `git push`, branch deletion, production deployments, registry modifications, process kills outside the managed tree, or credential alterations.
   - In unattended overnight mode, any action flagged as `RequiresConfirmation` is **rejected by default** unless an explicit pre-signed session confirmation token was supplied by the user before launch.

---

## 4. Structured Audit Logging & Privacy Hygiene

All mission activities stream to structured NDJSON logs:
- **Location**: `%LOCALAPPDATA%\Ruby\logs\mission.jsonl` (never committed to git repositories).
- **Log Hygiene**:
  - All entries pass through `RedactedJsonLogger` before disk flush.
  - S10 patterns (Google API keys, GitHub PATs, bot tokens, AWS keys, private credentials) and invisible homoglyphs/evasion characters are completely scrubbed.
  - Transcripts, model prompts, and raw code outputs are classified as DATA, preventing indirect prompt injection from influencing policy decisions.

---

## 5. Stuck Detection Heuristic

To prevent repetitive spin-locks:
1. Every step computes a rolling SHA256 signature of `(command_argv, target_file, exit_code)`.
2. If `signature[t] == signature[t-1] == signature[t-2]`, the stuck counter reaches 3.
3. The supervisor transitions the mission status to `Failed(StuckDetected)` and captures:
   - Last 50 lines of compiler/test stderr.
   - The diff of uncommitted changes.
   - Notification dispatch to Telegram: `"Mission Mode aborted: stuck in loop attempting step X."`

---

## 6. Verification & Implementation Roadmap

- [ ] **M7.1**: Mission state machine (`MissionSupervisor`, `MissionConfig`, `MissionStatus`) in `crates/ruby-core`.
- [ ] **M7.2**: Process tree monitor and 1200ms `Esc` chord listener in `ruby-platform`.
- [ ] **M7.3**: Policy binding with non-interactive confirmation rejector in `ruby-policy`.
- [ ] **M7.4**: Unit tests covering time cap, step cap, stuck abort, and audit redaction with mock processes.
