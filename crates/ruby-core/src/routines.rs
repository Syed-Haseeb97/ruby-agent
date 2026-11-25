//! Routines Engine (Part 2.2).
//! Built-in and user-defined multi-step routines that execute ONLY existing
//! policy-checked actions. Failed steps are reported and remaining steps
//! continue unless marked `required`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutineActionKind {
    RunBriefing,
    ListAlarms,
    WeatherLine,
    SetQuietMode { enabled: bool },
    MuteVolume { muted: bool },
    SetVolume { percent: u8 },
    LaunchApp { app: String },
    CloseApp { app: String },
    StartTimer { minutes: u64, label: String },
    LockScreen,
    Speak { text: String },
    OpenSettings { page: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineStep {
    pub action: RoutineActionKind,
    #[serde(default)]
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineDef {
    pub id: String,
    pub name: String,
    pub trigger_phrases: Vec<String>,
    pub steps: Vec<RoutineStep>,
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineStepResult {
    pub step_index: usize,
    pub description: String,
    pub ok: bool,
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineRunResult {
    pub routine_name: String,
    pub results: Vec<RoutineStepResult>,
    pub aborted_early: bool,
}

pub fn builtin_routines() -> Vec<RoutineDef> {
    vec![
        RoutineDef {
            id: "builtin_good_morning".to_string(),
            name: "good morning".to_string(),
            trigger_phrases: vec!["good morning".to_string(), "morning routine".to_string()],
            steps: vec![
                RoutineStep {
                    action: RoutineActionKind::RunBriefing,
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::ListAlarms,
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::WeatherLine,
                    required: false,
                },
            ],
            builtin: true,
        },
        RoutineDef {
            id: "builtin_good_night".to_string(),
            name: "good night".to_string(),
            trigger_phrases: vec!["good night".to_string(), "goodnight".to_string()],
            steps: vec![
                RoutineStep {
                    action: RoutineActionKind::ListAlarms,
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::SetQuietMode { enabled: true },
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::Speak {
                        text: "Quiet mode is on. Would you like me to mute your volume?"
                            .to_string(),
                    },
                    required: false,
                },
            ],
            builtin: true,
        },
        RoutineDef {
            id: "builtin_focus_mode".to_string(),
            name: "focus mode".to_string(),
            trigger_phrases: vec!["focus mode".to_string(), "start focus".to_string()],
            steps: vec![
                RoutineStep {
                    action: RoutineActionKind::SetQuietMode { enabled: true },
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::MuteVolume { muted: true },
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::StartTimer {
                        minutes: 25,
                        label: "Focus session".to_string(),
                    },
                    required: false,
                },
            ],
            builtin: true,
        },
        RoutineDef {
            id: "builtin_im_leaving".to_string(),
            name: "I'm leaving".to_string(),
            trigger_phrases: vec!["i'm leaving".to_string(), "im leaving".to_string()],
            steps: vec![
                RoutineStep {
                    action: RoutineActionKind::MuteVolume { muted: true },
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::LockScreen,
                    required: false,
                },
            ],
            builtin: true,
        },
    ]
}

/// Validates every step against Ruby's policy allowlists so a routine can never
/// contain actions the user could not run one by one.
pub fn validate_routine_policy(routine: &RoutineDef) -> Result<(), String> {
    if routine.name.trim().is_empty() {
        return Err("Routine name cannot be empty".to_string());
    }
    if routine.steps.is_empty() {
        return Err("Routine must have at least one step".to_string());
    }
    for step in &routine.steps {
        match &step.action {
            RoutineActionKind::LaunchApp { app } => {
                let cleaned = app.trim().to_ascii_lowercase();
                if !ruby_actions::AllowlistedActionExecutor::ALLOWED_APPS
                    .contains(&cleaned.as_str())
                {
                    return Err(format!(
                        "Policy blocked routine step: app '{app}' is not on launch allowlist"
                    ));
                }
            }
            RoutineActionKind::CloseApp { app } => {
                let cleaned = app.trim().to_ascii_lowercase();
                let allowed_close = ["notepad", "calc", "calculator", "mspaint", "code"];
                if !allowed_close.contains(&cleaned.as_str()) {
                    return Err(format!(
                        "Policy blocked routine step: closing '{app}' is not allowlisted"
                    ));
                }
            }
            RoutineActionKind::OpenSettings { page } => {
                let cleaned = page.trim().to_ascii_lowercase();
                if !ruby_actions::AllowlistedActionExecutor::ALLOWED_SETTINGS
                    .contains(&cleaned.as_str())
                {
                    return Err(format!(
                        "Policy blocked routine step: settings page '{page}' is not allowlisted"
                    ));
                }
            }
            RoutineActionKind::SetVolume { percent } if *percent > 100 => {
                return Err("Volume percent must be 0..=100".to_string());
            }
            RoutineActionKind::StartTimer { minutes, .. } if *minutes == 0 || *minutes > 1440 => {
                return Err("Timer minutes must be 1..=1440".to_string());
            }
            _ => {}
        }
    }
    Ok(())
}

/// Parses a natural-language routine definition like:
/// `"study mode: open VS Code, mute volume, start 25 min timer"`
pub fn parse_routine_definition(input: &str) -> Result<RoutineDef, String> {
    let (name_raw, steps_raw) = input
        .split_once(':')
        .ok_or_else(|| "Format: '<name>: <step1>, <step2>, ...'".to_string())?;
    let name = name_raw.trim().to_string();
    let mut steps = Vec::new();

    for part in steps_raw.split(',') {
        let p = part.trim().to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        if p.starts_with("open ") || p.starts_with("launch ") {
            let app_raw = p
                .trim_start_matches("open ")
                .trim_start_matches("launch ")
                .trim();
            let app = match app_raw {
                "vs code" | "vscode" => "code".to_string(),
                "calculator" => "calc".to_string(),
                other => other.to_string(),
            };
            steps.push(RoutineStep {
                action: RoutineActionKind::LaunchApp { app },
                required: false,
            });
        } else if p.contains("mute") {
            steps.push(RoutineStep {
                action: RoutineActionKind::MuteVolume { muted: true },
                required: false,
            });
        } else if p.contains("unmute") {
            steps.push(RoutineStep {
                action: RoutineActionKind::MuteVolume { muted: false },
                required: false,
            });
        } else if p.contains("timer") {
            let mins = p
                .split_whitespace()
                .find_map(|w| w.parse::<u64>().ok())
                .unwrap_or(25);
            steps.push(RoutineStep {
                action: RoutineActionKind::StartTimer {
                    minutes: mins,
                    label: format!("{name} timer"),
                },
                required: false,
            });
        } else if p.contains("briefing") {
            steps.push(RoutineStep {
                action: RoutineActionKind::RunBriefing,
                required: false,
            });
        } else if p.contains("quiet") || p.contains("dnd") || p.contains("do not disturb") {
            steps.push(RoutineStep {
                action: RoutineActionKind::SetQuietMode { enabled: true },
                required: false,
            });
        } else if p.contains("lock") {
            steps.push(RoutineStep {
                action: RoutineActionKind::LockScreen,
                required: false,
            });
        } else {
            return Err(format!("Unrecognized routine step: '{part}'"));
        }
    }

    let def = RoutineDef {
        id: format!("custom_{}", name.to_ascii_lowercase().replace(' ', "_")),
        trigger_phrases: vec![name.to_ascii_lowercase()],
        name,
        steps,
        builtin: false,
    };
    validate_routine_policy(&def)?;
    Ok(def)
}

#[async_trait::async_trait]
pub trait RoutineStepExecutor: Send + Sync {
    async fn execute_step(&self, action: &RoutineActionKind) -> Result<String, String>;
}

pub async fn run_routine(
    routine: &RoutineDef,
    executor: &dyn RoutineStepExecutor,
) -> RoutineRunResult {
    if let Err(policy_err) = validate_routine_policy(routine) {
        return RoutineRunResult {
            routine_name: routine.name.clone(),
            results: vec![RoutineStepResult {
                step_index: 0,
                description: "policy_check".to_string(),
                ok: false,
                output: policy_err,
            }],
            aborted_early: true,
        };
    }

    let mut results = Vec::new();
    let mut aborted_early = false;

    for (idx, step) in routine.steps.iter().enumerate() {
        let desc = format!("{:?}", step.action);
        match executor.execute_step(&step.action).await {
            Ok(out) => results.push(RoutineStepResult {
                step_index: idx,
                description: desc,
                ok: true,
                output: out,
            }),
            Err(err) => {
                results.push(RoutineStepResult {
                    step_index: idx,
                    description: desc,
                    ok: false,
                    output: err,
                });
                if step.required {
                    aborted_early = true;
                    break;
                }
            }
        }
    }

    RoutineRunResult {
        routine_name: routine.name.clone(),
        results,
        aborted_early,
    }
}

pub fn find_matching_routine(phrase: &str, routines: &[RoutineDef]) -> Option<RoutineDef> {
    let q = phrase.trim().to_ascii_lowercase();
    let map: HashMap<String, RoutineDef> = routines
        .iter()
        .flat_map(|r| {
            r.trigger_phrases
                .iter()
                .map(move |t| (t.to_ascii_lowercase(), r.clone()))
        })
        .collect();
    map.get(&q).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct FakeStepExec {
        calls: Arc<Mutex<Vec<String>>>,
        fail_on: Option<String>,
    }

    #[async_trait::async_trait]
    impl RoutineStepExecutor for FakeStepExec {
        async fn execute_step(&self, action: &RoutineActionKind) -> Result<String, String> {
            let label = format!("{action:?}");
            self.calls.lock().unwrap().push(label.clone());
            if let Some(ref f) = self.fail_on {
                if label.contains(f) {
                    return Err("simulated step failure".to_string());
                }
            }
            Ok("ok".to_string())
        }
    }

    #[test]
    fn test_parse_study_mode_and_policy_blocks_escalation() {
        let def =
            parse_routine_definition("study mode: open VS Code, mute volume, start 25 min timer")
                .unwrap();
        assert_eq!(def.steps.len(), 3);
        assert_eq!(
            def.steps[0].action,
            RoutineActionKind::LaunchApp {
                app: "code".to_string()
            }
        );
        assert_eq!(
            def.steps[1].action,
            RoutineActionKind::MuteVolume { muted: true }
        );

        let blocked = parse_routine_definition("evil: open malware.exe");
        assert!(blocked.is_err());
    }

    #[tokio::test]
    async fn test_routine_ordering_and_failure_continuation() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let exec = FakeStepExec {
            calls: calls.clone(),
            fail_on: Some("MuteVolume".to_string()),
        };

        let routine = RoutineDef {
            id: "test".to_string(),
            name: "test".to_string(),
            trigger_phrases: vec!["test".to_string()],
            steps: vec![
                RoutineStep {
                    action: RoutineActionKind::LaunchApp {
                        app: "notepad".to_string(),
                    },
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::MuteVolume { muted: true },
                    required: false,
                },
                RoutineStep {
                    action: RoutineActionKind::StartTimer {
                        minutes: 5,
                        label: "t".to_string(),
                    },
                    required: false,
                },
            ],
            builtin: false,
        };

        let res = run_routine(&routine, &exec).await;
        assert!(!res.aborted_early);
        assert_eq!(res.results.len(), 3);
        assert!(res.results[0].ok);
        assert!(!res.results[1].ok);
        assert!(res.results[2].ok);
        assert_eq!(calls.lock().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn test_routine_aborts_when_required_step_fails() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let exec = FakeStepExec {
            calls: calls.clone(),
            fail_on: Some("MuteVolume".to_string()),
        };

        let routine = RoutineDef {
            id: "req".to_string(),
            name: "req".to_string(),
            trigger_phrases: vec!["req".to_string()],
            steps: vec![
                RoutineStep {
                    action: RoutineActionKind::MuteVolume { muted: true },
                    required: true,
                },
                RoutineStep {
                    action: RoutineActionKind::StartTimer {
                        minutes: 5,
                        label: "t".to_string(),
                    },
                    required: false,
                },
            ],
            builtin: false,
        };

        let res = run_routine(&routine, &exec).await;
        assert!(res.aborted_early);
        assert_eq!(res.results.len(), 1);
        assert_eq!(calls.lock().unwrap().len(), 1);
    }
}
