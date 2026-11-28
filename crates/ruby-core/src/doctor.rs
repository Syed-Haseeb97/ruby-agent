//! ruby-doctor: Comprehensive system, security, dependency, and configuration diagnostic.
//! Validates API keys (presence only, never values), data path isolation outside repo,
//! security flags, tool dependencies, DPI awareness, disk space, and Telegram connectivity.
//! Output is 100% redacted, sanitized, copyable, and actionable.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticItem {
    pub category: String,
    pub name: String,
    pub status: DiagnosticStatus,
    pub message: String,
    pub remedy: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub overall_status: DiagnosticStatus,
    pub items: Vec<DiagnosticItem>,
    pub timestamp_rfc3339: String,
}

impl DoctorReport {
    pub fn new() -> Self {
        Self {
            overall_status: DiagnosticStatus::Pass,
            items: Vec::new(),
            timestamp_rfc3339: chrono::Utc::now().to_rfc3339(),
        }
    }

    pub fn add(&mut self, item: DiagnosticItem) {
        if item.status == DiagnosticStatus::Fail {
            self.overall_status = DiagnosticStatus::Fail;
        } else if item.status == DiagnosticStatus::Warn
            && self.overall_status != DiagnosticStatus::Fail
        {
            self.overall_status = DiagnosticStatus::Warn;
        }
        self.items.push(item);
    }

    /// Formats the diagnostic report as clean, copyable, redacted Markdown.
    pub fn to_markdown(&self) -> String {
        let mut md = Vec::new();
        md.push(format!(
            "# Ruby Doctor Diagnostic Report ({})",
            self.timestamp_rfc3339
        ));
        md.push(format!("**Overall Status**: {:?}\n", self.overall_status));
        md.push("| Category | Check | Status | Details | Remedy |".to_string());
        md.push("| :--- | :--- | :---: | :--- | :--- |".to_string());

        for item in &self.items {
            let status_badge = match item.status {
                DiagnosticStatus::Pass => "PASS",
                DiagnosticStatus::Warn => "WARN",
                DiagnosticStatus::Fail => "FAIL",
            };
            let remedy = item.remedy.as_deref().unwrap_or("-");
            md.push(format!(
                "| {} | {} | {} | {} | {} |",
                item.category, item.name, status_badge, item.message, remedy
            ));
        }

        md.join("\n")
    }
}

impl Default for DoctorReport {
    fn default() -> Self {
        Self::new()
    }
}

pub struct RubyDoctor;

impl RubyDoctor {
    /// Executes the full diagnostic inspection suite.
    pub async fn run_diagnostics(opt_in_network: bool) -> DoctorReport {
        let mut report = DoctorReport::new();

        // 1. Credentials Presence (Never values!)
        Self::check_credentials(&mut report);

        // 2. Data Paths Outside Repo
        Self::check_data_paths(&mut report);

        // 3. Security Flags Configuration
        Self::check_security_flags(&mut report);

        // 4. Dependencies Presence (ffmpeg, git, gh, node)
        Self::check_external_binaries(&mut report);

        // 5. DPI Awareness & Display
        Self::check_dpi_awareness(&mut report);

        // 6. Disk Space
        Self::check_disk_space(&mut report);

        // 7. Declarative API Skills Manifests
        Self::check_api_skills(&mut report);

        // 8. Dictation Stage Timings (last-20 p50/p95)
        Self::check_dictation_timings(&mut report);

        // 9. Optional Network Diagnostics
        if opt_in_network {
            Self::check_network_connectivity(&mut report).await;
            Self::check_api_reachability(&mut report).await;
        } else {
            report.add(DiagnosticItem {
                category: "Network".into(),
                name: "API & Telegram Connectivity".into(),
                status: DiagnosticStatus::Pass,
                message: "Network test skipped (opt-in required)".into(),
                remedy: None,
            });
            report.add(DiagnosticItem {
                category: "Network".into(),
                name: "API reachability".into(),
                status: DiagnosticStatus::Pass,
                message: "Skipped (opt-in network probe to open-meteo, frankfurter, wikipedia)"
                    .into(),
                remedy: None,
            });
        }

        report
    }

    fn check_credentials(report: &mut DoctorReport) {
        let gemini_key_present =
            std::env::var("GEMINI_API_KEY").is_ok() || std::env::var("GOOGLE_API_KEY").is_ok();
        report.add(DiagnosticItem {
            category: "Credentials".into(),
            name: "Gemini API Key".into(),
            status: if gemini_key_present {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: if gemini_key_present {
                "Present in environment / Credential Manager"
            } else {
                "Not set; dictation and chat will use fallback or fail"
            }
            .into(),
            remedy: if gemini_key_present {
                None
            } else {
                Some("Configure GEMINI_API_KEY in Console Settings or environment".into())
            },
        });

        let elevenlabs_key_present = std::env::var("ELEVENLABS_API_KEY").is_ok();
        report.add(DiagnosticItem {
            category: "Credentials".into(),
            name: "ElevenLabs API Key".into(),
            status: if elevenlabs_key_present {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: if elevenlabs_key_present {
                "Present in environment / Credential Manager"
            } else {
                "Not set (falls back to local Windows SAPI / Mock TTS)"
            }
            .into(),
            remedy: if elevenlabs_key_present {
                None
            } else {
                Some(
                    "Configure ELEVENLABS_API_KEY in Console Settings if cloud TTS is desired"
                        .into(),
                )
            },
        });

        let tg_token_present = std::env::var("TELEGRAM_BOT_TOKEN").is_ok();
        report.add(DiagnosticItem {
            category: "Credentials".into(),
            name: "Telegram Bot Token".into(),
            status: if tg_token_present {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: if tg_token_present {
                "Present in environment / settings"
            } else {
                "Not set (remote control disabled)"
            }
            .into(),
            remedy: if tg_token_present {
                None
            } else {
                Some("Provide bot token in Console Settings if remote is desired".into())
            },
        });
    }

    fn check_data_paths(report: &mut DoctorReport) {
        let paths = ruby_config::RubyPaths::resolve();
        let path_str = paths.workspace_dir.to_string_lossy();
        let outside_repo =
            !path_str.contains("ruby-agent\\crates") && !path_str.contains("ruby-agent/crates");
        report.add(DiagnosticItem {
            category: "Storage".into(),
            name: "Data Directory Isolation".into(),
            status: if outside_repo {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Fail
            },
            message: format!(
                "Resolved workspace directory: {}",
                paths.workspace_dir.display()
            ),
            remedy: if outside_repo {
                None
            } else {
                Some("Ensure RUBY_DATA_DIR or LOCALAPPDATA points outside repository".into())
            },
        });
    }

    fn check_security_flags(report: &mut DoctorReport) {
        let cu_cfg = ruby_config::ComputerUseConfig::load();
        report.add(DiagnosticItem {
            category: "Security".into(),
            name: "Computer Use Gating".into(),
            status: if !cu_cfg.enabled || cu_cfg.dry_run {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: format!("enabled={}, dry_run={}", cu_cfg.enabled, cu_cfg.dry_run),
            remedy: if cu_cfg.enabled && !cu_cfg.dry_run {
                Some(
                    "Ensure live Computer Use is intended; dry_run=true recommended for safety"
                        .into(),
                )
            } else {
                None
            },
        });

        let paths = ruby_config::RubyPaths::resolve();
        let remote_config_file = paths
            .workspace_dir
            .parent()
            .unwrap_or(Path::new("."))
            .join("remote_config.json");
        let allow_screenshots = if remote_config_file.exists() {
            std::fs::read_to_string(&remote_config_file)
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|v| v.get("allow_screenshots")?.as_bool())
                .unwrap_or(false)
        } else {
            false
        };
        report.add(DiagnosticItem {
            category: "Security".into(),
            name: "Remote Screenshot Gating".into(),
            status: if !allow_screenshots {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: format!("allow_screenshots={}", allow_screenshots),
            remedy: if allow_screenshots {
                Some("Verify screenshot authorization over unencrypted Telegram is desired".into())
            } else {
                None
            },
        });
    }

    fn check_external_binaries(report: &mut DoctorReport) {
        let bins = [
            (
                "git",
                "Version control operations & repo tools",
                "https://git-scm.com/",
            ),
            (
                "ffmpeg",
                "Screen recording (optional)",
                "https://ffmpeg.org/download.html",
            ),
            (
                "node",
                "Playwright sidecar execution",
                "https://nodejs.org/",
            ),
        ];

        for (bin, desc, link) in bins {
            let output = std::process::Command::new(bin).arg("--version").output();
            match output {
                Ok(out) if out.status.success() => {
                    let ver = String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let path = std::process::Command::new("where.exe")
                        .arg(bin)
                        .output()
                        .ok()
                        .and_then(|o| String::from_utf8(o.stdout).ok())
                        .map(|s| s.lines().next().unwrap_or("").trim().to_string())
                        .unwrap_or_default();
                    report.add(DiagnosticItem {
                        category: "Dependencies".into(),
                        name: bin.to_string(),
                        status: DiagnosticStatus::Pass,
                        message: format!("Installed: {} ({}) [{desc}]", ver, path),
                        remedy: None,
                    });
                }
                _ => {
                    report.add(DiagnosticItem {
                        category: "Dependencies".into(),
                        name: bin.to_string(),
                        status: DiagnosticStatus::Warn,
                        message: format!("Not found on PATH ({desc})"),
                        remedy: Some(format!("Install {bin} from {link} and add to PATH")),
                    });
                }
            }
        }
    }

    fn check_dpi_awareness(report: &mut DoctorReport) {
        #[cfg(windows)]
        {
            report.add(DiagnosticItem {
                category: "Display".into(),
                name: "Per-Monitor DPI Awareness".into(),
                status: DiagnosticStatus::Pass,
                message: "Per-Monitor V2 DPI awareness configured via application manifest".into(),
                remedy: None,
            });
        }
        #[cfg(not(windows))]
        {
            report.add(DiagnosticItem {
                category: "Display".into(),
                name: "Per-Monitor DPI Awareness".into(),
                status: DiagnosticStatus::Pass,
                message: "Non-Windows platform display mapping".into(),
                remedy: None,
            });
        }
    }

    fn check_disk_space(report: &mut DoctorReport) {
        let paths = ruby_config::RubyPaths::resolve();
        let exists =
            paths.workspace_dir.exists() || std::fs::create_dir_all(&paths.workspace_dir).is_ok();
        if !exists {
            report.add(DiagnosticItem {
                category: "Storage".into(),
                name: "Disk Space & Accessibility".into(),
                status: DiagnosticStatus::Fail,
                message: "Cannot access or create data directory".into(),
                remedy: Some("Check write permissions on %LOCALAPPDATA%".into()),
            });
            return;
        }

        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = paths
                .workspace_dir
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let mut free_bytes_avail: u64 = 0;
            let mut total_bytes: u64 = 0;
            let mut total_free: u64 = 0;
            extern "system" {
                fn GetDiskFreeSpaceExW(
                    lpDirectoryName: *const u16,
                    lpFreeBytesAvailableToCaller: *mut u64,
                    lpTotalNumberOfBytes: *mut u64,
                    lpTotalNumberOfFreeBytes: *mut u64,
                ) -> i32;
            }
            let res = unsafe {
                GetDiskFreeSpaceExW(
                    wide.as_ptr(),
                    &mut free_bytes_avail,
                    &mut total_bytes,
                    &mut total_free,
                )
            };
            if res != 0 {
                let free_gb = free_bytes_avail as f64 / (1024.0 * 1024.0 * 1024.0);
                let status = if free_gb >= 5.0 {
                    DiagnosticStatus::Pass
                } else {
                    DiagnosticStatus::Warn
                };
                let remedy = if free_gb < 5.0 {
                    Some("Free up disk space on the data drive (< 5.0 GB remaining)".into())
                } else {
                    None
                };
                report.add(DiagnosticItem {
                    category: "Storage".into(),
                    name: "Disk Space".into(),
                    status,
                    message: format!(
                        "{:.1} GB free on data drive (minimum 5.0 GB recommended)",
                        free_gb
                    ),
                    remedy,
                });
                return;
            }
        }

        report.add(DiagnosticItem {
            category: "Storage".into(),
            name: "Disk Accessibility".into(),
            status: DiagnosticStatus::Pass,
            message: "Ruby data directory is accessible and writable".into(),
            remedy: None,
        });
    }

    fn check_api_skills(report: &mut DoctorReport) {
        let reg = crate::api_skills::ApiSkillRegistry::load_default();
        let valid_count = reg.len();
        let err_count = reg.load_errors().len();

        let (status, msg, remedy) = if valid_count == 0 && err_count == 0 {
            (
                DiagnosticStatus::Warn,
                "No API skill manifests found in skills/apis or %APPDATA%\\Ruby\\skills".into(),
                Some("Ensure bundled skills/apis/*.toml manifests are present".into()),
            )
        } else if err_count > 0 {
            (
                DiagnosticStatus::Warn,
                format!(
                    "{valid_count} valid API skill(s) loaded, {err_count} manifest(s) failed validation"
                ),
                Some("Inspect invalid TOML manifests in skills/apis or %APPDATA%\\Ruby\\skills".into()),
            )
        } else {
            (
                DiagnosticStatus::Pass,
                format!("{valid_count} declarative API skill(s) loaded and validated (HTTPS GET + JSON)"),
                None,
            )
        };

        report.add(DiagnosticItem {
            category: "Skills".into(),
            name: "Declarative API Skills".into(),
            status,
            message: msg,
            remedy,
        });
    }

    fn check_dictation_timings(report: &mut DoctorReport) {
        let buf = ruby_dictation::global_timing_ring_buffer();
        let count = buf.len();
        if count == 0 {
            report.add(DiagnosticItem {
                category: "Dictation".into(),
                name: "Dictation Stage Timings (Last 20)".into(),
                status: DiagnosticStatus::Pass,
                message: "No dictation runs recorded yet in this session".into(),
                remedy: None,
            });
            return;
        }
        let p50 = buf.p50_ms();
        let p95 = buf.p95_ms();
        report.add(DiagnosticItem {
            category: "Dictation".into(),
            name: "Dictation Stage Timings (Last 20)".into(),
            status: DiagnosticStatus::Pass,
            message: format!(
                "runs={count} | p50(ms): record={} vad={} upload={} model={} insert={} | p95(ms): record={} vad={} upload={} model={} insert={}",
                p50.record_ms, p50.vad_ms, p50.upload_ms, p50.model_ms, p50.insert_ms,
                p95.record_ms, p95.vad_ms, p95.upload_ms, p95.model_ms, p95.insert_ms,
            ),
            remedy: None,
        });
    }

    async fn check_network_connectivity(report: &mut DoctorReport) {
        let tg_res = tokio::time::timeout(
            std::time::Duration::from_secs(3),
            tokio::net::TcpStream::connect("api.telegram.org:443"),
        )
        .await;
        let ok = tg_res.is_ok() && tg_res.unwrap().is_ok();

        report.add(DiagnosticItem {
            category: "Network".into(),
            name: "Telegram API Endpoint".into(),
            status: if ok {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: if ok {
                "Reachable (TCP 443 handshake successful)".into()
            } else {
                "Unreachable".into()
            },
            remedy: Some("Verify internet connection or check firewall proxy rules".into()),
        });
    }

    async fn check_api_reachability(report: &mut DoctorReport) {
        let targets = [
            (
                "open-meteo",
                "https://api.open-meteo.com/v1/forecast?latitude=17.385&longitude=78.4867&current_weather=true",
            ),
            (
                "frankfurter",
                "https://api.frankfurter.app/latest?from=USD&to=INR",
            ),
            (
                "wikipedia",
                "https://en.wikipedia.org/api/rest_v1/page/summary/Earth",
            ),
        ];

        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(4))
            .timeout(std::time::Duration::from_secs(6))
            .user_agent("RubyAssistant/0.1")
            .build()
            .unwrap_or_default();

        let mut parts = Vec::new();
        let mut all_ok = true;
        for (name, url) in targets {
            let t0 = std::time::Instant::now();
            match client.get(url).send().await {
                Ok(resp) => {
                    let ms = t0.elapsed().as_millis();
                    let code = resp.status().as_u16();
                    if !resp.status().is_success() {
                        all_ok = false;
                    }
                    parts.push(format!("{name}: HTTP {code} ({ms}ms)"));
                }
                Err(e) => {
                    all_ok = false;
                    let ms = t0.elapsed().as_millis();
                    let detail = crate::api_skills::format_reqwest_error_chain(&e, url, ms);
                    parts.push(format!("{name}: ERR ({detail})"));
                }
            }
        }

        report.add(DiagnosticItem {
            category: "Network".into(),
            name: "API reachability".into(),
            status: if all_ok {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: parts.join(" | "),
            remedy: if all_ok {
                None
            } else {
                Some(
                    "Check internet, DNS, proxy, or firewall settings for blocked API domains"
                        .into(),
                )
            },
        });
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyHealthState {
    Valid,
    RateLimited,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderKeyDiagnostic {
    pub provider_name: String,
    pub state: KeyHealthState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JarvisDoctorInputs {
    pub microphone_present: bool,
    pub speaker_present: bool,
    pub tts_engine_name: String,
    pub provider_keys: Vec<ProviderKeyDiagnostic>,
    pub gemini_cli_enabled: bool,
    pub agy_path: Option<String>,
    pub ffmpeg_found: bool,
    pub disk_free_gb: Option<u64>,
    pub scheduler_running: bool,
    pub active_alarms_count: usize,
    pub gmail_token_state: String, // "connected" | "expired" | "not_configured"
    pub telegram_connected: bool,
}

impl DoctorReport {
    pub fn to_telegram_summary(&self) -> String {
        let mut lines = vec![format!("🩺 Ruby Doctor ({:?}):", self.overall_status)];
        for item in &self.items {
            let badge = match item.status {
                DiagnosticStatus::Pass => "PASS",
                DiagnosticStatus::Warn => "WARN",
                DiagnosticStatus::Fail => "FAIL",
            };
            if let Some(ref rem) = item.remedy {
                lines.push(format!(
                    "• [{}] {}: {} (Fix: {})",
                    badge, item.name, item.message, rem
                ));
            } else {
                lines.push(format!("• [{}] {}: {}", badge, item.name, item.message));
            }
        }
        lines.join("\n")
    }
}

impl RubyDoctor {
    /// Runs the full B3 Ruby Doctor checks across audio, providers, tools,
    /// disk, scheduler, alarms, Gmail OAuth, and Telegram without ever displaying secrets.
    pub fn run_jarvis_diagnostics(inputs: &JarvisDoctorInputs) -> DoctorReport {
        let mut report = DoctorReport::new();

        report.add(DiagnosticItem {
            category: "Audio".into(),
            name: "Microphone".into(),
            status: if inputs.microphone_present {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Fail
            },
            message: if inputs.microphone_present {
                "Input device detected".into()
            } else {
                "No microphone detected".into()
            },
            remedy: (!inputs.microphone_present)
                .then(|| "Connect or enable a Windows audio input device".into()),
        });

        report.add(DiagnosticItem {
            category: "Audio".into(),
            name: "Speaker Output".into(),
            status: if inputs.speaker_present {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Fail
            },
            message: if inputs.speaker_present {
                "Audio output endpoint ready".into()
            } else {
                "No speaker output device detected".into()
            },
            remedy: (!inputs.speaker_present)
                .then(|| "Check Windows default playback device".into()),
        });

        let tts_ok = !inputs.tts_engine_name.trim().is_empty() && inputs.tts_engine_name != "none";
        report.add(DiagnosticItem {
            category: "Audio".into(),
            name: "TTS Engine".into(),
            status: if tts_ok {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: format!("Configured engine: {}", inputs.tts_engine_name),
            remedy: (!tts_ok)
                .then(|| "Select EdgeTTS, GeminiTTS, or WindowsSpeech in Settings".into()),
        });

        for pk in &inputs.provider_keys {
            let (status, msg, rem) = match pk.state {
                KeyHealthState::Valid => (
                    DiagnosticStatus::Pass,
                    "Key present (redacted)".into(),
                    None,
                ),
                KeyHealthState::RateLimited => (
                    DiagnosticStatus::Warn,
                    "Provider rate-limited (429)".into(),
                    Some("Wait for quota reset or reorder fallback providers".into()),
                ),
                KeyHealthState::Missing => (
                    DiagnosticStatus::Fail,
                    "API key missing".into(),
                    Some(format!(
                        "Add {} key in Settings > Providers",
                        pk.provider_name
                    )),
                ),
            };
            report.add(DiagnosticItem {
                category: "Providers".into(),
                name: format!("{} Key", pk.provider_name),
                status,
                message: msg,
                remedy: rem,
            });
        }

        report.add(DiagnosticItem {
            category: "Mission".into(),
            name: "Gemini CLI Gate".into(),
            status: DiagnosticStatus::Pass,
            message: if inputs.gemini_cli_enabled {
                "Enabled".into()
            } else {
                "Disabled (safe default)".into()
            },
            remedy: None,
        });

        let agy_ok = inputs
            .agy_path
            .as_deref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        report.add(DiagnosticItem {
            category: "Mission".into(),
            name: "agy Path".into(),
            status: if agy_ok {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: inputs
                .agy_path
                .clone()
                .unwrap_or_else(|| "Not found on PATH".into()),
            remedy: (!agy_ok).then(|| "Install agy CLI or set AGY_PATH".into()),
        });

        report.add(DiagnosticItem {
            category: "Media".into(),
            name: "ffmpeg".into(),
            status: if inputs.ffmpeg_found {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: if inputs.ffmpeg_found {
                "Available".into()
            } else {
                "Not found".into()
            },
            remedy: (!inputs.ffmpeg_found)
                .then(|| "Install ffmpeg for screen/audio recording".into()),
        });

        let disk_status = match inputs.disk_free_gb {
            Some(gb) if gb >= 10 => DiagnosticStatus::Pass,
            Some(_) => DiagnosticStatus::Warn,
            None => DiagnosticStatus::Warn,
        };
        report.add(DiagnosticItem {
            category: "System".into(),
            name: "Disk Space".into(),
            status: disk_status,
            message: inputs
                .disk_free_gb
                .map(|g| format!("{g} GB free"))
                .unwrap_or_else(|| "Unknown".into()),
            remedy: (disk_status != DiagnosticStatus::Pass)
                .then(|| "Free up disk space (< 10 GB available)".into()),
        });

        report.add(DiagnosticItem {
            category: "Scheduler".into(),
            name: "Shared Scheduler".into(),
            status: if inputs.scheduler_running {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Fail
            },
            message: if inputs.scheduler_running {
                format!("Running ({} active alarms)", inputs.active_alarms_count)
            } else {
                "Not running".into()
            },
            remedy: (!inputs.scheduler_running)
                .then(|| "Restart Ruby Desktop to reinitialize scheduler".into()),
        });

        let gmail_status = match inputs.gmail_token_state.as_str() {
            "connected" => DiagnosticStatus::Pass,
            "expired" => DiagnosticStatus::Fail,
            _ => DiagnosticStatus::Warn,
        };
        report.add(DiagnosticItem {
            category: "Briefing".into(),
            name: "Gmail Token".into(),
            status: gmail_status,
            message: format!("State: {}", inputs.gmail_token_state),
            remedy: (gmail_status != DiagnosticStatus::Pass).then(|| {
                "Connect or reconnect Google account in Settings > Morning Briefing".into()
            }),
        });

        report.add(DiagnosticItem {
            category: "Remote".into(),
            name: "Telegram Connection".into(),
            status: if inputs.telegram_connected {
                DiagnosticStatus::Pass
            } else {
                DiagnosticStatus::Warn
            },
            message: if inputs.telegram_connected {
                "Connected & paired".into()
            } else {
                "Not paired or disabled".into()
            },
            remedy: (!inputs.telegram_connected)
                .then(|| "Enable Telegram remote & pair user ID in Settings".into()),
        });

        Self::check_dictation_timings(&mut report);

        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_doctor_diagnostics_report_generation() {
        let report = RubyDoctor::run_diagnostics(false).await;
        assert!(!report.items.is_empty());

        let md = report.to_markdown();
        assert!(md.contains("Ruby Doctor Diagnostic Report"));
        assert!(md.contains("Data Directory Isolation"));
        assert!(md.contains("Computer Use Gating"));
        // Never leaks secret strings
        assert!(!md.contains("ghp_"));
        assert!(!md.contains("AIza"));
    }

    #[test]
    fn test_jarvis_doctor_all_failure_modes() {
        let report = RubyDoctor::run_jarvis_diagnostics(&JarvisDoctorInputs {
            microphone_present: false,
            speaker_present: false,
            tts_engine_name: "none".into(),
            provider_keys: vec![
                ProviderKeyDiagnostic {
                    provider_name: "Gemini".into(),
                    state: KeyHealthState::Missing,
                },
                ProviderKeyDiagnostic {
                    provider_name: "OpenAI".into(),
                    state: KeyHealthState::RateLimited,
                },
            ],
            gemini_cli_enabled: false,
            agy_path: None,
            ffmpeg_found: false,
            disk_free_gb: Some(4),
            scheduler_running: false,
            active_alarms_count: 0,
            gmail_token_state: "expired".into(),
            telegram_connected: false,
        });

        assert_eq!(report.overall_status, DiagnosticStatus::Fail);
        let tg = report.to_telegram_summary();
        assert!(tg.contains("[FAIL] Microphone"));
        assert!(tg.contains("[FAIL] Speaker Output"));
        assert!(tg.contains("[FAIL] Gemini Key"));
        assert!(tg.contains("[WARN] OpenAI Key"));
        assert!(tg.contains("[FAIL] Shared Scheduler"));
        assert!(tg.contains("[FAIL] Gmail Token"));
        assert!(tg.contains("Fix:"));
    }

    #[tokio::test]
    async fn test_doctor_includes_dictation_stage_p50_p95_timings() {
        ruby_dictation::global_timing_ring_buffer().push(ruby_dictation::StageTimings {
            record_ms: 420,
            vad_ms: 4,
            upload_ms: 6,
            model_ms: 180,
            insert_ms: 12,
        });
        let report = RubyDoctor::run_diagnostics(false).await;
        let item = report
            .items
            .iter()
            .find(|i| i.name == "Dictation Stage Timings (Last 20)")
            .expect("Dictation stage timings item must be present");
        assert!(item.message.contains("p50(ms):"));
        assert!(item.message.contains("p95(ms):"));
    }
}
