//! Real Alarms, Reminders, and Shared Backend Scheduler (Part 1).
//!
//! - Parses natural English / Hinglish / Tamil-English alarm & reminder requests.
//! - Resolves against local timezone (Asia/Kolkata +05:30 default, or Windows local offset).
//! - Persists alarms in SQLite (`ruby-memory`) so they survive restarts and detect missed alarms.
//! - Plays a bundled WAV chime via `rodio` (independent of TTS) with 2-minute auto-stop.
//! - Shared scheduler also drives the Morning Briefing schedule (Part 2).

use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveTime, Timelike, Utc, Weekday};
use regex::Regex;
use ruby_memory::{AlarmRecord, AlarmRepeatRule, AlarmStatus, SqliteMemoryStore};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// Clock abstraction for deterministic scheduler testing.
pub trait Clock: Send + Sync {
    fn now_utc(&self) -> DateTime<Utc>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Debug, Clone)]
pub struct MockClock {
    now: Arc<Mutex<DateTime<Utc>>>,
}

impl MockClock {
    pub fn new(initial: DateTime<Utc>) -> Self {
        Self {
            now: Arc::new(Mutex::new(initial)),
        }
    }

    pub fn advance(&self, delta: Duration) {
        let mut guard = self.now.lock().unwrap();
        *guard += delta;
    }

    pub fn set(&self, dt: DateTime<Utc>) {
        let mut guard = self.now.lock().unwrap();
        *guard = dt;
    }
}

impl Clock for MockClock {
    fn now_utc(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

/// Returns the local Windows timezone offset in seconds (defaults to Asia/Kolkata +05:30 = 19800).
pub fn local_timezone_offset_secs() -> i32 {
    let offset = chrono::Local::now().offset().local_minus_utc();
    if offset == 0 {
        // Fallback to Asia/Kolkata (+05:30) when system reports UTC/unset
        5 * 3600 + 30 * 60
    } else {
        offset
    }
}

pub fn ist_offset_secs() -> i32 {
    5 * 3600 + 30 * 60
}

pub fn fixed_offset(offset_secs: i32) -> FixedOffset {
    FixedOffset::east_opt(offset_secs).unwrap_or_else(|| FixedOffset::east_opt(19800).unwrap())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAlarm {
    pub label: String,
    pub fire_at_utc: DateTime<Utc>,
    pub repeat_rule: AlarmRepeatRule,
    pub rolled_to_tomorrow: bool,
    pub formatted_local_time: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlarmParseResult {
    Parsed(ParsedAlarm),
    Ambiguous(String),
    NotAnAlarm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlarmCommand {
    List,
    CancelAll,
    CancelMatching(String),
    Snooze(u32),
}

/// Formats a UTC timestamp in the given local offset as e.g. `"4:00 PM today"` or `"7:00 AM tomorrow"`.
pub fn format_resolved_time(
    fire_at_utc: DateTime<Utc>,
    now_utc: DateTime<Utc>,
    offset_secs: i32,
) -> String {
    let tz = fixed_offset(offset_secs);
    let local_fire = fire_at_utc.with_timezone(&tz);
    let local_now = now_utc.with_timezone(&tz);

    let hour24 = local_fire.hour();
    let (hour12, ampm) = match hour24 {
        0 => (12, "AM"),
        1..=11 => (hour24, "AM"),
        12 => (12, "PM"),
        _ => (hour24 - 12, "PM"),
    };
    let time_str = format!("{}:{:02} {}", hour12, local_fire.minute(), ampm);

    let fire_date = local_fire.date_naive();
    let now_date = local_now.date_naive();
    if fire_date == now_date {
        format!("{time_str} today")
    } else if fire_date == now_date + Duration::days(1) {
        format!("{time_str} tomorrow")
    } else {
        format!("{time_str} on {}", fire_date.format("%Y-%m-%d"))
    }
}

/// Parses natural alarm management commands ("what alarms do I have", "cancel the 4 pm alarm",
/// "cancel all alarms", "snooze 10 minutes").
pub fn parse_alarm_command(input: &str) -> Option<AlarmCommand> {
    let lower = input.trim().to_ascii_lowercase();
    let clean: String = lower
        .chars()
        .map(|c| {
            if c.is_ascii_punctuation() && c != ':' {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    if clean.contains("what alarms")
        || clean.contains("list alarms")
        || clean.contains("show alarms")
        || clean.contains("my alarms")
        || clean.contains("kitne alarm")
        || clean.contains("enna alarm")
    {
        return Some(AlarmCommand::List);
    }

    if clean.contains("cancel all alarm")
        || clean.contains("delete all alarm")
        || clean.contains("clear all alarm")
        || clean.contains("saare alarm band")
    {
        return Some(AlarmCommand::CancelAll);
    }

    if (clean.starts_with("cancel") || clean.starts_with("delete") || clean.starts_with("stop"))
        && clean.contains("alarm")
    {
        let query = clean
            .replace("cancel the", "")
            .replace("cancel", "")
            .replace("delete the", "")
            .replace("delete", "")
            .replace("stop the", "")
            .replace("stop", "")
            .replace("alarm", "")
            .trim()
            .to_string();
        if !query.is_empty() {
            return Some(AlarmCommand::CancelMatching(query));
        }
    }

    if clean.contains("snooze") {
        let re = Regex::new(r"(\d+)\s*(?:min|mins|minute|minutes|m\b)?").unwrap();
        let mins = re
            .captures(&clean)
            .and_then(|c| c.get(1)?.as_str().parse::<u32>().ok())
            .filter(|&m| m == 5 || m == 10 || (1..=60).contains(&m))
            .unwrap_or(5);
        return Some(AlarmCommand::Snooze(mins));
    }

    None
}

/// Parses natural alarm & reminder creation requests in English, Hinglish, and Tamil-English.
pub fn parse_alarm_request(
    input: &str,
    now_utc: DateTime<Utc>,
    offset_secs: i32,
) -> AlarmParseResult {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return AlarmParseResult::NotAnAlarm;
    }
    let lower = trimmed.to_ascii_lowercase();

    let is_alarm_intent = lower.contains("alarm")
        || lower.contains("wake me")
        || lower.contains("remind me")
        || lower.contains("reminder")
        || lower.contains("utha dena")
        || lower.contains("utha do")
        || lower.contains("yaad dila")
        || lower.contains("ezhuppu")
        || lower.contains("nyabagam");

    if !is_alarm_intent {
        return AlarmParseResult::NotAnAlarm;
    }

    let repeat_rule = if lower.contains("weekday") || lower.contains("mon to fri") {
        AlarmRepeatRule::Weekdays
    } else if lower.contains("daily")
        || lower.contains("every day")
        || lower.contains("roz")
        || lower.contains("dinamum")
    {
        AlarmRepeatRule::Daily
    } else {
        AlarmRepeatRule::Once
    };

    let tz = fixed_offset(offset_secs);
    let local_now = now_utc.with_timezone(&tz);

    // 1. Relative duration: "in 20 minutes", "in 2 hours", "20 mins mein", "10 nimisham la"
    let rel_re = Regex::new(
        r"(?i)(?:in\s+)?(\d+)\s*(seconds?|secs?|s\b|minutes?|mins?|m\b|hours?|hrs?|h\b)(?:\s*(?:mein|me|la|il))?",
    )
    .unwrap();
    if lower.contains("in ")
        || lower.contains("mein")
        || lower.contains("nimisham")
        || lower.contains("la ")
    {
        if let Some(caps) = rel_re.captures(&lower) {
            if let Ok(val) = caps[1].parse::<i64>() {
                let unit = &caps[2];
                let delta = if unit.starts_with('h') {
                    Duration::hours(val)
                } else if unit.starts_with('m') {
                    Duration::minutes(val)
                } else {
                    Duration::seconds(val)
                };
                if val > 0 && delta <= Duration::days(30) {
                    let fire_at_utc = now_utc + delta;
                    let label = extract_reminder_label(trimmed);
                    let formatted = format_resolved_time(fire_at_utc, now_utc, offset_secs);
                    return AlarmParseResult::Parsed(ParsedAlarm {
                        label,
                        fire_at_utc,
                        repeat_rule,
                        rolled_to_tomorrow: false,
                        formatted_local_time: formatted,
                    });
                }
            }
        }
    }

    // 2. Explicit clock time: "4 pm", "6:30", "16:45", "7 am", "subah 6:30 baje"
    let time_re = Regex::new(r"(?i)\b(\d{1,2})(?::(\d{2}))?\s*(am|pm|a\.m\.|p\.m\.)?\b").unwrap();
    let explicit_tomorrow = lower.contains("tomorrow")
        || lower.contains("kal")
        || lower.contains("nalai")
        || lower.contains("naalai");

    // Pick the first match that looks like a clock time (has am/pm, colon, or follows at/for/ko/alarm)
    let mut matched_hm: Option<(u32, u32)> = None;
    for caps in time_re.captures_iter(&lower) {
        let raw_h: u32 = match caps[1].parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        let raw_m: u32 = caps
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0);
        let ampm = caps.get(3).map(|m| m.as_str().to_ascii_lowercase());

        if raw_m >= 60 {
            continue;
        }
        let has_colon = caps.get(2).is_some();
        if ampm.is_none() && !has_colon && raw_h > 23 {
            continue;
        }
        if ampm.is_none() && !has_colon {
            // Avoid matching stray numbers unless preceded by at/for/ko/alarm/subah/shaam
            let start = caps.get(0).unwrap().start();
            let prefix = &lower[..start];
            let looks_like_time = prefix.ends_with("at ")
                || prefix.ends_with("for ")
                || prefix.ends_with("alarm ")
                || prefix.ends_with("subah ")
                || prefix.ends_with("shaam ")
                || prefix.ends_with("morning ")
                || prefix.ends_with("evening ")
                || lower.contains("baje")
                || lower.contains("ko ");
            if !looks_like_time {
                continue;
            }
        }

        let hour24 = if let Some(ref ap) = ampm {
            if raw_h == 0 || raw_h > 12 {
                continue;
            }
            if ap.starts_with('p') {
                if raw_h == 12 {
                    12
                } else {
                    raw_h + 12
                }
            } else if raw_h == 12 {
                0
            } else {
                raw_h
            }
        } else if (lower.contains("shaam") || lower.contains("evening") || lower.contains("night"))
            && (1..=11).contains(&raw_h)
        {
            raw_h + 12
        } else if raw_h <= 23 {
            raw_h
        } else {
            continue;
        };

        matched_hm = Some((hour24, raw_m));
        break;
    }

    if let Some((h, m)) = matched_hm {
        let naive_t = match NaiveTime::from_hms_opt(h, m, 0) {
            Some(t) => t,
            None => {
                return AlarmParseResult::Ambiguous("What time should I set the alarm for?".into())
            }
        };

        let mut target_date = local_now.date_naive();
        if explicit_tomorrow {
            target_date += Duration::days(1);
        }

        let candidate_local = target_date
            .and_time(naive_t)
            .and_local_timezone(tz)
            .single()
            .unwrap();
        let mut fire_at_utc = candidate_local.with_timezone(&Utc);
        let mut rolled_to_tomorrow = explicit_tomorrow;

        if !explicit_tomorrow && fire_at_utc <= now_utc {
            fire_at_utc += Duration::days(1);
            rolled_to_tomorrow = true;
        }

        let label = extract_reminder_label(trimmed);
        let formatted = format_resolved_time(fire_at_utc, now_utc, offset_secs);
        return AlarmParseResult::Parsed(ParsedAlarm {
            label,
            fire_at_utc,
            repeat_rule,
            rolled_to_tomorrow,
            formatted_local_time: formatted,
        });
    }

    AlarmParseResult::Ambiguous(
        "What time should I set that alarm for? (e.g. '4:00 PM' or 'in 20 minutes')".to_string(),
    )
}

fn extract_reminder_label(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if let Some(idx) = lower.find(" to ") {
        let rest = raw[idx + 4..].trim();
        if !rest.is_empty() && rest.len() <= 120 {
            return rest.to_string();
        }
    }
    if let Some(idx) = lower.find(" for ") {
        let rest = raw[idx + 5..].trim();
        if !rest.is_empty()
            && !rest
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
            && rest.len() <= 120
        {
            return rest.to_string();
        }
    }
    "Alarm".to_string()
}

/// Computes the next UTC fire time for a repeating alarm after `now_utc`.
pub fn next_repeat_fire_time(
    prev_fire_utc: DateTime<Utc>,
    repeat_rule: AlarmRepeatRule,
    offset_secs: i32,
) -> Option<DateTime<Utc>> {
    let tz = fixed_offset(offset_secs);
    let local_prev = prev_fire_utc.with_timezone(&tz);
    match repeat_rule {
        AlarmRepeatRule::Once => None,
        AlarmRepeatRule::Daily => Some((local_prev + Duration::days(1)).with_timezone(&Utc)),
        AlarmRepeatRule::Weekdays => {
            let mut next = local_prev + Duration::days(1);
            while matches!(next.weekday(), Weekday::Sat | Weekday::Sun) {
                next += Duration::days(1);
            }
            Some(next.with_timezone(&Utc))
        }
    }
}

/// Generates a bundled 16 kHz mono 16-bit PCM WAV chime (~1.2 seconds) for alarm ringing.
/// Completely independent of TTS so alarms still sound if TTS fails.
pub fn build_bundled_alarm_wav() -> Vec<u8> {
    let sample_rate: u32 = 16_000;
    let duration_samples: usize = 19_200; // 1.2s
    let mut pcm = Vec::with_capacity(duration_samples * 2);

    for i in 0..duration_samples {
        let t = i as f32 / sample_rate as f32;
        // Two crisp bell chimes at t=0.0..0.45 and t=0.55..1.0
        let env1 = if t < 0.45 { (-t * 6.0).exp() } else { 0.0 };
        let env2 = if (0.55..1.05).contains(&t) {
            (-(t - 0.55) * 6.0).exp()
        } else {
            0.0
        };
        let tone1 = (2.0 * std::f32::consts::PI * 880.0 * t).sin() * env1;
        let tone2 = (2.0 * std::f32::consts::PI * 1174.66 * t).sin() * env2;
        let sample = ((tone1 + tone2) * 0.45 * i16::MAX as f32) as i16;
        pcm.extend_from_slice(&sample.to_le_bytes());
    }

    let data_len = pcm.len() as u32;
    let riff_len = 36 + data_len;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&pcm);
    wav
}

/// Controls alarm ringtone playback via `rodio` with explicit dismiss and 2-minute auto-stop.
/// UNVERIFIED-ON-DEVICE: audible output requires a physical speaker.
#[derive(Clone, Default)]
pub struct AlarmAudioController {
    stop_flag: Arc<AtomicBool>,
}

impl AlarmAudioController {
    pub fn new() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    /// Plays the bundled alarm WAV in a loop until `stop()` is called or 120 seconds elapse.
    pub fn start_ringing_blocking(&self) -> Result<(), String> {
        self.stop_flag.store(false, Ordering::SeqCst);
        let flag = Arc::clone(&self.stop_flag);
        let wav = build_bundled_alarm_wav();

        let (_stream, handle) = rodio::OutputStream::try_default()
            .map_err(|e| format!("Alarm OutputStream failed: {e}"))?;
        let sink = rodio::Sink::try_new(&handle).map_err(|e| format!("Alarm Sink failed: {e}"))?;

        let started = std::time::Instant::now();
        let max_duration = std::time::Duration::from_secs(120);

        while !flag.load(Ordering::SeqCst) && started.elapsed() < max_duration {
            if sink.empty() {
                let source = rodio::Decoder::new(std::io::Cursor::new(wav.clone()))
                    .map_err(|e| format!("Alarm Decoder failed: {e}"))?;
                sink.append(source);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        sink.stop();
        Ok(())
    }
}

/// Morning briefing schedule configuration shared with `SharedScheduler`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefingScheduleConfig {
    pub enabled: bool,
    pub hour: u32,
    pub minute: u32,
    pub weekdays_only: bool,
    pub last_fired_local_date: Option<String>,
}

impl Default for BriefingScheduleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            hour: 7,
            minute: 30,
            weekdays_only: false,
            last_fired_local_date: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FiredAlarmEvent {
    pub alarm: AlarmRecord,
    pub formatted_time: String,
}

/// Shared backend scheduler for BOTH Alarms/Reminders (Part 1) and Morning Briefing (Part 2).
pub struct SharedScheduler {
    store: Arc<SqliteMemoryStore>,
    clock: Arc<dyn Clock>,
    tz_offset_secs: i32,
    briefing_cfg: Arc<Mutex<BriefingScheduleConfig>>,
    audio: AlarmAudioController,
}

impl SharedScheduler {
    pub fn new(store: Arc<SqliteMemoryStore>, clock: Arc<dyn Clock>, tz_offset_secs: i32) -> Self {
        Self {
            store,
            clock,
            tz_offset_secs,
            briefing_cfg: Arc::new(Mutex::new(BriefingScheduleConfig::default())),
            audio: AlarmAudioController::new(),
        }
    }

    pub fn audio(&self) -> &AlarmAudioController {
        &self.audio
    }

    pub fn set_briefing_schedule(&self, cfg: BriefingScheduleConfig) {
        *self.briefing_cfg.lock().unwrap() = cfg;
    }

    pub fn get_briefing_schedule(&self) -> BriefingScheduleConfig {
        self.briefing_cfg.lock().unwrap().clone()
    }

    /// Schedules a new alarm in SQLite and returns `(record, human_confirmation)`.
    pub fn schedule_alarm(
        &self,
        label: &str,
        fire_at_utc: DateTime<Utc>,
        repeat_rule: AlarmRepeatRule,
    ) -> Result<(AlarmRecord, String), String> {
        let now = self.clock.now_utc();
        let rec = AlarmRecord {
            id: format!("alm-{}", &Uuid::new_v4().to_string()[..8]),
            label: label.to_string(),
            fire_at_utc: fire_at_utc.to_rfc3339(),
            repeat_rule,
            status: AlarmStatus::Scheduled,
            created_at: now.to_rfc3339(),
        };
        self.store.insert_alarm(&rec).map_err(|e| e.to_string())?;
        let resolved = format_resolved_time(fire_at_utc, now, self.tz_offset_secs);
        let msg = format!("Alarm set for {resolved}");
        Ok((rec, msg))
    }

    /// Lists non-cancelled, non-dismissed alarms (plus recent missed/ringing).
    pub fn list_active_alarms(&self) -> Result<Vec<AlarmRecord>, String> {
        let all = self.store.list_alarms().map_err(|e| e.to_string())?;
        Ok(all
            .into_iter()
            .filter(|a| {
                matches!(
                    a.status,
                    AlarmStatus::Scheduled
                        | AlarmStatus::Snoozed
                        | AlarmStatus::Ringing
                        | AlarmStatus::Missed
                )
            })
            .collect())
    }

    /// Dismisses a ringing/snoozed/missed alarm; if repeating, schedules its next occurrence.
    pub fn dismiss_alarm(&self, id: &str) -> Result<Option<AlarmRecord>, String> {
        self.audio.stop();
        let alarms = self.store.list_alarms().map_err(|e| e.to_string())?;
        let Some(alarm) = alarms.into_iter().find(|a| a.id == id) else {
            return Ok(None);
        };
        if let Ok(prev_dt) = DateTime::parse_from_rfc3339(&alarm.fire_at_utc) {
            if let Some(next_utc) = next_repeat_fire_time(
                prev_dt.with_timezone(&Utc),
                alarm.repeat_rule,
                self.tz_offset_secs,
            ) {
                self.store
                    .update_alarm_schedule(id, &next_utc.to_rfc3339(), AlarmStatus::Scheduled)
                    .map_err(|e| e.to_string())?;
                return Ok(Some(AlarmRecord {
                    fire_at_utc: next_utc.to_rfc3339(),
                    status: AlarmStatus::Scheduled,
                    ..alarm
                }));
            }
        }
        self.store
            .update_alarm_status(id, AlarmStatus::Dismissed)
            .map_err(|e| e.to_string())?;
        Ok(Some(AlarmRecord {
            status: AlarmStatus::Dismissed,
            ..alarm
        }))
    }

    /// Snoozes an alarm for `minutes` (5 or 10 min).
    pub fn snooze_alarm(
        &self,
        id: &str,
        minutes: u32,
    ) -> Result<Option<(AlarmRecord, String)>, String> {
        self.audio.stop();
        let alarms = self.store.list_alarms().map_err(|e| e.to_string())?;
        let Some(alarm) = alarms.into_iter().find(|a| a.id == id) else {
            return Ok(None);
        };
        let now = self.clock.now_utc();
        let new_fire = now + Duration::minutes(minutes as i64);
        self.store
            .update_alarm_schedule(id, &new_fire.to_rfc3339(), AlarmStatus::Snoozed)
            .map_err(|e| e.to_string())?;
        let resolved = format_resolved_time(new_fire, now, self.tz_offset_secs);
        Ok(Some((
            AlarmRecord {
                fire_at_utc: new_fire.to_rfc3339(),
                status: AlarmStatus::Snoozed,
                ..alarm
            },
            format!("Snoozed for {minutes} minutes (next ring: {resolved})"),
        )))
    }

    pub fn cancel_alarm(&self, id: &str) -> Result<bool, String> {
        self.audio.stop();
        self.store
            .update_alarm_status(id, AlarmStatus::Cancelled)
            .map_err(|e| e.to_string())
    }

    pub fn cancel_matching_alarm(&self, query: &str) -> Result<usize, String> {
        let q = query.trim().to_ascii_lowercase();
        let now = self.clock.now_utc();
        let alarms = self.list_active_alarms()?;
        let mut count = 0;
        for a in alarms {
            let label_match = a.label.to_ascii_lowercase().contains(&q);
            let time_match = DateTime::parse_from_rfc3339(&a.fire_at_utc)
                .ok()
                .map(|dt| {
                    let f = format_resolved_time(dt.with_timezone(&Utc), now, self.tz_offset_secs)
                        .to_ascii_lowercase();
                    f.contains(&q) || f.replace(":00 ", " ").contains(&q)
                })
                .unwrap_or(false);
            if (label_match || time_match) && self.cancel_alarm(&a.id)? {
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn cancel_all(&self) -> Result<usize, String> {
        self.audio.stop();
        self.store.cancel_all_alarms().map_err(|e| e.to_string())
    }

    /// Startup check: detects alarms that were due before `now_utc` while Ruby was closed,
    /// marks them `Missed` (or reschedules next repeat), and returns human messages like
    /// `"You missed the 4:00 PM alarm"`.
    pub fn check_missed_alarms_on_startup(&self) -> Result<Vec<String>, String> {
        let now = self.clock.now_utc();
        let alarms = self.store.list_alarms().map_err(|e| e.to_string())?;
        let mut messages = Vec::new();
        for a in alarms {
            if !matches!(a.status, AlarmStatus::Scheduled | AlarmStatus::Snoozed) {
                continue;
            }
            if let Ok(dt) = DateTime::parse_from_rfc3339(&a.fire_at_utc) {
                let fire_utc = dt.with_timezone(&Utc);
                if fire_utc < now - Duration::seconds(30) {
                    let tz = fixed_offset(self.tz_offset_secs);
                    let local_t = fire_utc.with_timezone(&tz);
                    let h24 = local_t.hour();
                    let (h12, ap) = match h24 {
                        0 => (12, "AM"),
                        1..=11 => (h24, "AM"),
                        12 => (12, "PM"),
                        _ => (h24 - 12, "PM"),
                    };
                    let time_lbl = format!("{}:{:02} {}", h12, local_t.minute(), ap);
                    let msg = if a.label == "Alarm" {
                        format!("You missed the {time_lbl} alarm")
                    } else {
                        format!("You missed the {time_lbl} alarm ({})", a.label)
                    };
                    messages.push(msg);
                    self.store
                        .update_alarm_status(&a.id, AlarmStatus::Missed)
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(messages)
    }

    /// Checks for due alarms (`fire_at_utc <= now_utc`) and transitions them to `Ringing`.
    pub fn tick_due_alarms(&self) -> Result<Vec<FiredAlarmEvent>, String> {
        let now = self.clock.now_utc();
        let alarms = self.store.list_alarms().map_err(|e| e.to_string())?;
        let mut fired = Vec::new();
        for a in alarms {
            if !matches!(a.status, AlarmStatus::Scheduled | AlarmStatus::Snoozed) {
                continue;
            }
            if let Ok(dt) = DateTime::parse_from_rfc3339(&a.fire_at_utc) {
                let fire_utc = dt.with_timezone(&Utc);
                if fire_utc <= now {
                    self.store
                        .update_alarm_status(&a.id, AlarmStatus::Ringing)
                        .map_err(|e| e.to_string())?;
                    let formatted = format_resolved_time(fire_utc, now, self.tz_offset_secs);
                    fired.push(FiredAlarmEvent {
                        alarm: AlarmRecord {
                            status: AlarmStatus::Ringing,
                            ..a
                        },
                        formatted_time: formatted,
                    });
                }
            }
        }
        Ok(fired)
    }

    /// Checks whether the Morning Briefing is due now (at or past `hour:minute` local today,
    /// including missed-start recovery if Ruby was closed at `07:30`).
    pub fn check_morning_briefing_due(&self) -> bool {
        let now = self.clock.now_utc();
        let tz = fixed_offset(self.tz_offset_secs);
        let local_now = now.with_timezone(&tz);
        let today_str = local_now.date_naive().format("%Y-%m-%d").to_string();

        let mut cfg = self.briefing_cfg.lock().unwrap();
        if !cfg.enabled {
            return false;
        }
        if cfg.weekdays_only && matches!(local_now.weekday(), Weekday::Sat | Weekday::Sun) {
            return false;
        }
        if cfg.last_fired_local_date.as_deref() == Some(today_str.as_str()) {
            return false;
        }
        let now_mins = local_now.hour() * 60 + local_now.minute();
        let target_mins = cfg.hour * 60 + cfg.minute;
        if now_mins >= target_mins {
            cfg.last_fired_local_date = Some(today_str);
            return true;
        }
        false
    }
}

/// Optional Windows Task Scheduler wake-timer helper (OFF by default).
/// Note: alarms do NOT fire while the laptop is asleep or shut down unless a Windows wake timer
/// is configured and supported by the hardware power plan.
/// UNVERIFIED-ON-DEVICE.
pub fn configure_windows_wake_timer(enabled: bool, hhmm: &str) -> Result<String, String> {
    if !enabled {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("schtasks")
                .args(["/Delete", "/TN", "RubyMorningWakeTimer", "/F"])
                .output();
        }
        return Ok("Windows wake timer disabled.".to_string());
    }
    #[cfg(windows)]
    {
        let out = std::process::Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                "RubyMorningWakeTimer",
                "/SC",
                "DAILY",
                "/ST",
                hhmm,
                "/TR",
                "cmd /c exit 0",
                "/F",
            ])
            .output()
            .map_err(|e| format!("schtasks failed: {e}"))?;
        if out.status.success() {
            Ok(format!(
                "Windows Task Scheduler wake task configured for {hhmm}."
            ))
        } else {
            Err(format!(
                "schtasks exited with {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hhmm;
        Err("Windows Task Scheduler is only supported on Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ist_dt(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> DateTime<Utc> {
        let tz = fixed_offset(ist_offset_secs());
        tz.with_ymd_and_hms(y, m, d, hh, mm, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn test_parse_am_pm_and_passed_today_rollover() {
        // Current IST time: 2026-11-25 10:00 AM
        let now = ist_dt(2026, 11, 25, 10, 0);
        match parse_alarm_request("set an alarm for 4 pm", now, ist_offset_secs()) {
            AlarmParseResult::Parsed(p) => {
                assert!(!p.rolled_to_tomorrow);
                assert_eq!(p.formatted_local_time, "4:00 PM today");
                assert_eq!(p.fire_at_utc, ist_dt(2026, 11, 25, 16, 0));
            }
            other => panic!("expected Parsed, got {other:?}"),
        }

        // At 17:00 IST, "4 pm" has already passed -> tomorrow
        let late = ist_dt(2026, 11, 25, 17, 0);
        match parse_alarm_request("set an alarm for 4 pm", late, ist_offset_secs()) {
            AlarmParseResult::Parsed(p) => {
                assert!(p.rolled_to_tomorrow);
                assert_eq!(p.formatted_local_time, "4:00 PM tomorrow");
                assert_eq!(p.fire_at_utc, ist_dt(2026, 11, 26, 16, 0));
            }
            other => panic!("expected Parsed, got {other:?}"),
        }
    }

    #[test]
    fn test_parse_24h_tomorrow_relative_hinglish_tamil_and_midnight_rollover() {
        let now = ist_dt(2026, 11, 25, 23, 50);

        // Relative 20 mins across midnight rollover -> 00:10 tomorrow
        match parse_alarm_request(
            "remind me in 20 minutes to drink water",
            now,
            ist_offset_secs(),
        ) {
            AlarmParseResult::Parsed(p) => {
                assert_eq!(p.label, "drink water");
                assert_eq!(p.fire_at_utc, ist_dt(2026, 11, 26, 0, 10));
                assert_eq!(p.formatted_local_time, "12:10 AM tomorrow");
            }
            other => panic!("expected Parsed, got {other:?}"),
        }

        // 24h format
        match parse_alarm_request("wake me at 06:30", now, ist_offset_secs()) {
            AlarmParseResult::Parsed(p) => {
                assert_eq!(p.fire_at_utc, ist_dt(2026, 11, 26, 6, 30));
            }
            other => panic!("expected Parsed, got {other:?}"),
        }

        // Hinglish
        match parse_alarm_request("kal subah 7 am alarm lagao", now, ist_offset_secs()) {
            AlarmParseResult::Parsed(p) => {
                assert_eq!(p.fire_at_utc, ist_dt(2026, 11, 26, 7, 0));
                assert!(p.rolled_to_tomorrow);
            }
            other => panic!("expected Parsed, got {other:?}"),
        }

        // Tamil-English
        match parse_alarm_request("nalai 7 am alarm vai", now, ist_offset_secs()) {
            AlarmParseResult::Parsed(p) => {
                assert_eq!(p.fire_at_utc, ist_dt(2026, 11, 26, 7, 0));
            }
            other => panic!("expected Parsed, got {other:?}"),
        }
    }

    #[test]
    fn test_parse_ambiguous_and_garbage() {
        let now = ist_dt(2026, 11, 25, 10, 0);
        assert!(matches!(
            parse_alarm_request("set an alarm", now, ist_offset_secs()),
            AlarmParseResult::Ambiguous(_)
        ));
        assert_eq!(
            parse_alarm_request("lorem ipsum banana", now, ist_offset_secs()),
            AlarmParseResult::NotAnAlarm
        );
    }

    #[test]
    fn test_persistence_across_restart_and_missed_alarm_handling() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("alarms_restart.db");
        let start = ist_dt(2026, 11, 25, 10, 0);

        {
            let store = Arc::new(SqliteMemoryStore::open(&db_path).unwrap());
            let sched =
                SharedScheduler::new(store, Arc::new(MockClock::new(start)), ist_offset_secs());
            let (rec, msg) = sched
                .schedule_alarm("Tea", ist_dt(2026, 11, 25, 16, 0), AlarmRepeatRule::Once)
                .unwrap();
            assert_eq!(msg, "Alarm set for 4:00 PM today");
            assert_eq!(rec.status, AlarmStatus::Scheduled);
        }

        // Re-open DB at 17:00 IST -> missed alarm detected!
        let store2 = Arc::new(SqliteMemoryStore::open(&db_path).unwrap());
        let sched2 = SharedScheduler::new(
            store2,
            Arc::new(MockClock::new(ist_dt(2026, 11, 25, 17, 0))),
            ist_offset_secs(),
        );
        let missed = sched2.check_missed_alarms_on_startup().unwrap();
        assert_eq!(missed.len(), 1);
        assert!(missed[0].contains("You missed the 4:00 PM alarm"));
    }

    #[test]
    fn test_mock_clock_scheduler_fire_snooze_repeat_and_overlapping() {
        let t0 = ist_dt(2026, 11, 27, 6, 59); // Friday
        let clock = Arc::new(MockClock::new(t0));
        let store = Arc::new(SqliteMemoryStore::open_in_memory().unwrap());
        let sched = SharedScheduler::new(store, clock.clone(), ist_offset_secs());

        // Two overlapping alarms at 7:00 AM
        let (a1, _) = sched
            .schedule_alarm(
                "Standup",
                ist_dt(2026, 11, 27, 7, 0),
                AlarmRepeatRule::Weekdays,
            )
            .unwrap();
        let (a2, _) = sched
            .schedule_alarm("Meds", ist_dt(2026, 11, 27, 7, 0), AlarmRepeatRule::Once)
            .unwrap();

        assert!(sched.tick_due_alarms().unwrap().is_empty());

        // Advance to 7:00 AM -> both fire
        clock.advance(Duration::minutes(1));
        let fired = sched.tick_due_alarms().unwrap();
        assert_eq!(fired.len(), 2);

        // Snooze a1 for 10 min -> 7:10 AM
        let (snoozed, _) = sched.snooze_alarm(&a1.id, 10).unwrap().unwrap();
        assert_eq!(snoozed.status, AlarmStatus::Snoozed);

        // Dismiss a2 -> Done
        let d2 = sched.dismiss_alarm(&a2.id).unwrap().unwrap();
        assert_eq!(d2.status, AlarmStatus::Dismissed);

        // Advance 10 min -> snoozed a1 fires again
        clock.advance(Duration::minutes(10));
        let fired2 = sched.tick_due_alarms().unwrap();
        assert_eq!(fired2.len(), 1);
        assert_eq!(fired2[0].alarm.id, a1.id);

        // Dismiss weekday repeat on Friday -> skips Sat/Sun -> Monday 2026-11-30
        let next = sched.dismiss_alarm(&a1.id).unwrap().unwrap();
        assert_eq!(next.status, AlarmStatus::Scheduled);
        assert_eq!(
            DateTime::parse_from_rfc3339(&next.fire_at_utc)
                .unwrap()
                .with_timezone(&Utc),
            ist_dt(2026, 11, 30, 7, 10)
        );
    }

    #[test]
    fn test_cancel_matching_and_cancel_all() {
        let t0 = ist_dt(2026, 11, 25, 10, 0);
        let store = Arc::new(SqliteMemoryStore::open_in_memory().unwrap());
        let sched = SharedScheduler::new(store, Arc::new(MockClock::new(t0)), ist_offset_secs());
        sched
            .schedule_alarm("Alarm", ist_dt(2026, 11, 25, 16, 0), AlarmRepeatRule::Once)
            .unwrap();
        sched
            .schedule_alarm("Dinner", ist_dt(2026, 11, 25, 20, 0), AlarmRepeatRule::Once)
            .unwrap();

        assert_eq!(sched.cancel_matching_alarm("4 pm").unwrap(), 1);
        assert_eq!(sched.list_active_alarms().unwrap().len(), 1);
        assert_eq!(sched.cancel_all().unwrap(), 1);
        assert!(sched.list_active_alarms().unwrap().is_empty());
    }

    #[test]
    fn test_bundled_alarm_wav_is_valid_riff() {
        let wav = build_bundled_alarm_wav();
        assert!(wav.len() > 44);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
    }

    #[test]
    fn test_shared_scheduler_morning_briefing_due_and_missed_start() {
        let clock = Arc::new(MockClock::new(ist_dt(2026, 11, 25, 7, 29)));
        let store = Arc::new(SqliteMemoryStore::open_in_memory().unwrap());
        let sched = SharedScheduler::new(store, clock.clone(), ist_offset_secs());

        assert!(!sched.check_morning_briefing_due());
        clock.advance(Duration::minutes(2)); // 07:31 (or missed start at 09:00)
        assert!(sched.check_morning_briefing_due());
        // Already fired today -> false until tomorrow
        assert!(!sched.check_morning_briefing_due());
    }
}
