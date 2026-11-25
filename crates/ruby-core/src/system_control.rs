//! System Control (Part 2.5).
//! Real OS calls behind Part 0 traits: volume, brightness, lock screen,
//! battery status, media keys, open/close/focus app, top 5 CPU/RAM processes,
//! and confirmation-gated dangerous actions (shutdown, restart, sleep, kill).

use ruby_platform::os_traits::{
    BrightnessController, MediaKey, MediaKeyController, PowerController, ProcessController,
    VolumeController, WindowController,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemControlCommand {
    GetVolume,
    SetVolume(u8),
    AdjustVolume(i8),
    SetMute(bool),
    GetBrightness,
    SetBrightness(u8),
    BatteryStatus,
    LockScreen,
    Media(MediaKey),
    OpenApp(String),
    FocusApp(String),
    CloseApp {
        app: String,
        confirmed_unsaved: bool,
    },
    TopProcesses,
    Shutdown,
    Restart,
    Sleep,
    KillProcess(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SystemControlOutcome {
    Completed(String),
    RequiresConfirmation {
        action_key: String,
        description: String,
    },
    NeedsUnsavedWorkCheck {
        app: String,
        prompt: String,
    },
}

pub fn parse_system_control_command(input: &str) -> Option<SystemControlCommand> {
    let q = input.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }

    if q.contains("what's using my cpu")
        || q.contains("whats using my cpu")
        || q.contains("what's using my ram")
        || q.contains("whats using my ram")
        || q.contains("top processes")
        || q.contains("cpu/ram")
    {
        return Some(SystemControlCommand::TopProcesses);
    }

    if q == "battery" || q.contains("battery status") || q.contains("check battery") {
        return Some(SystemControlCommand::BatteryStatus);
    }

    if q == "lock screen" || q == "lock my pc" || q == "lock computer" {
        return Some(SystemControlCommand::LockScreen);
    }

    if q == "shutdown" || q == "shut down" || q == "shut down my pc" {
        return Some(SystemControlCommand::Shutdown);
    }
    if q == "restart" || q == "reboot" || q == "restart my pc" {
        return Some(SystemControlCommand::Restart);
    }
    if q == "sleep" || q == "sleep pc" || q == "put pc to sleep" {
        return Some(SystemControlCommand::Sleep);
    }

    if let Some(rest) = q.strip_prefix("kill process ") {
        if let Ok(pid) = rest.trim().parse::<u32>() {
            return Some(SystemControlCommand::KillProcess(pid));
        }
    }

    if q == "mute" || q == "mute volume" {
        return Some(SystemControlCommand::SetMute(true));
    }
    if q == "unmute" || q == "unmute volume" {
        return Some(SystemControlCommand::SetMute(false));
    }
    if q == "volume up" || q == "increase volume" {
        return Some(SystemControlCommand::AdjustVolume(10));
    }
    if q == "volume down" || q == "decrease volume" {
        return Some(SystemControlCommand::AdjustVolume(-10));
    }
    if q.contains("set volume") || q.starts_with("volume ") {
        if let Some(pct) = extract_percent(&q) {
            return Some(SystemControlCommand::SetVolume(pct));
        }
        if q == "volume" || q == "get volume" {
            return Some(SystemControlCommand::GetVolume);
        }
    }

    if q.contains("set brightness") || q.starts_with("brightness ") || q == "brightness" {
        if let Some(pct) = extract_percent(&q) {
            return Some(SystemControlCommand::SetBrightness(pct));
        }
        if q == "brightness" || q == "get brightness" {
            return Some(SystemControlCommand::GetBrightness);
        }
    }

    if q == "play" || q == "pause" || q == "play/pause" || q == "play pause" {
        return Some(SystemControlCommand::Media(MediaKey::PlayPause));
    }
    if q == "next track" || q == "next song" {
        return Some(SystemControlCommand::Media(MediaKey::Next));
    }
    if q == "previous track" || q == "prev track" || q == "previous song" {
        return Some(SystemControlCommand::Media(MediaKey::Previous));
    }

    if let Some(app) = q.strip_prefix("focus ") {
        let trimmed = app.trim();
        if !trimmed.is_empty() {
            return Some(SystemControlCommand::FocusApp(trimmed.to_string()));
        }
    }
    if let Some(app) = q.strip_prefix("close ") {
        let trimmed = app.trim();
        if !trimmed.is_empty() {
            return Some(SystemControlCommand::CloseApp {
                app: trimmed.to_string(),
                confirmed_unsaved: false,
            });
        }
    }
    if let Some(app) = q.strip_prefix("open ") {
        let trimmed = app.trim();
        if [
            "notepad",
            "calc",
            "calculator",
            "mspaint",
            "code",
            "vscode",
            "explorer",
        ]
        .contains(&trimmed)
        {
            return Some(SystemControlCommand::OpenApp(trimmed.to_string()));
        }
    }

    None
}

fn extract_percent(s: &str) -> Option<u8> {
    for tok in s.split_whitespace() {
        let clean = tok.trim_end_matches('%');
        if let Ok(v) = clean.parse::<u16>() {
            if v <= 100 {
                return Some(v as u8);
            }
        }
    }
    None
}

pub struct SystemControlHandles<'a> {
    pub volume: &'a dyn VolumeController,
    pub brightness: &'a dyn BrightnessController,
    pub power: &'a dyn PowerController,
    pub media: &'a dyn MediaKeyController,
    pub window: &'a dyn WindowController,
    pub process: &'a dyn ProcessController,
}

pub fn execute_system_control(
    cmd: SystemControlCommand,
    os: &SystemControlHandles<'_>,
) -> Result<SystemControlOutcome, String> {
    match cmd {
        SystemControlCommand::GetVolume => {
            let v = os.volume.get_volume()?;
            Ok(SystemControlOutcome::Completed(format!(
                "Volume is {}% (muted: {}).",
                v.percent, v.muted
            )))
        }
        SystemControlCommand::SetVolume(p) => {
            let v = os.volume.set_volume(p)?;
            Ok(SystemControlOutcome::Completed(format!(
                "Volume is now {}% (muted: {}).",
                v.percent, v.muted
            )))
        }
        SystemControlCommand::AdjustVolume(d) => {
            let v = os.volume.adjust_volume(d)?;
            Ok(SystemControlOutcome::Completed(format!(
                "Volume is now {}% (muted: {}).",
                v.percent, v.muted
            )))
        }
        SystemControlCommand::SetMute(m) => {
            let v = os.volume.set_mute(m)?;
            Ok(SystemControlOutcome::Completed(format!(
                "Volume is now {}% (muted: {}).",
                v.percent, v.muted
            )))
        }
        SystemControlCommand::GetBrightness => {
            let b = os.brightness.get_brightness()?;
            Ok(SystemControlOutcome::Completed(format!(
                "Screen brightness is {b}%."
            )))
        }
        SystemControlCommand::SetBrightness(p) => {
            let b = os.brightness.set_brightness(p)?;
            Ok(SystemControlOutcome::Completed(format!(
                "Screen brightness is now {b}%."
            )))
        }
        SystemControlCommand::BatteryStatus => {
            let info = os.power.battery_status()?;
            if !info.battery_present {
                return Ok(SystemControlOutcome::Completed(
                    "No battery detected (running on AC power).".to_string(),
                ));
            }
            let pct = info
                .percent
                .map(|p| format!("{p}%"))
                .unwrap_or_else(|| "unknown".to_string());
            let power_src = if info.on_ac { "AC power" } else { "battery" };
            let state = if info.charging { ", charging" } else { "" };
            Ok(SystemControlOutcome::Completed(format!(
                "Battery is at {pct} on {power_src}{state}."
            )))
        }
        SystemControlCommand::LockScreen => {
            os.power.lock_screen()?;
            Ok(SystemControlOutcome::Completed(
                "Workstation locked.".to_string(),
            ))
        }
        SystemControlCommand::Media(key) => {
            os.media.send_media_key(key)?;
            Ok(SystemControlOutcome::Completed(format!(
                "Media key sent: {key:?}."
            )))
        }
        SystemControlCommand::OpenApp(app) => {
            let cleaned = app.trim().to_ascii_lowercase();
            let normalized = if cleaned == "vscode" {
                "code"
            } else {
                cleaned.as_str()
            };
            if !ruby_actions::AllowlistedActionExecutor::ALLOWED_APPS.contains(&normalized) {
                return Err(format!(
                    "Application '{app}' is not on the approved launch allowlist."
                ));
            }
            let pid = os.process.launch_app(normalized)?;
            Ok(SystemControlOutcome::Completed(format!(
                "Launched {normalized} (PID {pid})."
            )))
        }
        SystemControlCommand::FocusApp(app) => {
            let msg = os.window.focus_app(&app)?;
            Ok(SystemControlOutcome::Completed(msg))
        }
        SystemControlCommand::CloseApp {
            app,
            confirmed_unsaved,
        } => {
            if !confirmed_unsaved {
                return Ok(SystemControlOutcome::NeedsUnsavedWorkCheck {
                    app: app.clone(),
                    prompt: format!(
                        "I cannot detect whether '{app}' has unsaved work. Confirm you want to close '{app}'?"
                    ),
                });
            }
            let msg = os.window.close_app(&app)?;
            Ok(SystemControlOutcome::Completed(msg))
        }
        SystemControlCommand::TopProcesses => {
            let procs = os.process.top_processes(5)?;
            if procs.is_empty() {
                return Ok(SystemControlOutcome::Completed(
                    "No running processes reported.".to_string(),
                ));
            }
            let lines: Vec<String> = procs
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    format!(
                        "{}. {} (PID {}): {:.1} MB RAM, {:.1}s CPU",
                        i + 1,
                        p.name,
                        p.pid,
                        p.memory_mb,
                        p.cpu_seconds
                    )
                })
                .collect();
            Ok(SystemControlOutcome::Completed(format!(
                "Top 5 processes (read-only):\n{}",
                lines.join("\n")
            )))
        }
        SystemControlCommand::Shutdown => Ok(SystemControlOutcome::RequiresConfirmation {
            action_key: "system:shutdown".to_string(),
            description: "Shut down the PC immediately".to_string(),
        }),
        SystemControlCommand::Restart => Ok(SystemControlOutcome::RequiresConfirmation {
            action_key: "system:restart".to_string(),
            description: "Restart the PC immediately".to_string(),
        }),
        SystemControlCommand::Sleep => Ok(SystemControlOutcome::RequiresConfirmation {
            action_key: "system:sleep".to_string(),
            description: "Put the PC to sleep".to_string(),
        }),
        SystemControlCommand::KillProcess(pid) => Ok(SystemControlOutcome::RequiresConfirmation {
            action_key: format!("system:kill:{pid}"),
            description: format!("Terminate process PID {pid}"),
        }),
    }
}

pub fn execute_confirmed_dangerous_system_action(
    action_key: &str,
    os: &SystemControlHandles<'_>,
) -> Result<String, String> {
    if action_key == "system:shutdown" {
        os.power.shutdown()?;
        Ok("Shutdown initiated.".to_string())
    } else if action_key == "system:restart" {
        os.power.restart()?;
        Ok("Restart initiated.".to_string())
    } else if action_key == "system:sleep" {
        os.power.sleep()?;
        Ok("Sleep initiated.".to_string())
    } else if let Some(pid_str) = action_key.strip_prefix("system:kill:") {
        let pid = pid_str
            .parse::<u32>()
            .map_err(|_| format!("Invalid PID in action_key: {action_key}"))?;
        os.process.kill_process(pid)?;
        Ok(format!("Terminated process PID {pid}."))
    } else {
        Err(format!("Unknown system action key: {action_key}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ruby_platform::os_traits::fake::RecordingOs;

    #[test]
    fn test_system_control_effect_tests_with_recording_fake() {
        let os = RecordingOs::new();
        let handles = SystemControlHandles {
            volume: &os,
            brightness: &os,
            power: &os,
            media: &os,
            window: &os,
            process: &os,
        };

        let v = execute_system_control(SystemControlCommand::SetVolume(40), &handles).unwrap();
        assert_eq!(
            v,
            SystemControlOutcome::Completed("Volume is now 40% (muted: false).".to_string())
        );

        let b = execute_system_control(SystemControlCommand::SetBrightness(55), &handles).unwrap();
        assert_eq!(
            b,
            SystemControlOutcome::Completed("Screen brightness is now 55%.".to_string())
        );

        let bat = execute_system_control(SystemControlCommand::BatteryStatus, &handles).unwrap();
        assert!(matches!(bat, SystemControlOutcome::Completed(s) if s.contains("82%")));

        execute_system_control(SystemControlCommand::LockScreen, &handles).unwrap();
        execute_system_control(SystemControlCommand::Media(MediaKey::PlayPause), &handles).unwrap();
        execute_system_control(SystemControlCommand::OpenApp("notepad".into()), &handles).unwrap();
        execute_system_control(SystemControlCommand::FocusApp("notepad".into()), &handles).unwrap();

        // CloseApp without unsaved check asks first
        let close_ask = execute_system_control(
            SystemControlCommand::CloseApp {
                app: "notepad".into(),
                confirmed_unsaved: false,
            },
            &handles,
        )
        .unwrap();
        assert!(matches!(
            close_ask,
            SystemControlOutcome::NeedsUnsavedWorkCheck { .. }
        ));

        // CloseApp after confirmation executes close_app
        execute_system_control(
            SystemControlCommand::CloseApp {
                app: "notepad".into(),
                confirmed_unsaved: true,
            },
            &handles,
        )
        .unwrap();

        let top = execute_system_control(SystemControlCommand::TopProcesses, &handles).unwrap();
        assert!(matches!(top, SystemControlOutcome::Completed(s) if s.contains("chrome.exe")));

        // Dangerous actions require confirmation, never execute directly
        let shut = execute_system_control(SystemControlCommand::Shutdown, &handles).unwrap();
        assert!(matches!(
            shut,
            SystemControlOutcome::RequiresConfirmation { .. }
        ));
        assert!(!os.calls().iter().any(|c| c == "shutdown"));

        // Confirmed dangerous action executes
        execute_confirmed_dangerous_system_action("system:kill:999", &handles).unwrap();

        let calls = os.calls();
        assert!(calls.contains(&"set_volume:40".to_string()));
        assert!(calls.contains(&"set_brightness:55".to_string()));
        assert!(calls.contains(&"battery_status".to_string()));
        assert!(calls.contains(&"lock_screen".to_string()));
        assert!(calls.contains(&"media_key:PlayPause".to_string()));
        assert!(calls.contains(&"launch_app:notepad->pid=4242".to_string()));
        assert!(calls.contains(&"focus_app:notepad".to_string()));
        assert!(calls.contains(&"close_app:notepad".to_string()));
        assert!(calls.contains(&"top_processes:5".to_string()));
        assert!(calls.contains(&"kill_process:999".to_string()));
    }
}
