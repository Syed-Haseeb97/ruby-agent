//! Morning Briefing Report Builder, Spoken Summary, Delta & Follow-ups (Part 2.5).

use chrono::{DateTime, Duration, Timelike, Utc};
use ruby_memory::AlarmRecord;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

use crate::alarms::{fixed_offset, format_resolved_time};

use super::classifier::{BriefingCategory, BriefingImportance, ClassifiedEmail};
use super::providers::{AccountCheckStatus, CalendarEvent, TaskItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BriefingLanguage {
    English,
    Hinglish,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefingPreferences {
    pub enabled: bool,
    pub schedule_hhmm: String, // e.g. "07:30"
    pub weekdays_only: bool,
    pub window_hours: u64,  // default 24
    pub calendar_days: u64, // default 2 (today + tomorrow)
    pub language: BriefingLanguage,
    pub telegram_push_enabled: bool,
    pub enabled_categories: Vec<BriefingCategory>,
}

impl Default for BriefingPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            schedule_hhmm: "07:30".to_string(),
            weekdays_only: false,
            window_hours: 24,
            calendar_days: 2,
            language: BriefingLanguage::English,
            telegram_push_enabled: false,
            enabled_categories: vec![
                BriefingCategory::NeedsReply,
                BriefingCategory::DeadlineOrCollege,
                BriefingCategory::MeetingOrCalendar,
                BriefingCategory::MoneyOrBills,
                BriefingCategory::SecurityOrOtp,
                BriefingCategory::UpdatesOrNotifications,
                BriefingCategory::NewslettersOrPromotions,
                BriefingCategory::SpamOrLowValue,
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PriorityEntry {
    pub title: String,
    pub source_account: String,
    pub time_str: String,
    pub kind: String, // "email" | "deadline" | "task"
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScheduleSlot {
    pub title: String,
    pub time_range: String,
    pub source_account: String,
    pub all_day: bool,
    pub has_conflict: bool,
    pub tight_gap: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReplyEntry {
    pub who: String,
    pub what: String,
    pub by_when: Option<String>,
    pub source_account: String,
    pub time_str: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeadlineTaskEntry {
    pub title: String,
    pub due_label: String,
    pub overdue: bool,
    pub source_account: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AlarmSummaryEntry {
    pub id: String,
    pub label: String,
    pub time_str: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MorningBriefingReport {
    pub generated_at_utc: DateTime<Utc>,
    pub account_statuses: Vec<AccountCheckStatus>,
    // 1) Top priorities (max 5)
    pub top_priorities: Vec<PriorityEntry>,
    // 2) Today's schedule
    pub schedule: Vec<ScheduleSlot>,
    pub free_blocks: Vec<String>,
    // 3) Needs a reply
    pub needs_reply: Vec<ReplyEntry>,
    // 4) Deadlines and tasks
    pub deadlines_and_tasks: Vec<DeadlineTaskEntry>,
    // 5) Alarms set for today
    pub todays_alarms: Vec<AlarmSummaryEntry>,
    // 6) Everything else (one line per category with counts)
    pub other_category_counts: BTreeMap<String, usize>,
    // Stored classified items for follow-up queries ("read the one from X")
    pub all_classified: Vec<ClassifiedEmail>,
    pub raw_events: Vec<CalendarEvent>,
}

/// Builds the complete `MorningBriefingReport` in strict priority order (Part 2.5).
#[allow(clippy::too_many_arguments)]
pub fn build_briefing_report(
    now_utc: DateTime<Utc>,
    tz_offset_secs: i32,
    account_statuses: Vec<AccountCheckStatus>,
    classified_emails: Vec<ClassifiedEmail>,
    events: Vec<CalendarEvent>,
    tasks: Vec<TaskItem>,
    alarms: Vec<AlarmRecord>,
    prefs: &BriefingPreferences,
) -> MorningBriefingReport {
    let tz = fixed_offset(tz_offset_secs);
    let local_now = now_utc.with_timezone(&tz);
    let today_date = local_now.date_naive();

    let enabled_set: HashSet<BriefingCategory> = prefs.enabled_categories.iter().copied().collect();

    // Filter by enabled categories (empty list means all enabled)
    let filtered_emails: Vec<ClassifiedEmail> = classified_emails
        .into_iter()
        .filter(|e| enabled_set.is_empty() || enabled_set.contains(&e.category))
        .collect();

    // 2) Today's schedule + conflict/tight-gap detection
    let mut sorted_events = events;
    sorted_events.sort_by_key(|e| e.start_utc);
    let mut schedule = Vec::with_capacity(sorted_events.len());
    for (idx, ev) in sorted_events.iter().enumerate() {
        let mut has_conflict = false;
        let mut tight_gap = false;
        if !ev.all_day {
            for (j, other) in sorted_events.iter().enumerate() {
                if idx == j || other.all_day {
                    continue;
                }
                if ev.start_utc < other.end_utc && other.start_utc < ev.end_utc {
                    has_conflict = true;
                } else if other.start_utc >= ev.end_utc {
                    let gap_mins = (other.start_utc - ev.end_utc).num_minutes();
                    if (0..15).contains(&gap_mins) {
                        tight_gap = true;
                    }
                }
            }
        }
        let s_loc = ev.start_utc.with_timezone(&tz);
        let e_loc = ev.end_utc.with_timezone(&tz);
        let time_range = if ev.all_day {
            "All day".to_string()
        } else {
            format!(
                "{:02}:{:02}-{:02}:{:02}",
                s_loc.hour(),
                s_loc.minute(),
                e_loc.hour(),
                e_loc.minute()
            )
        };
        schedule.push(ScheduleSlot {
            title: ev.title.clone(),
            time_range,
            source_account: ev.account_label.clone(),
            all_day: ev.all_day,
            has_conflict,
            tight_gap,
        });
    }

    // Simple free blocks between 09:00 and 18:00 today
    let free_blocks = compute_free_blocks(&sorted_events, today_date, tz_offset_secs);

    // 3) Needs a reply
    let mut needs_reply = Vec::new();
    for em in filtered_emails
        .iter()
        .filter(|e| e.category == BriefingCategory::NeedsReply)
    {
        let dt = DateTime::parse_from_rfc3339(&em.received_at_utc)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now_utc);
        needs_reply.push(ReplyEntry {
            who: em.from.clone(),
            what: em.summary.clone(),
            by_when: em.due_date.clone(),
            source_account: em.account_label.clone(),
            time_str: format_resolved_time(dt, now_utc, tz_offset_secs),
        });
    }

    // 4) Deadlines & Tasks (due today, overdue, due within 3 days)
    let mut deadlines_and_tasks = Vec::new();
    for t in tasks.iter().filter(|t| !t.completed) {
        let (due_label, overdue, within_window) = match t.due_utc {
            Some(d) => {
                let d_local = d.with_timezone(&tz).date_naive();
                let is_overdue = d < now_utc && d_local < today_date;
                let within_3 = d_local <= today_date + Duration::days(3);
                (
                    format_resolved_time(d, now_utc, tz_offset_secs),
                    is_overdue,
                    is_overdue || within_3,
                )
            }
            None => ("No due date".to_string(), false, true),
        };
        if within_window {
            deadlines_and_tasks.push(DeadlineTaskEntry {
                title: t.title.clone(),
                due_label,
                overdue,
                source_account: t.source_label.clone(),
            });
        }
    }
    for em in filtered_emails
        .iter()
        .filter(|e| e.category == BriefingCategory::DeadlineOrCollege)
    {
        deadlines_and_tasks.push(DeadlineTaskEntry {
            title: em.summary.clone(),
            due_label: em
                .due_date
                .clone()
                .unwrap_or_else(|| "Upcoming".to_string()),
            overdue: false,
            source_account: em.account_label.clone(),
        });
    }

    // 5) Alarms set for today
    let mut todays_alarms = Vec::new();
    for a in &alarms {
        if !matches!(
            a.status,
            ruby_memory::AlarmStatus::Scheduled | ruby_memory::AlarmStatus::Snoozed
        ) {
            continue;
        }
        if let Ok(dt) = DateTime::parse_from_rfc3339(&a.fire_at_utc) {
            let fire_utc = dt.with_timezone(&Utc);
            if fire_utc.with_timezone(&tz).date_naive() == today_date {
                todays_alarms.push(AlarmSummaryEntry {
                    id: a.id.clone(),
                    label: a.label.clone(),
                    time_str: format_resolved_time(fire_utc, now_utc, tz_offset_secs),
                });
            }
        }
    }

    // 1) Top priorities (max 5, mixing emails, deadlines, tasks)
    let mut top_priorities = Vec::new();
    for d in deadlines_and_tasks.iter().filter(|d| d.overdue).take(2) {
        top_priorities.push(PriorityEntry {
            title: format!("OVERDUE: {}", d.title),
            source_account: d.source_account.clone(),
            time_str: d.due_label.clone(),
            kind: "task".to_string(),
        });
    }
    for em in filtered_emails
        .iter()
        .filter(|e| e.importance == BriefingImportance::High)
    {
        if top_priorities.len() >= 5 {
            break;
        }
        let dt = DateTime::parse_from_rfc3339(&em.received_at_utc)
            .map(|d| d.with_timezone(&Utc))
            .unwrap_or(now_utc);
        top_priorities.push(PriorityEntry {
            title: em.summary.clone(),
            source_account: em.account_label.clone(),
            time_str: format_resolved_time(dt, now_utc, tz_offset_secs),
            kind: if em.category == BriefingCategory::DeadlineOrCollege {
                "deadline".to_string()
            } else {
                "email".to_string()
            },
        });
    }
    for d in &deadlines_and_tasks {
        if top_priorities.len() >= 5 {
            break;
        }
        if !d.overdue {
            top_priorities.push(PriorityEntry {
                title: d.title.clone(),
                source_account: d.source_account.clone(),
                time_str: d.due_label.clone(),
                kind: "task".to_string(),
            });
        }
    }

    // 6) Everything else (one line per category with counts)
    let mut other_category_counts = BTreeMap::new();
    for em in &filtered_emails {
        if !matches!(
            em.category,
            BriefingCategory::NeedsReply | BriefingCategory::DeadlineOrCollege
        ) {
            *other_category_counts
                .entry(em.category.label().to_string())
                .or_insert(0) += 1;
        }
    }

    MorningBriefingReport {
        generated_at_utc: now_utc,
        account_statuses,
        top_priorities,
        schedule,
        free_blocks,
        needs_reply,
        deadlines_and_tasks,
        todays_alarms,
        other_category_counts,
        all_classified: filtered_emails,
        raw_events: sorted_events,
    }
}

fn compute_free_blocks(
    events: &[CalendarEvent],
    today_date: chrono::NaiveDate,
    tz_offset_secs: i32,
) -> Vec<String> {
    let tz = fixed_offset(tz_offset_secs);
    let mut busy_ranges: Vec<(i32, i32)> = events
        .iter()
        .filter(|e| !e.all_day && e.start_utc.with_timezone(&tz).date_naive() == today_date)
        .map(|e| {
            let s = e.start_utc.with_timezone(&tz);
            let en = e.end_utc.with_timezone(&tz);
            (
                (s.hour() * 60 + s.minute()) as i32,
                (en.hour() * 60 + en.minute()) as i32,
            )
        })
        .collect();
    busy_ranges.sort_by_key(|r| r.0);

    let mut cursor = 9 * 60; // 09:00
    let end_day = 18 * 60; // 18:00
    let mut free = Vec::new();
    for (bs, be) in busy_ranges {
        if bs > cursor + 30 {
            free.push(format!(
                "{:02}:{:02}-{:02}:{:02}",
                cursor / 60,
                cursor % 60,
                bs / 60,
                bs % 60
            ));
        }
        if be > cursor {
            cursor = be;
        }
    }
    if cursor + 30 < end_day {
        free.push(format!(
            "{:02}:{:02}-{:02}:{:02}",
            cursor / 60,
            cursor % 60,
            end_day / 60,
            end_day % 60
        ));
    }
    free
}

/// Computes delta ("anything new since the briefing") comparing `current` against `previous`.
pub fn compute_briefing_delta(
    previous: &MorningBriefingReport,
    current: &MorningBriefingReport,
) -> String {
    let prev_ids: HashSet<&str> = previous
        .all_classified
        .iter()
        .map(|e| e.email_id.as_str())
        .collect();
    let new_emails: Vec<&ClassifiedEmail> = current
        .all_classified
        .iter()
        .filter(|e| !prev_ids.contains(e.email_id.as_str()))
        .collect();

    if new_emails.is_empty() {
        return "Nothing new since your last morning briefing.".to_string();
    }
    let mut out = format!(
        "{} new item(s) since your last briefing:\n",
        new_emails.len()
    );
    for em in new_emails.iter().take(8) {
        out.push_str(&format!(
            "- [{} · {}] {}: {}\n",
            em.account_label,
            em.category.label(),
            em.from,
            em.summary
        ));
    }
    out
}

/// Builds a 30–60s spoken TTS summary (priorities first, skips promotional lists).
pub fn format_briefing_spoken_summary(
    report: &MorningBriefingReport,
    lang: BriefingLanguage,
) -> String {
    let mut lines = Vec::new();
    match lang {
        BriefingLanguage::English => {
            lines.push("Good morning. Here is your Ruby briefing.".to_string())
        }
        BriefingLanguage::Hinglish => {
            lines.push("Good morning! Aaj ka Ruby briefing yeh hai.".to_string())
        }
    }

    if report.top_priorities.is_empty() {
        lines.push("No urgent priorities right now.".to_string());
    } else {
        lines.push(format!("Top {} priorities:", report.top_priorities.len()));
        for p in &report.top_priorities {
            lines.push(format!("{}.", p.title));
        }
    }

    if !report.schedule.is_empty() {
        lines.push(format!(
            "You have {} calendar items today.",
            report.schedule.len()
        ));
        for s in report.schedule.iter().take(3) {
            lines.push(format!("{} at {}.", s.title, s.time_range));
        }
    }

    if !report.todays_alarms.is_empty() {
        lines.push(format!(
            "{} alarm(s) set for today.",
            report.todays_alarms.len()
        ));
    }

    lines.join(" ")
}

/// Answers follow-up questions from the stored briefing data (no new model/network call required).
pub fn answer_briefing_followup(
    report: &MorningBriefingReport,
    query: &str,
    tz_offset_secs: i32,
) -> Option<String> {
    let lower = query.trim().to_ascii_lowercase();

    // "what's free at 3 pm" / "am I free at 15:00"
    if lower.contains("free at") || lower.contains("free around") {
        let re = regex::Regex::new(r"(\d{1,2})(?::(\d{2}))?\s*(am|pm)?").unwrap();
        if let Some(caps) = re.captures(&lower) {
            let mut h: u32 = caps[1].parse().ok()?;
            let m: u32 = caps
                .get(2)
                .and_then(|x| x.as_str().parse().ok())
                .unwrap_or(0);
            if let Some(ap) = caps.get(3) {
                if ap.as_str() == "pm" && h < 12 {
                    h += 12;
                } else if ap.as_str() == "am" && h == 12 {
                    h = 0;
                }
            }
            let target_mins = h * 60 + m;
            let tz = fixed_offset(tz_offset_secs);
            for ev in &report.raw_events {
                if ev.all_day {
                    continue;
                }
                let s = ev.start_utc.with_timezone(&tz);
                let e = ev.end_utc.with_timezone(&tz);
                let sm = s.hour() * 60 + s.minute();
                let em = e.hour() * 60 + e.minute();
                if target_mins >= sm && target_mins < em {
                    return Some(format!(
                        "You are busy then: \"{}\" ({:02}:{:02}-{:02}:{:02}).",
                        ev.title,
                        s.hour(),
                        s.minute(),
                        e.hour(),
                        e.minute()
                    ));
                }
            }
            return Some(format!("Yes, {:02}:{:02} is free on your calendar.", h, m));
        }
    }

    // "read the one from <sender>" / "what's the deadline in the IIIT mail"
    if lower.contains("read the one from")
        || lower.contains("deadline in")
        || lower.contains("mail from")
    {
        let keyword = lower
            .replace("read the one from", "")
            .replace("what's the deadline in the", "")
            .replace("whats the deadline in the", "")
            .replace("deadline in", "")
            .replace("mail from", "")
            .replace("mail", "")
            .replace("email", "")
            .trim()
            .trim_end_matches('?')
            .trim()
            .to_string();
        if !keyword.is_empty() {
            if let Some(found) = report.all_classified.iter().find(|e| {
                e.from.to_ascii_lowercase().contains(&keyword)
                    || e.subject.to_ascii_lowercase().contains(&keyword)
                    || e.summary.to_ascii_lowercase().contains(&keyword)
            }) {
                let deadline_note = found
                    .due_date
                    .as_deref()
                    .map(|d| format!(" Deadline: {d}."))
                    .unwrap_or_default();
                return Some(format!(
                    "[{}] From {} — \"{}\": {}{}",
                    found.account_label, found.from, found.subject, found.summary, deadline_note
                ));
            }
            return Some(format!(
                "No email matching '{keyword}' was found in the current briefing."
            ));
        }
    }

    None
}
