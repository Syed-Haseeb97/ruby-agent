//! Small, testable OS abstraction traits (Part 0 & Part 2.5) with Windows
//! native implementations and recording fakes for effect tests.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

pub trait OsClock: Send + Sync {
    fn now_utc(&self) -> DateTime<Utc>;
}

#[derive(Debug, Default, Clone)]
pub struct SystemOsClock;

impl OsClock for SystemOsClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

pub trait OsNotifier: Send + Sync {
    fn notify(&self, title: &str, body: &str) -> Result<(), String>;
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeState {
    pub percent: u8,
    pub muted: bool,
}

pub trait VolumeController: Send + Sync {
    fn get_volume(&self) -> Result<VolumeState, String>;
    fn set_volume(&self, percent: u8) -> Result<VolumeState, String>;
    fn adjust_volume(&self, delta: i8) -> Result<VolumeState, String>;
    fn set_mute(&self, muted: bool) -> Result<VolumeState, String>;
}

pub trait BrightnessController: Send + Sync {
    fn get_brightness(&self) -> Result<u8, String>;
    fn set_brightness(&self, percent: u8) -> Result<u8, String>;
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryInfo {
    pub percent: Option<u8>,
    pub on_ac: bool,
    pub charging: bool,
    pub battery_present: bool,
}

pub trait PowerController: Send + Sync {
    fn battery_status(&self) -> Result<BatteryInfo, String>;
    fn lock_screen(&self) -> Result<(), String>;
    fn sleep(&self) -> Result<(), String>;
    fn restart(&self) -> Result<(), String>;
    fn shutdown(&self) -> Result<(), String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    Stop,
}

pub trait MediaKeyController: Send + Sync {
    fn send_media_key(&self, key: MediaKey) -> Result<(), String>;
}

pub trait ClipboardController: Send + Sync {
    fn read_text(&self) -> Result<Option<String>, String>;
    fn write_text(&self, text: &str) -> Result<(), String>;
    fn capture_selection(&self, restore_delay_ms: u64) -> Result<String, String>;
    fn replace_selection(&self, text: &str) -> Result<(), String>;
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForegroundWindowInfo {
    pub title: String,
    pub process_name: String,
    pub pid: u32,
}

pub trait WindowController: Send + Sync {
    fn focus_app(&self, app_query: &str) -> Result<String, String>;
    fn close_app(&self, app_query: &str) -> Result<String, String>;
    fn foreground_window_info(&self) -> Result<ForegroundWindowInfo, String>;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcessUsage {
    pub pid: u32,
    pub name: String,
    pub memory_mb: f64,
    pub cpu_seconds: f64,
}

pub trait ProcessController: Send + Sync {
    fn launch_app(&self, app_name: &str) -> Result<u32, String>;
    fn open_path(&self, path: &str) -> Result<(), String>;
    fn open_uri(&self, uri: &str) -> Result<(), String>;
    fn top_processes(&self, limit: usize) -> Result<Vec<ProcessUsage>, String>;
    fn kill_process(&self, pid: u32) -> Result<(), String>;
}

pub trait StartupController: Send + Sync {
    fn set_windows_startup(&self, enable: bool, exe_path: &str) -> Result<bool, String>;
    fn is_windows_startup_enabled(&self) -> Result<bool, String>;
}

/// Recording fakes for Part 0 & Part 3 effect tests.
pub mod fake {
    use super::*;

    #[derive(Debug, Default)]
    pub struct FakeState {
        pub calls: Vec<String>,
        pub now: Option<DateTime<Utc>>,
        pub volume: VolumeState,
        pub brightness: u8,
        pub brightness_supported: bool,
        pub battery: BatteryInfo,
        pub clipboard: Option<String>,
        pub selection_text: String,
        pub foreground: ForegroundWindowInfo,
        pub processes: Vec<ProcessUsage>,
        pub next_pid: u32,
        pub startup_enabled: bool,
        pub startup_exe: Option<String>,
        pub fail_next: Option<String>,
    }

    impl FakeState {
        pub fn new() -> Self {
            Self {
                calls: Vec::new(),
                now: Some(Utc::now()),
                volume: VolumeState {
                    percent: 50,
                    muted: false,
                },
                brightness: 70,
                brightness_supported: true,
                battery: BatteryInfo {
                    percent: Some(82),
                    on_ac: false,
                    charging: false,
                    battery_present: true,
                },
                clipboard: Some("original clipboard".to_string()),
                selection_text: "selected text".to_string(),
                foreground: ForegroundWindowInfo {
                    title: "Untitled - Notepad".to_string(),
                    process_name: "notepad.exe".to_string(),
                    pid: 1234,
                },
                processes: vec![
                    ProcessUsage {
                        pid: 100,
                        name: "chrome.exe".to_string(),
                        memory_mb: 1200.0,
                        cpu_seconds: 45.2,
                    },
                    ProcessUsage {
                        pid: 200,
                        name: "Code.exe".to_string(),
                        memory_mb: 850.0,
                        cpu_seconds: 21.0,
                    },
                ],
                next_pid: 4242,
                startup_enabled: false,
                startup_exe: None,
                fail_next: None,
            }
        }
    }

    #[derive(Clone)]
    pub struct RecordingOs {
        pub state: Arc<Mutex<FakeState>>,
    }

    impl Default for RecordingOs {
        fn default() -> Self {
            Self {
                state: Arc::new(Mutex::new(FakeState::new())),
            }
        }
    }

    impl RecordingOs {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn calls(&self) -> Vec<String> {
            self.state.lock().unwrap().calls.clone()
        }

        fn check_fail(&self) -> Result<(), String> {
            let mut g = self.state.lock().unwrap();
            if let Some(err) = g.fail_next.take() {
                return Err(err);
            }
            Ok(())
        }
    }

    impl OsClock for RecordingOs {
        fn now_utc(&self) -> DateTime<Utc> {
            self.state.lock().unwrap().now.unwrap_or_else(Utc::now)
        }
    }

    impl OsNotifier for RecordingOs {
        fn notify(&self, title: &str, body: &str) -> Result<(), String> {
            self.check_fail()?;
            self.state
                .lock()
                .unwrap()
                .calls
                .push(format!("notify:{title}:{body}"));
            Ok(())
        }
    }

    impl VolumeController for RecordingOs {
        fn get_volume(&self) -> Result<VolumeState, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push("get_volume".to_string());
            Ok(g.volume)
        }

        fn set_volume(&self, percent: u8) -> Result<VolumeState, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            let v = percent.min(100);
            g.volume.percent = v;
            g.calls.push(format!("set_volume:{v}"));
            Ok(g.volume)
        }

        fn adjust_volume(&self, delta: i8) -> Result<VolumeState, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            let next = (g.volume.percent as i16 + delta as i16).clamp(0, 100) as u8;
            g.volume.percent = next;
            g.calls.push(format!("adjust_volume:{delta}->{next}"));
            Ok(g.volume)
        }

        fn set_mute(&self, muted: bool) -> Result<VolumeState, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.volume.muted = muted;
            g.calls.push(format!("set_mute:{muted}"));
            Ok(g.volume)
        }
    }

    impl BrightnessController for RecordingOs {
        fn get_brightness(&self) -> Result<u8, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            if !g.brightness_supported {
                return Err("Brightness control is not supported on this display".to_string());
            }
            g.calls.push("get_brightness".to_string());
            Ok(g.brightness)
        }

        fn set_brightness(&self, percent: u8) -> Result<u8, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            if !g.brightness_supported {
                return Err("Brightness control is not supported on this display".to_string());
            }
            let b = percent.min(100);
            g.brightness = b;
            g.calls.push(format!("set_brightness:{b}"));
            Ok(g.brightness)
        }
    }

    impl PowerController for RecordingOs {
        fn battery_status(&self) -> Result<BatteryInfo, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push("battery_status".to_string());
            Ok(g.battery.clone())
        }

        fn lock_screen(&self) -> Result<(), String> {
            self.check_fail()?;
            self.state
                .lock()
                .unwrap()
                .calls
                .push("lock_screen".to_string());
            Ok(())
        }

        fn sleep(&self) -> Result<(), String> {
            self.check_fail()?;
            self.state.lock().unwrap().calls.push("sleep".to_string());
            Ok(())
        }

        fn restart(&self) -> Result<(), String> {
            self.check_fail()?;
            self.state.lock().unwrap().calls.push("restart".to_string());
            Ok(())
        }

        fn shutdown(&self) -> Result<(), String> {
            self.check_fail()?;
            self.state
                .lock()
                .unwrap()
                .calls
                .push("shutdown".to_string());
            Ok(())
        }
    }

    impl MediaKeyController for RecordingOs {
        fn send_media_key(&self, key: MediaKey) -> Result<(), String> {
            self.check_fail()?;
            self.state
                .lock()
                .unwrap()
                .calls
                .push(format!("media_key:{key:?}"));
            Ok(())
        }
    }

    impl ClipboardController for RecordingOs {
        fn read_text(&self) -> Result<Option<String>, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push("clipboard_read".to_string());
            Ok(g.clipboard.clone())
        }

        fn write_text(&self, text: &str) -> Result<(), String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.clipboard = Some(text.to_string());
            g.calls.push(format!("clipboard_write:{text}"));
            Ok(())
        }

        fn capture_selection(&self, restore_delay_ms: u64) -> Result<String, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            let sel = g.selection_text.clone();
            g.calls
                .push(format!("capture_selection:delay={restore_delay_ms}"));
            Ok(sel)
        }

        fn replace_selection(&self, text: &str) -> Result<(), String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.selection_text = text.to_string();
            g.calls.push(format!("replace_selection:{text}"));
            Ok(())
        }
    }

    impl WindowController for RecordingOs {
        fn focus_app(&self, app_query: &str) -> Result<String, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push(format!("focus_app:{app_query}"));
            Ok(format!("Focused window matching '{app_query}'"))
        }

        fn close_app(&self, app_query: &str) -> Result<String, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push(format!("close_app:{app_query}"));
            Ok(format!("Closed window matching '{app_query}'"))
        }

        fn foreground_window_info(&self) -> Result<ForegroundWindowInfo, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push("foreground_window_info".to_string());
            Ok(g.foreground.clone())
        }
    }

    impl ProcessController for RecordingOs {
        fn launch_app(&self, app_name: &str) -> Result<u32, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            let pid = g.next_pid;
            g.next_pid += 1;
            g.calls.push(format!("launch_app:{app_name}->pid={pid}"));
            Ok(pid)
        }

        fn open_path(&self, path: &str) -> Result<(), String> {
            self.check_fail()?;
            self.state
                .lock()
                .unwrap()
                .calls
                .push(format!("open_path:{path}"));
            Ok(())
        }

        fn open_uri(&self, uri: &str) -> Result<(), String> {
            self.check_fail()?;
            self.state
                .lock()
                .unwrap()
                .calls
                .push(format!("open_uri:{uri}"));
            Ok(())
        }

        fn top_processes(&self, limit: usize) -> Result<Vec<ProcessUsage>, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push(format!("top_processes:{limit}"));
            Ok(g.processes.iter().take(limit).cloned().collect())
        }

        fn kill_process(&self, pid: u32) -> Result<(), String> {
            self.check_fail()?;
            self.state
                .lock()
                .unwrap()
                .calls
                .push(format!("kill_process:{pid}"));
            Ok(())
        }
    }

    impl StartupController for RecordingOs {
        fn set_windows_startup(&self, enable: bool, exe_path: &str) -> Result<bool, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.startup_enabled = enable;
            g.startup_exe = if enable {
                Some(exe_path.to_string())
            } else {
                None
            };
            g.calls
                .push(format!("set_windows_startup:{enable}:{exe_path}"));
            Ok(g.startup_enabled)
        }

        fn is_windows_startup_enabled(&self) -> Result<bool, String> {
            self.check_fail()?;
            let mut g = self.state.lock().unwrap();
            g.calls.push("is_windows_startup_enabled".to_string());
            Ok(g.startup_enabled)
        }
    }
}

/// Returns free disk space in GB for a given drive root (e.g. "C:\\" or "D:\\").
pub fn disk_free_gb(drive_root: &str) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = OsStr::new(drive_root)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_bytes_avail = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(wide.as_ptr()),
                Some(&mut free_bytes_avail),
                None,
                None,
            )
        };
        if ok.is_ok() {
            Some(free_bytes_avail / (1024 * 1024 * 1024))
        } else {
            None
        }
    }
    #[cfg(not(windows))]
    {
        let _ = drive_root;
        None
    }
}

/// Real Windows OS implementations behind the Part 0 traits.
#[cfg(windows)]
pub mod windows_native {
    use super::*;
    use std::process::Command;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Shutdown::LockWorkStation;
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_TERMINATE,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
        IsWindowVisible, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, WM_CLOSE,
    };

    #[derive(Debug, Default, Clone)]
    pub struct WindowsOsController;

    fn with_endpoint_volume<T>(
        f: impl FnOnce(&IAudioEndpointVolume) -> Result<T, String>,
    ) -> Result<T, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = hr.is_ok();
            let res = (|| {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                        .map_err(|e| format!("IMMDeviceEnumerator init failed: {e}"))?;
                let device = enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)
                    .map_err(|e| format!("No default audio render endpoint: {e}"))?;
                let vol: IAudioEndpointVolume = device
                    .Activate(CLSCTX_ALL, None)
                    .map_err(|e| format!("IAudioEndpointVolume activate failed: {e}"))?;
                f(&vol)
            })();
            if should_uninit {
                CoUninitialize();
            }
            res
        }
    }

    fn read_volume_state(vol: &IAudioEndpointVolume) -> Result<VolumeState, String> {
        unsafe {
            let scalar = vol
                .GetMasterVolumeLevelScalar()
                .map_err(|e| format!("GetMasterVolumeLevelScalar failed: {e}"))?;
            let muted = vol
                .GetMute()
                .map_err(|e| format!("GetMute failed: {e}"))?
                .as_bool();
            Ok(VolumeState {
                percent: (scalar * 100.0).round().clamp(0.0, 100.0) as u8,
                muted,
            })
        }
    }

    impl VolumeController for WindowsOsController {
        fn get_volume(&self) -> Result<VolumeState, String> {
            with_endpoint_volume(read_volume_state)
        }

        fn set_volume(&self, percent: u8) -> Result<VolumeState, String> {
            let clamped = percent.min(100);
            with_endpoint_volume(|vol| unsafe {
                vol.SetMasterVolumeLevelScalar(clamped as f32 / 100.0, std::ptr::null())
                    .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
                read_volume_state(vol)
            })
        }

        fn adjust_volume(&self, delta: i8) -> Result<VolumeState, String> {
            with_endpoint_volume(|vol| unsafe {
                let current = read_volume_state(vol)?;
                let target = (current.percent as i16 + delta as i16).clamp(0, 100) as u8;
                vol.SetMasterVolumeLevelScalar(target as f32 / 100.0, std::ptr::null())
                    .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
                read_volume_state(vol)
            })
        }

        fn set_mute(&self, muted: bool) -> Result<VolumeState, String> {
            with_endpoint_volume(|vol| unsafe {
                vol.SetMute(muted, std::ptr::null())
                    .map_err(|e| format!("SetMute failed: {e}"))?;
                read_volume_state(vol)
            })
        }
    }

    impl BrightnessController for WindowsOsController {
        fn get_brightness(&self) -> Result<u8, String> {
            let out = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness | Select-Object -First 1 -ExpandProperty CurrentBrightness)",
                ])
                .output()
                .map_err(|e| format!("Failed to query WMI brightness: {e}"))?;
            if !out.status.success() {
                return Err("Brightness control is not supported on this display".to_string());
            }
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            s.parse::<u8>()
                .map_err(|_| "Brightness control is not supported on this display".to_string())
        }

        fn set_brightness(&self, percent: u8) -> Result<u8, String> {
            let target = percent.min(100);
            let cmd = format!(
                "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Select-Object -First 1; if (-not $m) {{ exit 2 }}; $m | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1; Brightness={target}}} | Out-Null"
            );
            let out = Command::new("powershell")
                .args(["-NoProfile", "-Command", &cmd])
                .output()
                .map_err(|e| format!("Failed to set WMI brightness: {e}"))?;
            if !out.status.success() {
                return Err("Brightness control is not supported on this display".to_string());
            }
            self.get_brightness()
        }
    }

    impl PowerController for WindowsOsController {
        fn battery_status(&self) -> Result<BatteryInfo, String> {
            unsafe {
                let mut sps = SYSTEM_POWER_STATUS::default();
                GetSystemPowerStatus(&mut sps)
                    .map_err(|e| format!("GetSystemPowerStatus failed: {e}"))?;
                let battery_present = (sps.BatteryFlag & 128) == 0 && sps.BatteryFlag != 255;
                let percent = if sps.BatteryLifePercent <= 100 {
                    Some(sps.BatteryLifePercent)
                } else {
                    None
                };
                let on_ac = sps.ACLineStatus == 1;
                let charging = (sps.BatteryFlag & 8) != 0;
                Ok(BatteryInfo {
                    percent,
                    on_ac,
                    charging,
                    battery_present,
                })
            }
        }

        fn lock_screen(&self) -> Result<(), String> {
            unsafe { LockWorkStation().map_err(|e| format!("LockWorkStation failed: {e}")) }
        }

        fn sleep(&self) -> Result<(), String> {
            let status = Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .status()
                .map_err(|e| format!("Sleep command failed: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("Sleep command exited with {status}"))
            }
        }

        fn restart(&self) -> Result<(), String> {
            let status = Command::new("shutdown.exe")
                .args(["/r", "/t", "0"])
                .status()
                .map_err(|e| format!("Restart command failed: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("Restart exited with {status}"))
            }
        }

        fn shutdown(&self) -> Result<(), String> {
            let status = Command::new("shutdown.exe")
                .args(["/s", "/t", "0"])
                .status()
                .map_err(|e| format!("Shutdown command failed: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("Shutdown exited with {status}"))
            }
        }
    }

    impl MediaKeyController for WindowsOsController {
        fn send_media_key(&self, key: MediaKey) -> Result<(), String> {
            let vk: VIRTUAL_KEY = match key {
                MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
                MediaKey::Next => VK_MEDIA_NEXT_TRACK,
                MediaKey::Previous => VK_MEDIA_PREV_TRACK,
                MediaKey::Stop => VK_MEDIA_STOP,
            };
            let inputs = [
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYBD_EVENT_FLAGS(0),
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: 0,
                        },
                    },
                },
            ];
            let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
            if sent == 2 {
                Ok(())
            } else {
                Err(format!("SendInput sent {sent}/2 events for {key:?}"))
            }
        }
    }

    impl ClipboardController for WindowsOsController {
        fn read_text(&self) -> Result<Option<String>, String> {
            crate::text_injection::read_clipboard_unicode_text().map_err(|e| e.to_string())
        }

        fn write_text(&self, text: &str) -> Result<(), String> {
            crate::text_injection::write_clipboard_unicode_text(text).map_err(|e| e.to_string())
        }

        fn capture_selection(&self, restore_delay_ms: u64) -> Result<String, String> {
            crate::text_injection::capture_selection_with_clipboard_restore(restore_delay_ms)
                .map_err(|e| e.to_string())
        }

        fn replace_selection(&self, text: &str) -> Result<(), String> {
            crate::text_injection::paste_text_with_clipboard_restore(text)
                .map_err(|e| e.to_string())
        }
    }

    struct EnumMatch {
        query: String,
        matches: Vec<(HWND, u32, String)>,
    }

    unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len <= 0 {
            return BOOL(1);
        }
        let title = String::from_utf16_lossy(&buf[..len as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let state = &mut *(lparam.0 as *mut EnumMatch);
        let q = state.query.to_ascii_lowercase();
        let proc_name = process_name_for_pid(pid).unwrap_or_default();
        if title.to_ascii_lowercase().contains(&q) || proc_name.to_ascii_lowercase().contains(&q) {
            state.matches.push((hwnd, pid, title));
        }
        BOOL(1)
    }

    fn process_name_for_pid(pid: u32) -> Option<String> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut ok = Process32FirstW(snap, &mut entry).is_ok();
            let mut found = None;
            while ok {
                if entry.th32ProcessID == pid {
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    found = Some(String::from_utf16_lossy(&entry.szExeFile[..end]));
                    break;
                }
                ok = Process32NextW(snap, &mut entry).is_ok();
            }
            let _ = windows::Win32::Foundation::CloseHandle(snap);
            found
        }
    }

    impl WindowController for WindowsOsController {
        fn focus_app(&self, app_query: &str) -> Result<String, String> {
            let mut state = EnumMatch {
                query: app_query.trim().to_string(),
                matches: Vec::new(),
            };
            unsafe {
                let _ = EnumWindows(
                    Some(enum_windows_cb),
                    LPARAM(&mut state as *mut EnumMatch as isize),
                );
            }
            if let Some((hwnd, _pid, title)) = state.matches.first() {
                unsafe {
                    let _ = ShowWindow(*hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(*hwnd);
                }
                Ok(format!("Focused window: {title}"))
            } else {
                Err(format!("No visible window found matching '{app_query}'"))
            }
        }

        fn close_app(&self, app_query: &str) -> Result<String, String> {
            let mut state = EnumMatch {
                query: app_query.trim().to_string(),
                matches: Vec::new(),
            };
            unsafe {
                let _ = EnumWindows(
                    Some(enum_windows_cb),
                    LPARAM(&mut state as *mut EnumMatch as isize),
                );
            }
            if state.matches.is_empty() {
                return Err(format!("No visible window found matching '{app_query}'"));
            }
            let mut closed = Vec::new();
            for (hwnd, _pid, title) in state.matches {
                unsafe {
                    PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0))
                        .map_err(|e| format!("WM_CLOSE failed for '{title}': {e}"))?;
                }
                closed.push(title);
            }
            Ok(format!("Sent close signal to: {}", closed.join(", ")))
        }

        fn foreground_window_info(&self) -> Result<ForegroundWindowInfo, String> {
            unsafe {
                let hwnd = GetForegroundWindow();
                if hwnd.0.is_null() {
                    return Err("No foreground window".to_string());
                }
                let mut buf = [0u16; 256];
                let len = GetWindowTextW(hwnd, &mut buf);
                let title = if len > 0 {
                    String::from_utf16_lossy(&buf[..len as usize])
                } else {
                    String::new()
                };
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                let process_name = process_name_for_pid(pid).unwrap_or_default();
                Ok(ForegroundWindowInfo {
                    title,
                    process_name,
                    pid,
                })
            }
        }
    }

    impl ProcessController for WindowsOsController {
        fn launch_app(&self, app_name: &str) -> Result<u32, String> {
            let cleaned = app_name.trim().to_ascii_lowercase();
            let exe = match cleaned.as_str() {
                "notepad" => "notepad.exe",
                "calc" | "calculator" => "calc.exe",
                "mspaint" => "mspaint.exe",
                "explorer" => "explorer.exe",
                "code" | "vscode" => "code",
                "cmd" => "cmd.exe",
                other => other,
            };
            let child = Command::new(exe)
                .spawn()
                .map_err(|e| format!("Failed to launch '{exe}': {e}"))?;
            Ok(child.id())
        }

        fn open_path(&self, path: &str) -> Result<(), String> {
            shell_execute_open(path).map_err(|e| format!("Failed to open path '{path}': {e}"))
        }

        fn open_uri(&self, uri: &str) -> Result<(), String> {
            shell_execute_open(uri).map_err(|e| format!("Failed to open URI '{uri}': {e}"))
        }

        fn top_processes(&self, limit: usize) -> Result<Vec<ProcessUsage>, String> {
            unsafe {
                let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
                    .map_err(|e| format!("CreateToolhelp32Snapshot failed: {e}"))?;
                let mut entry = PROCESSENTRY32W {
                    dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                    ..Default::default()
                };
                let mut ok = Process32FirstW(snap, &mut entry).is_ok();
                let mut list = Vec::new();
                while ok {
                    let pid = entry.th32ProcessID;
                    if pid != 0 {
                        let end = entry
                            .szExeFile
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(entry.szExeFile.len());
                        let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                        if let Ok(handle) =
                            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                        {
                            let mut mem = PROCESS_MEMORY_COUNTERS::default();
                            let mem_ok = GetProcessMemoryInfo(
                                handle,
                                &mut mem,
                                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                            )
                            .is_ok();
                            let mut creation = Default::default();
                            let mut exit = Default::default();
                            let mut kernel = Default::default();
                            let mut user = Default::default();
                            let time_ok = GetProcessTimes(
                                handle,
                                &mut creation,
                                &mut exit,
                                &mut kernel,
                                &mut user,
                            )
                            .is_ok();
                            let _ = windows::Win32::Foundation::CloseHandle(handle);

                            let memory_mb = if mem_ok {
                                mem.WorkingSetSize as f64 / (1024.0 * 1024.0)
                            } else {
                                0.0
                            };
                            let cpu_seconds = if time_ok {
                                let k = ((kernel.dwHighDateTime as u64) << 32)
                                    | (kernel.dwLowDateTime as u64);
                                let u = ((user.dwHighDateTime as u64) << 32)
                                    | (user.dwLowDateTime as u64);
                                (k + u) as f64 / 10_000_000.0
                            } else {
                                0.0
                            };
                            list.push(ProcessUsage {
                                pid,
                                name,
                                memory_mb,
                                cpu_seconds,
                            });
                        }
                    }
                    ok = Process32NextW(snap, &mut entry).is_ok();
                }
                let _ = windows::Win32::Foundation::CloseHandle(snap);
                list.sort_by(|a, b| {
                    b.memory_mb
                        .partial_cmp(&a.memory_mb)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                list.truncate(limit);
                Ok(list)
            }
        }

        fn kill_process(&self, pid: u32) -> Result<(), String> {
            unsafe {
                let handle = OpenProcess(PROCESS_TERMINATE, false, pid)
                    .map_err(|e| format!("OpenProcess({pid}) failed: {e}"))?;
                let res = TerminateProcess(handle, 1)
                    .map_err(|e| format!("TerminateProcess({pid}) failed: {e}"));
                let _ = windows::Win32::Foundation::CloseHandle(handle);
                res
            }
        }
    }

    impl StartupController for WindowsOsController {
        fn set_windows_startup(&self, enable: bool, exe_path: &str) -> Result<bool, String> {
            const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            const VAL_NAME: &str = "RubyAssistant";
            if enable {
                let quoted = format!("\"{exe_path}\"");
                let out = Command::new("reg")
                    .args([
                        "add", RUN_KEY, "/v", VAL_NAME, "/t", "REG_SZ", "/d", &quoted, "/f",
                    ])
                    .output()
                    .map_err(|e| format!("reg add failed: {e}"))?;
                if !out.status.success() {
                    return Err(format!(
                        "Failed to add Windows startup registry entry: {}",
                        String::from_utf8_lossy(&out.stderr)
                    ));
                }
            } else {
                let _ = Command::new("reg")
                    .args(["delete", RUN_KEY, "/v", VAL_NAME, "/f"])
                    .output();
            }
            // Read back to confirm actual OS state
            let actual = self.is_windows_startup_enabled()?;
            if actual != enable {
                return Err(format!(
                    "Startup read-back mismatch: expected {enable}, got {actual}"
                ));
            }
            Ok(actual)
        }

        fn is_windows_startup_enabled(&self) -> Result<bool, String> {
            const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
            const VAL_NAME: &str = "RubyAssistant";
            let out = Command::new("reg")
                .args(["query", RUN_KEY, "/v", VAL_NAME])
                .output()
                .map_err(|e| format!("reg query failed: {e}"))?;
            Ok(out.status.success())
        }
    }

    /// Launches a path or URI via Win32 `ShellExecuteW` (`"open"` verb) without invoking `cmd.exe /C start`.
    pub fn shell_execute_open(target: &str) -> Result<(), String> {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return Err("Target path or URI cannot be empty".to_string());
        }
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let wide_target = HSTRING::from(trimmed);
        let hinst =
            unsafe { ShellExecuteW(None, w!("open"), &wide_target, None, None, SW_SHOWNORMAL) };
        let code = hinst.0 as isize;
        if code > 32 {
            Ok(())
        } else {
            Err(format!("ShellExecuteW failed with code {code}"))
        }
    }
}

#[cfg(test)]
mod shellexecute_regression_tests {
    #[test]
    fn test_os_traits_prod_uses_shellexecute_never_cmd_start() {
        let src = include_str!("os_traits.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !prod.contains(r#""/C", "start""#),
            "os_traits production code must use ShellExecuteW instead of cmd /C start"
        );
        assert!(prod.contains("ShellExecuteW"));
    }

    #[cfg(windows)]
    #[test]
    fn test_shell_execute_open_rejects_empty_target() {
        let res = super::windows_native::shell_execute_open("   ");
        assert!(res.is_err());
    }
}
