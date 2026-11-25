# Ruby Merge Plan & Local Backup Instructions (Part D)

> **Rule**: Do NOT merge into `main` and do NOT push to any remote until Haseeb completes on-device verification.

---

## 1. Branch Order & Ancestry Analysis

Linear ancestry verified via `git merge-base --is-ancestor`:
1. `main` (base)
2. `m2-wip` (ancestor: `main` -> `True`)
3. `m3-wip` (ancestor: `m2-wip` -> `True`)
4. `m4-wip` (ancestor: `m3-wip` -> `True`)
5. `m5-wip` (ancestor: `m4-wip` -> `True`)
6. `m6-wip` (ancestor: `m5-wip` -> `True`)
7. `m7-wip` (ancestor: `m6-wip` -> `True`)
8. `m8-wip` (ancestor: `m7-wip` -> `True`, includes M0/M1 fix, Alarms+Briefing, Jarvis Capabilities, Round 3 Leftovers/Reliability/Perf)

### Replay into `integration`
- Created `integration` from `main` and replayed `m2-wip`, `m3-wip`, `m4-wip`, `m5-wip`, `m6-wip`, `m7-wip`, `m8-wip` in order.
- **Conflicts found**: None (strictly linear ancestry chain, fast-forward replay).
- **Tests before/after**:
  - `m8-wip` & `integration` share the exact same final tree and pass `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `vitest`, and `gitleaks`.

---

## 2. Mandatory On-Device Gate Before Touching `main`

Before `main` is updated from `integration`, Haseeb must verify on physical hardware (`i5-8250U / 16 GB / MX130 / Windows 11`):
1. **M0 Orb**: No white box, 72x72 default size, smooth drag + 200ms snap to nearest work-area corner, non-focus-stealing click, Thinking spin animation reliable, Orb Preview & Test Voice produce real audio.
2. **M1 Dictation**: `Ctrl+Win` hold & double-tap in Notepad/Console transcribe cleanly without hallucination, clipboard restored after paste, Esc cancels cleanly.
3. **Alarms & Briefing**: 10s test alarm rings via `rodio` + toast + Dismiss/Snooze; Google OAuth / IMAP briefing runs read-only.
4. **Round 3 Checklist** (`docs/ROUND3_CHECKLIST.md`): Single instance focus, Windows startup toggle across reboot, `/doctor` & `/do` & plan-first `/mission` on Telegram, and `scripts/measure_perf.ps1` meeting idle CPU (<2%) / RAM (<250 MB) / orb (<4% of 1 core) targets.

---

## 3. Local Backup Instructions (D3)

Keep backups local on Drive D: (or a private repo **only if Haseeb explicitly decides to**; **never push `refs/ruby/*`**):

```powershell
# Create a full verifiable git bundle of all local branches on Drive D:
cd D:\projects\ruby-agent
git bundle create D:\backup\ruby-agent-all.bundle main m2-wip m3-wip m4-wip m5-wip m6-wip m7-wip m8-wip integration
git bundle verify D:\backup\ruby-agent-all.bundle
```
