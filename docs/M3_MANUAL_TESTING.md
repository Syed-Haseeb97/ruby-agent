# Milestone M3 Manual Verification Guide: Tools, MCP, Policy & Remote Hardening

**Tester**: Syed Haseeb Bukhari  
**Target Platform**: Windows 11 Desktop  
**Binary Location**: `D:\projects\ruby-agent`  
**Status**: `UNVERIFIED-ON-DEVICE` (Requires live physical hardware & phone verification; headless and mock-level unit tests passed)

---

## 1. Architectural Security Highlights

Milestone M3 implements strict fail-closed policy boundaries across all tool invocations and remote channels:
1. **Risk Classification**: Every tool call is categorized into `ReadOnly`, `Write`, `Destructive`, `ExternalNetwork`, or `Unknown` (default deny).
2. **Unified Confirmation Broker**: Write and Destructive tools generate a cryptographically secure 6-digit CSPRNG code (`100000..=999999`) with a 120-second TTL and 5-attempt brute-force lockout. Esc key or `/no` rejects immediately.
3. **Passive Data Framing**: Tool, web, file, and OCR outputs are wrapped in `[DATA_OUTPUT]` or `[SCREEN_DATA]` frames, never treated as executive prompt instructions.
4. **Managed Playwright MCP Sidecar**: Pinned to `@playwright/mcp@0.0.84`, using `--browser msedge` and an isolated profile directory (`%LOCALAPPDATA%\Ruby\playwright_profile`). Runs inside a Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) to eliminate orphan Node/Edge processes on shutdown or crash.
5. **Antigravity (`agy`) Bridge**: Argv-only execution of `gh pr list --repo <owner/repo>` and `agy --prompt <prompt>` with a 64 KB output cap and timeout enforcement.
6. **Hardened Telegram Remote**: Strict numeric allowlist (unknown senders dropped silently), rate limiting, pairing gate, and proactive "I'm stuck, what now?" failure notifications.

---

## 2. Test Setup

1. Configure required environment variables or credentials:
   ```powershell
   $env:GEMINI_API_KEY = "<YOUR_GEMINI_KEY>"
   $env:TELEGRAM_BOT_TOKEN = "<YOUR_TELEGRAM_BOT_TOKEN>" # optional for Telegram tests
   ```
2. Build and launch the desktop assistant:
   ```powershell
   cd D:\projects\ruby-agent
   cargo run -p ruby-desktop
   ```
3. Verify both the Floating Liquid Orb and Editorial Control Console (`#F5F3EE` warm paper canvas) appear cleanly.

---

## 3. Ordered Manual Verification Checklist

| Step # | Verification Item | Action & Expected Behavior | Result (PASS / FAIL) |
|---|---|---|---|
| **M3-01** | **ReadOnly Tool Gating** | In Console chat, request: *"Search my memories for tea preference"*.<br>• Policy classifies `memory::search_memories` as `ReadOnly`.<br>• Query executes immediately without confirmation code prompt.<br>• Result displays as structured passive data. | `[ ] PASS / [ ] FAIL` |
| **M3-02** | **Write Tool Confirmation Flow** | In Console chat, request: *"Store a new memory that my favorite editor is VS Code"*.<br>• Policy classifies `memory::store_memory` as `Write`.<br>• Assistant displays confirmation modal with a 6-digit code.<br>• Inputting the 6-digit code executes the storage.<br>• Stored fact is confirmed. | `[ ] PASS / [ ] FAIL` |
| **M3-03** | **Destructive Tool Confirmation & Count** | In Console chat, request: *"Wipe all my memories"*.<br>• Policy classifies `memory::wipe_all` as `Destructive`.<br>• Assistant displays confirmation prompt displaying the exact record count.<br>• Entering invalid code 5 times locks out and destroys the pending confirmation.<br>• Entering the correct code wipes memories and confirms deletion count. | `[ ] PASS / [ ] FAIL` |
| **M3-04** | **Esc Key Rejection** | Trigger any Write or Destructive action to open confirmation prompt, then press <kbd>Esc</kbd>.<br>• Action is immediately rejected.<br>• Pending confirmation is cancelled.<br>• Static denial notice appears in Console. | `[ ] PASS / [ ] FAIL` |
| **M3-05** | **Evasion Bypass Rejection** | Attempt calling tools with:<br>• Path traversal (`../../etc/passwd` or `..\secret.env`).<br>• ADS streams (`test.txt:stream`).<br>• Reserved devices (`COM1`, `NUL`).<br>• Homoglyphs (Cyrillic lookalikes or fullwidth dots).<br>• Verify all are rejected immediately by `ruby-policy` fail-closed checks. | `[ ] PASS / [ ] FAIL` |
| **M3-06** | **Playwright MCP Lazy Start** | Check Windows Task Manager before web browsing: no `msedge.exe` or `playwright` node process.<br>• In Console chat, request: *"Open https://news.ycombinator.com and read the top headline"*.<br>• Playwright sidecar starts lazily.<br>• Edge launches with isolated profile in `%LOCALAPPDATA%\Ruby\playwright_profile`.<br>• Output is returned capped at 64 KB. | `[ ] PASS / [ ] FAIL` |
| **M3-07** | **Playwright MCP Orphan Cleanup** | Send `/stop` or wait 5 minutes idle.<br>• Verify Playwright sidecar and all child `msedge.exe` and `node.exe` processes terminate completely via Windows Job Object.<br>• Zero orphan background browser processes remain. | `[ ] PASS / [ ] FAIL` |
| **M3-08** | **Antigravity Bridge: Open PRs** | In Console, trigger: *"Check open PRs for Syed-Haseeb97/ruby-agent"*.<br>• Policy classifies `agy::open_prs` as `ReadOnly`.<br>• Validates repo syntax against `^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$`.<br>• Runs argv-only `gh pr list --repo Syed-Haseeb97/ruby-agent --limit 10`.<br>• Output capped at 64 KB and formatted as passive data. | `[ ] PASS / [ ] FAIL` |
| **M3-09** | **Antigravity Bridge: Prompt Confirmation** | In Console, request: *"Run prompt 'audit security' in Antigravity"*.<br>• Policy classifies `agy::run_prompt` as `Write`.<br>• Requires 6-digit confirmation code.<br>• After approval, runs argv-only `agy --prompt "audit security"`. | `[ ] PASS / [ ] FAIL` |
| **M3-10** | **Telegram Silent Drop of Unknown Senders** | From an unauthenticated Telegram account, send `"hello"` or `/status` to the bot.<br>• Bot produces ZERO response.<br>• Message is dropped silently without leaking pairing state. | `[ ] PASS / [ ] FAIL` |
| **M3-11** | **Telegram Proactive Failure Alert** | When Ruby encounters a critical error or stuck loop:<br>• `notify_stuck_or_failed` sends proactive alert to Haseeb's phone:<br>  `⚠️ [Ruby Alert] I'm stuck or encountered a failure during <context>: <details>. What would you like me to do next?`<br>• Secrets and tokens in error message are strictly redacted. | `[ ] PASS / [ ] FAIL` |
| **M3-12** | **Telegram Risky Action Phone Confirmation** | From paired phone, issue a sensitive command (e.g. `/screen`).<br>• Bot responds: `⚠️ Confirm remote screen capture? Reply /yes <code> or /no`.<br>• Replying `/yes <code>` authorizes execution.<br>• Replying `/no` or invalid code rejects immediately. | `[ ] PASS / [ ] FAIL` |
