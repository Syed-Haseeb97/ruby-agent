# Ruby Declarative Skills Design (Part 2.7 — Design Only, Not Built)

> **Status**: Design specification & risk analysis only. No code implementation in this round.

## 1. Proposed Declarative Format (`SKILL.md`)

Skills are loaded from a user-configured local directory (e.g., `%APPDATA%\Ruby\skills\<skill-name>\SKILL.md`), inspired by declarative agent skill manifests:

```markdown
---
name: morning-standup-prep
version: 1.0.0
description: Prepare daily standup context and start a 15-minute focus timer.
triggers:
  - "standup prep"
  - "prepare standup"
required_permissions:
  - read_briefing
  - set_alarm
  - launch_app:code
steps:
  - action: run_briefing
  - action: launch_app
    arg: code
  - action: set_alarm
    arg: "in 15 minutes standup"
sha256: "<pinned-digest>"
---

# Instructions
Optional natural-language formatting hints for how Ruby summarizes the output.
```

### Key Constraints
1. **No arbitrary code**: Skills cannot ship `.exe`, `.ps1`, `.bat`, `.py`, `.js`, or shell commands.
2. **Existing action vocabulary only**: Every `step.action` must map 1:1 to an already policy-checked Ruby action (`launch_app`, `open_system_settings`, `set_volume`, `media_control`, `set_alarm`, `run_briefing`, `speak`, etc.).
3. **No privilege escalation**: A skill step passes through the exact same `ruby-policy` evaluation, workspace confinement, denylist, and confirmation code flow as if the user typed it manually.

---

## 2. Threat Model: What Could Go Wrong with Third-Party Skills

| Threat | Mechanism | Impact |
|---|---|---|
| **Prompt / Action Injection** | Malicious text inside `SKILL.md` instructions convinces the LLM to invoke destructive actions or exfiltrate files. | Unauthorized file reads, Telegram sends, or process kills. |
| **Supply-Chain / Silent Mutation** | Auto-updating skill repository swaps a benign step (`read_briefing`) for a sensitive step (`send_file .env`). | Silent compromise after initial user trust. |
| **Permission Creep** | A skill labeled "timer" requests `launch_app` or `close_app` permissions the user didn't notice. | Unwanted app disruption or UI hijacking. |
| **Trigger Hijacking** | A third-party skill registers broad triggers like `"yes"`, `"ok"`, or `"good morning"`, intercepting built-in commands. | Denial of service or deceptive responses. |

---

## 3. Security & Review Flow Options

### Option A: Strict Allowlist + Per-Skill Interactive Approval + SHA-256 Pinning (Recommended)
1. **Discovery**: On startup or folder scan, Ruby parses `SKILL.md` YAML frontmatter without executing anything.
2. **Hash Pinning**: Ruby computes the SHA-256 of the `SKILL.md` file and stores `(skill_name, sha256, approved_permissions)` in SQLite.
3. **No Auto-Update**: Skills never auto-fetch or auto-reload from the internet. Any local file edit changes the SHA-256 and immediately marks the skill **Unverified / Disabled** until re-approved.
4. **Review UI**: Before enabling a new or modified skill, Settings displays:
   - Exact list of `steps` and `required_permissions`
   - Any trigger collisions with built-in commands or routines (built-ins always win)
   - Explicit **Approve & Pin Hash** button.
5. **Runtime**: Each step still executes through `ruby-policy` confirmation codes if it touches a dangerous/external boundary.

### Option B: Signed Manifests Only (PKI)
- Requires a central registry / developer signing keys. Overkill for local personal skills and adds key-management friction.

### Option C: Sandboxed WASM / Scripting Runtime
- Allows arbitrary logic but dramatically expands attack surface, capability-broker complexity, and debugging burden.

### Recommendation
Adopt **Option A** (Declarative-only + Per-Skill Approval + SHA-256 Pinning + Policy-Checked Steps) for Ruby's initial extensible skills system. It reuses Ruby's existing `Routine` execution engine and `ruby-policy` gates with zero arbitrary code execution risk.
