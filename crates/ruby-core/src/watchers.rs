//! Proactive Watchers ("Heartbeat", Part 2.1).
//! Runs cheap local checks on an interval, notifies ONLY on state changes,
//! enforces quiet hours (default 23:00-07:00), deduplicates with cooldown,
//! and dispatches Windows toast + static console notice + optional Telegram push.

use chrono::{DateTime, NaiveTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ruby_platform::os_traits::{BatteryInfo, OsClock, PowerController};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatcherKind {
    Battery,
    Internet,
    Disk,
    Tasks,
    Health,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatcherConfig {
    pub battery_enabled: bool,
    pub internet_enabled: bool,
    pub disk_enabled: bool,
    pub tasks_enabled: bool,
    pub health_enabled: bool,
    pub telegram_push: bool,
    pub quiet_hours_enabled: bool,
    /// Local time HH:MM (default "23:00")
    pub quiet_start: String,
    /// Local time HH:MM (default "07:00")
    pub quiet_end: String,
    pub disk_threshold_gb: u64,
    pub battery_low_percent: u8,
    pub cooldown_secs: i64,
    pub check_interval_secs: i64,
}

impl Default for WatcherConfig {
    fn default() -> Self {
        Self {
            battery_enabled: true, // All default OFF except battery
            internet_enabled: false,
            disk_enabled: false,
            tasks_enabled: false,
            health_enabled: false,
            telegram_push: false,
            quiet_hours_enabled: true,
            quiet_start: "23:00".to_string(),
            quiet_end: "07:00".to_string(),
            disk_threshold_gb: 10,
            battery_low_percent: 20,
            cooldown_secs: 300,
            check_interval_secs: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatcherAlert {
    pub kind: WatcherKind,
    pub dedup_key: String,
    pub title: String,
    pub message: String,
    pub timestamp_utc: String,
    pub send_telegram: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WatcherInputs {
    pub battery: Option<BatteryInfo>,
    pub internet_online: Option<bool>,
    pub disk_free_gb: Option<u64>,
    pub completed_or_failed_tasks: Vec<(String, String, bool)>, // (id, title, succeeded)
    pub provider_failure_count: u32,
    pub api_key_invalid: bool,
    pub gmail_token_expired: bool,
}

pub trait NetworkProbe: Send + Sync {
    fn is_online(&self) -> bool;
}

pub trait DiskSpaceProbe: Send + Sync {
    fn free_gb(&self, drive_root: &str) -> Option<u64>;
}

pub struct SystemNetworkProbe;

impl NetworkProbe for SystemNetworkProbe {
    fn is_online(&self) -> bool {
        use std::net::{SocketAddr, TcpStream};
        use std::time::Duration;
        let addr: SocketAddr = ([1, 1, 1, 1], 443).into();
        TcpStream::connect_timeout(&addr, Duration::from_millis(800)).is_ok()
    }
}

pub struct SystemDiskProbe;

impl DiskSpaceProbe for SystemDiskProbe {
    fn free_gb(&self, drive_root: &str) -> Option<u64> {
        ruby_platform::os_traits::disk_free_gb(drive_root)
    }
}

#[derive(Debug, Default)]
struct WatcherPrevState {
    last_check_at: Option<DateTime<Utc>>,
    last_battery_state: Option<String>,
    last_internet_online: Option<bool>,
    last_disk_low: Option<bool>,
    seen_task_events: HashMap<String, bool>,
    last_health_state: Option<String>,
    last_alert_by_key: HashMap<String, DateTime<Utc>>,
}

pub struct WatcherEngine {
    clock: Arc<dyn OsClock>,
    config: Arc<Mutex<WatcherConfig>>,
    prev: Arc<Mutex<WatcherPrevState>>,
}

impl WatcherEngine {
    pub fn new(clock: Arc<dyn OsClock>, config: WatcherConfig) -> Self {
        Self {
            clock,
            config: Arc::new(Mutex::new(config)),
            prev: Arc::new(Mutex::new(WatcherPrevState::default())),
        }
    }

    pub fn config(&self) -> WatcherConfig {
        self.config.lock().unwrap().clone()
    }

    pub fn update_config(&self, next: WatcherConfig) {
        *self.config.lock().unwrap() = next;
    }

    pub fn is_quiet_hours(&self, local_time: NaiveTime) -> bool {
        let cfg = self.config.lock().unwrap();
        if !cfg.quiet_hours_enabled {
            return false;
        }
        let start = NaiveTime::parse_from_str(&cfg.quiet_start, "%H:%M")
            .unwrap_or_else(|_| NaiveTime::from_hms_opt(23, 0, 0).unwrap());
        let end = NaiveTime::parse_from_str(&cfg.quiet_end, "%H:%M")
            .unwrap_or_else(|_| NaiveTime::from_hms_opt(7, 0, 0).unwrap());

        if start <= end {
            local_time >= start && local_time < end
        } else {
            local_time >= start || local_time < end
        }
    }

    /// Evaluates watchers and returns only NEW / changed alerts outside quiet hours
    /// and outside the cooldown window.
    pub fn evaluate(&self, inputs: WatcherInputs, force_now: bool) -> Vec<WatcherAlert> {
        let now_utc = self.clock.now_utc();
        let local_now = now_utc.with_timezone(&chrono::Local);
        let local_time =
            NaiveTime::from_hms_opt(local_now.hour(), local_now.minute(), local_now.second())
                .unwrap();

        let cfg = self.config.lock().unwrap().clone();
        let mut prev = self.prev.lock().unwrap();

        if !force_now {
            if let Some(last) = prev.last_check_at {
                if (now_utc - last).num_seconds() < cfg.check_interval_secs {
                    return Vec::new();
                }
            }
        }
        prev.last_check_at = Some(now_utc);

        let quiet = self.is_quiet_hours(local_time);
        let mut candidates: Vec<(WatcherKind, String, String, String)> = Vec::new();

        // 1. Battery watcher
        if cfg.battery_enabled {
            if let Some(ref b) = inputs.battery {
                if b.battery_present {
                    let state = if b.on_ac && b.percent.unwrap_or(0) >= 98 {
                        "full".to_string()
                    } else if !b.on_ac && b.percent.unwrap_or(100) <= cfg.battery_low_percent {
                        "low".to_string()
                    } else if !b.on_ac {
                        "unplugged".to_string()
                    } else {
                        "charging".to_string()
                    };

                    if let Some(ref old) = prev.last_battery_state {
                        if old != &state {
                            let pct = b
                                .percent
                                .map(|p| format!("{p}%"))
                                .unwrap_or_else(|| "unknown".to_string());
                            match state.as_str() {
                                "low" => candidates.push((
                                    WatcherKind::Battery,
                                    "battery:low".to_string(),
                                    "Battery Low".to_string(),
                                    format!("Battery is at {pct}. Please plug in your charger."),
                                )),
                                "full" => candidates.push((
                                    WatcherKind::Battery,
                                    "battery:full".to_string(),
                                    "Battery Full".to_string(),
                                    format!("Battery is {pct} and plugged in."),
                                )),
                                "unplugged" => candidates.push((
                                    WatcherKind::Battery,
                                    "battery:unplugged".to_string(),
                                    "Power Unplugged".to_string(),
                                    format!("Laptop switched to battery ({pct})."),
                                )),
                                _ => {}
                            }
                        }
                    }
                    prev.last_battery_state = Some(state);
                }
            }
        }

        // 2. Internet watcher
        if cfg.internet_enabled {
            if let Some(online) = inputs.internet_online {
                if let Some(old) = prev.last_internet_online {
                    if old != online {
                        if online {
                            candidates.push((
                                WatcherKind::Internet,
                                "internet:restored".to_string(),
                                "Internet Restored".to_string(),
                                "Network connectivity is back online.".to_string(),
                            ));
                        } else {
                            candidates.push((
                                WatcherKind::Internet,
                                "internet:lost".to_string(),
                                "Internet Lost".to_string(),
                                "No internet connection detected.".to_string(),
                            ));
                        }
                    }
                }
                prev.last_internet_online = Some(online);
            }
        }

        // 3. Disk watcher
        if cfg.disk_enabled {
            if let Some(free_gb) = inputs.disk_free_gb {
                let is_low = free_gb < cfg.disk_threshold_gb;
                if prev.last_disk_low != Some(is_low) {
                    if is_low {
                        candidates.push((
                            WatcherKind::Disk,
                            "disk:low".to_string(),
                            "Low Disk Space".to_string(),
                            format!(
                                "Drive free space dropped to {free_gb} GB (threshold: {} GB).",
                                cfg.disk_threshold_gb
                            ),
                        ));
                    }
                    prev.last_disk_low = Some(is_low);
                }
            }
        }

        // 4. Long-running tasks / Mission Mode watcher
        if cfg.tasks_enabled {
            for (id, title, succeeded) in inputs.completed_or_failed_tasks {
                if !prev.seen_task_events.contains_key(&id) {
                    prev.seen_task_events.insert(id.clone(), succeeded);
                    let status = if succeeded { "finished" } else { "failed" };
                    candidates.push((
                        WatcherKind::Tasks,
                        format!("task:{id}:{status}"),
                        format!("Task {status}"),
                        format!("Ruby task '{title}' {status}."),
                    ));
                }
            }
        }

        // 5. Ruby own health watcher
        if cfg.health_enabled {
            let health_state = if inputs.api_key_invalid {
                "key_invalid".to_string()
            } else if inputs.gmail_token_expired {
                "gmail_expired".to_string()
            } else if inputs.provider_failure_count >= 3 {
                "provider_failures".to_string()
            } else {
                "ok".to_string()
            };
            if prev.last_health_state.as_deref() != Some(&health_state) {
                match health_state.as_str() {
                    "key_invalid" => candidates.push((
                        WatcherKind::Health,
                        "health:key_invalid".to_string(),
                        "Ruby Health: API Key Invalid".to_string(),
                        "Primary model API key appears invalid. Check Settings > Providers."
                            .to_string(),
                    )),
                    "gmail_expired" => candidates.push((
                        WatcherKind::Health,
                        "health:gmail_expired".to_string(),
                        "Ruby Health: Gmail Token Expired".to_string(),
                        "Google OAuth session expired (invalid_grant). Reconnect in Settings > Morning Briefing."
                            .to_string(),
                    )),
                    "provider_failures" => candidates.push((
                        WatcherKind::Health,
                        "health:provider_failures".to_string(),
                        "Ruby Health: Provider Failures".to_string(),
                        format!(
                            "Model provider failures piling up ({} consecutive failures).",
                            inputs.provider_failure_count
                        ),
                    )),
                    _ => {}
                }
                prev.last_health_state = Some(health_state);
            }
        }

        if quiet {
            return Vec::new();
        }

        let mut emitted = Vec::new();
        for (kind, key, title, message) in candidates {
            let on_cooldown = prev
                .last_alert_by_key
                .get(&key)
                .map(|last| (now_utc - *last).num_seconds() < cfg.cooldown_secs)
                .unwrap_or(false);
            if on_cooldown {
                continue;
            }
            prev.last_alert_by_key.insert(key.clone(), now_utc);
            emitted.push(WatcherAlert {
                kind,
                dedup_key: key,
                title,
                message,
                timestamp_utc: now_utc.to_rfc3339(),
                send_telegram: cfg.telegram_push,
            });
        }
        emitted
    }
}

pub fn collect_system_watcher_inputs(
    power: &dyn PowerController,
    net: &dyn NetworkProbe,
    disk: &dyn DiskSpaceProbe,
    cfg: &WatcherConfig,
    drive_root: &str,
) -> WatcherInputs {
    WatcherInputs {
        battery: if cfg.battery_enabled {
            power.battery_status().ok()
        } else {
            None
        },
        internet_online: if cfg.internet_enabled {
            Some(net.is_online())
        } else {
            None
        },
        disk_free_gb: if cfg.disk_enabled {
            disk.free_gb(drive_root)
        } else {
            None
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use ruby_platform::os_traits::fake::RecordingOs;

    #[test]
    fn test_watcher_defaults_only_battery_on() {
        let cfg = WatcherConfig::default();
        assert!(cfg.battery_enabled);
        assert!(!cfg.internet_enabled);
        assert!(!cfg.disk_enabled);
        assert!(!cfg.tasks_enabled);
        assert!(!cfg.health_enabled);
    }

    #[test]
    fn test_watcher_change_detection_and_cooldown_with_mock_clock() {
        let os = Arc::new(RecordingOs::new());
        // Pick 12:00 UTC -> 17:30 IST (outside 23:00-07:00 quiet hours)
        os.state.lock().unwrap().now = Some(Utc.with_ymd_and_hms(2026, 11, 25, 6, 30, 0).unwrap());

        let cfg = WatcherConfig {
            quiet_hours_enabled: false,
            internet_enabled: true,
            cooldown_secs: 300,
            ..Default::default()
        };
        let engine = WatcherEngine::new(os.clone(), cfg);

        // Initial baseline -> no alert (only establishes baseline)
        let first = engine.evaluate(
            WatcherInputs {
                internet_online: Some(true),
                battery: Some(BatteryInfo {
                    percent: Some(80),
                    on_ac: true,
                    charging: true,
                    battery_present: true,
                }),
                ..Default::default()
            },
            true,
        );
        assert!(first.is_empty());

        // Internet drops -> 1 alert
        os.state.lock().unwrap().now = Some(Utc.with_ymd_and_hms(2026, 11, 25, 6, 31, 0).unwrap());
        let drop_alerts = engine.evaluate(
            WatcherInputs {
                internet_online: Some(false),
                ..Default::default()
            },
            true,
        );
        assert_eq!(drop_alerts.len(), 1);
        assert_eq!(drop_alerts[0].dedup_key, "internet:lost");

        // Rapid flap back & forth within cooldown -> internet:restored emits, second internet:lost suppressed
        os.state.lock().unwrap().now = Some(Utc.with_ymd_and_hms(2026, 11, 25, 6, 32, 0).unwrap());
        let up_alerts = engine.evaluate(
            WatcherInputs {
                internet_online: Some(true),
                ..Default::default()
            },
            true,
        );
        assert_eq!(up_alerts.len(), 1);
        assert_eq!(up_alerts[0].dedup_key, "internet:restored");

        os.state.lock().unwrap().now = Some(Utc.with_ymd_and_hms(2026, 11, 25, 6, 33, 0).unwrap());
        let suppressed = engine.evaluate(
            WatcherInputs {
                internet_online: Some(false),
                ..Default::default()
            },
            true,
        );
        assert!(suppressed.is_empty(), "cooldown must suppress repeat alert");
    }

    #[test]
    fn test_watcher_quiet_hours_suppresses_alerts() {
        let os = Arc::new(RecordingOs::new());
        let cfg = WatcherConfig {
            quiet_hours_enabled: true,
            quiet_start: "23:00".to_string(),
            quiet_end: "07:00".to_string(),
            ..Default::default()
        };
        let engine = WatcherEngine::new(os, cfg);
        assert!(engine.is_quiet_hours(NaiveTime::from_hms_opt(23, 30, 0).unwrap()));
        assert!(engine.is_quiet_hours(NaiveTime::from_hms_opt(2, 15, 0).unwrap()));
        assert!(!engine.is_quiet_hours(NaiveTime::from_hms_opt(12, 0, 0).unwrap()));
    }
}
