# Ruby Alarms & Morning Briefing Report

## Summary of Implementation

### Part 1: Real Alarms & Reminders
- **`LocalAction::SetReminder` replaced** (`crates/ruby-actions/src/lib.rs`): Now invokes a registered `ReminderSchedulerFn` hook backed by `SharedScheduler`, persisting alarms/reminders in SQLite rather than returning a dummy string.
- **Natural Language Parsing (`crates/ruby-core/src/alarms.rs`)**: Parses English, Hinglish, and Tamil-English (`"set an alarm for 4 pm"`, `"wake me at 6:30"`, `"remind me in 20 minutes to drink water"`, `"kal subah 7 am alarm lagao"`, `"nalai 7 am alarm vai"`), resolves against local timezone (`Asia/Kolkata +05:30` default / Windows local offset), rolls past-today times to tomorrow, asks once on ambiguous input, and supports `Once | Daily | Weekdays` repeat rules.
- **SQLite Persistence & Shared Scheduler (`crates/ruby-memory/src/lib.rs`, `crates/ruby-core/src/alarms.rs`)**: Alarms (`id`, `label`, `fire_at_utc`, `repeat_rule`, `status`, `created_at`) survive restarts. On startup, `check_missed_alarms_on_startup()` reports missed alarms (`"You missed the 4:00 PM alarm"`).
- **Sound, Toast, Orb & Controls**: Bundled 16 kHz PCM WAV chime plays in a loop via `rodio` (`AlarmAudioController`, independent of TTS) with a 2-minute auto-stop, Windows toast notification, static Orb attention state (`OperationalState::Acting`, no pulsing/blinking), TTS label announcement, and Dismiss / Snooze (5m, 10m) controls.
- **Telegram**: Added `/alarms` and `/cancel_alarm <id>` in `crates/ruby-remote/src/telegram/mod.rs`.
- **Power/Sleep Disclosure**: Alarms will NOT fire while the laptop is asleep or shut down unless a Windows wake timer is configured. Optional Windows Task Scheduler wake-timer (`configure_windows_wake_timer`) is OFF by default and documented in Settings.
- **Settings**: Added **"Test alarm in 10 seconds"** button and Windows wake-timer toggle.

### Part 2: Morning Briefing
- **Read-Only Sources (`crates/ruby-core/src/briefing/`)**:
  - Google OAuth 2.0 (Loopback + PKCE `S256`, strictly `gmail.readonly`, `calendar.readonly`, `tasks.readonly`) storing tokens in Windows Credential Manager (`keyring`). Detects `invalid_grant` (e.g. 7-day Testing app expiry) and surfaces `"Re-connect Gmail"` while documenting how to publish to `"In production"`.
  - Gmail REST (`unread + last 24h`, capped at 100/account, HTML stripped, quotes removed, truncated to 1500 chars), Google Calendar (today + tomorrow, conflicts & tight gaps), Google Tasks, Generic IMAP over TLS (`native-tls`, app password in keyring), Local Ruby To-Dos (`todos` SQLite table), and `OutlookProviderStub` (stubbed).
- **Untrusted-Data Classifier & Safety (`classifier.rs`)**: Batched calls through `ProviderChain` with NO tools/actions, `<untrusted_email_data>` delimiters, JSON schema validation + heuristic fallback, prompt-injection detection (`suspicious_injection`), OTP redaction (`"There is a verification/security email."`), learned importance rules (`briefing_rules` table), and zero email-body logging.
- **Report, Cache, Delta & Follow-Ups (`report.rs`)**: Ordered 1..6 (`Top priorities`, `Today's schedule`, `Needs a reply`, `Deadlines & tasks`, `Alarms set for today`, `Everything else`), 10-minute cache, `"anything new since the briefing"` delta, `"read my briefing"` 30–60s TTS summary (English/Hinglish), follow-up answers (`"read the one from ..."`, `"what's free at 3 pm"`), optional Telegram push (OFF by default), and `MorningBriefingCard.tsx` + Settings UI.

---

## Verified / Not-Verified Table

| Item | Status | Evidence |
| --- | --- | --- |
| `cargo fmt --all -- --check` | VERIFIED | `docs/evidence/alarms-briefing/fmt_raw.txt` (`fmt_exit=0`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | VERIFIED | `docs/evidence/alarms-briefing/clippy_raw.txt` (`Finished dev profile`, 0 warnings/errors) |
| `cargo test --workspace` | VERIFIED | `docs/evidence/alarms-briefing/cargo_test_raw.txt` (all unit & integration tests passed; 0 failed) |
| `vitest` & `tsc && vite build` | VERIFIED | `docs/evidence/alarms-briefing/vitest_raw.txt` + `dist/` bundle |
| Alarm parsing (am/pm, 24h, tomorrow, Hinglish, Tamil-English, relative, rollover, ambiguous, garbage) | VERIFIED | `crates/ruby-core/src/alarms.rs::tests::test_parse_*` |
| SQLite persistence across restart, missed-alarm check, snooze, cancel, overlapping alarms, MockClock scheduler | VERIFIED | `crates/ruby-core/src/alarms.rs::tests::test_persistence_*`, `test_mock_clock_*`, `test_cancel_*` |
| Bundled alarm WAV header validity | VERIFIED | `crates/ruby-core/src/alarms.rs::tests::test_bundled_alarm_wav_is_valid_riff` |
| Telegram `/alarms` and `/cancel_alarm` | VERIFIED | `crates/ruby-remote/tests/mock_telegram_tests.rs::test_telegram_alarms_list_and_cancel` |
| Morning Briefing fixtures, `invalid_grant`, Outlook stub, HTML/quote strip, prompt-injection, OTP redaction, delta, follow-ups | VERIFIED | `crates/ruby-core/src/briefing/mod.rs::tests::*` |
| `gitleaks git --verbose` at HEAD | VERIFIED | `docs/evidence/alarms-briefing/gitleaks_raw.txt` (`231 commits scanned`, `~24282419 bytes (24.28 MB)`, `no leaks found`) |
| Audible alarm ringtone on speaker & TTS playback | **UNVERIFIED-ON-DEVICE** | Requires physical speaker (`docs/ALARMS_BRIEFING_CHECKLIST.md` #1–2) |
| Windows Toast notification & click-to-open | **UNVERIFIED-ON-DEVICE** | Requires live Windows session (`docs/ALARMS_BRIEFING_CHECKLIST.md` #1, #9) |
| Real-clock firing, restart recovery, and Windows Task Scheduler wake timer | **UNVERIFIED-ON-DEVICE** | Requires live app & clock (`docs/ALARMS_BRIEFING_CHECKLIST.md` #3, #9) |
| Live Google OAuth browser consent, Gmail/Calendar/Tasks & IMAP login | **UNVERIFIED-ON-DEVICE** | Requires user OAuth & credentials (`docs/ALARMS_BRIEFING_CHECKLIST.md` #4–8, #11) |
| Voice briefing queries (`"what do we have today"`) via live mic | **UNVERIFIED-ON-DEVICE** | Requires physical mic (`docs/ALARMS_BRIEFING_CHECKLIST.md` #10) |
| Real-phone Telegram `/alarms` & morning briefing push | **UNVERIFIED-ON-DEVICE** | Tested only against `MockTelegramServer` |

---

## WHAT WAS NOT DONE
1. **Live on-device testing**: No live Windows app launch, speaker playback, Windows toast, OAuth browser login, IMAP login, or real-phone Telegram test was run by the agent; all of these are listed in `docs/ALARMS_BRIEFING_CHECKLIST.md` as `UNVERIFIED-ON-DEVICE`.
2. **Outlook / Microsoft Graph provider**: Stubbed via `OutlookProviderStub` (`BriefingError::Other`) as requested ("stub the provider trait and document it, do not build yet").
3. **Drafting email replies**: Explicitly out of scope for this round.
4. **No `git push`** and **no installer build (`cargo tauri build`)** were performed.
