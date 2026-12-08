//! Crash Safety & Supervised Background Task Restarts (Part B1).
//! Catches panics in background tasks, logs with redaction, emits console
//! notices, and restarts with backoff (max 5 restarts per 10 minutes).

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::logging::RedactedJsonLogger;

pub const MAX_RESTARTS_PER_WINDOW: usize = 5;
pub const RESTART_WINDOW: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupervisionStopReason {
    CompletedNormally,
    RestartLimitExceeded { restarts: usize },
}

pub fn backoff_delay_for_attempt(attempt: usize) -> Duration {
    let secs = match attempt {
        0 | 1 => 1,
        2 => 2,
        3 => 4,
        4 => 8,
        _ => 15,
    };
    Duration::from_secs(secs)
}

/// Runs a background task under panic supervision. If the spawned task panics,
/// the panic payload is redacted, logged, surfaced via `on_notice`, and the
/// task is restarted with backoff up to `max_restarts` within `window`.
pub async fn run_supervised_task<F>(
    task_name: &str,
    logger: Arc<RedactedJsonLogger>,
    on_notice: Arc<dyn Fn(String) + Send + Sync>,
    max_restarts: usize,
    window: Duration,
    backoff_base: Duration,
    mut make_future: F,
) -> SupervisionStopReason
where
    F: FnMut() -> Pin<Box<dyn Future<Output = ()> + Send>> + Send,
{
    let mut panic_times: VecDeque<Instant> = VecDeque::new();

    loop {
        let fut = make_future();
        let handle = tokio::spawn(fut);
        match handle.await {
            Ok(()) => return SupervisionStopReason::CompletedNormally,
            Err(join_err) => {
                let raw_reason = if join_err.is_panic() {
                    let payload = join_err.into_panic();
                    if let Some(s) = payload.downcast_ref::<&str>() {
                        (*s).to_string()
                    } else if let Some(s) = payload.downcast_ref::<String>() {
                        s.clone()
                    } else {
                        "unknown panic payload".to_string()
                    }
                } else if join_err.is_cancelled() {
                    return SupervisionStopReason::CompletedNormally;
                } else {
                    join_err.to_string()
                };

                let safe_reason = logger.sanitize(&raw_reason);
                logger.log(
                    "ERROR",
                    "crash_supervisor",
                    &format!("Background task '{task_name}' panicked: {safe_reason}"),
                );

                let now = Instant::now();
                while let Some(&front) = panic_times.front() {
                    if now.duration_since(front) > window {
                        panic_times.pop_front();
                    } else {
                        break;
                    }
                }
                panic_times.push_back(now);

                if panic_times.len() > max_restarts {
                    let msg = format!(
                        "Background task '{task_name}' stopped after {} crashes in 10 minutes: {safe_reason}",
                        panic_times.len()
                    );
                    logger.log("ERROR", "crash_supervisor", &msg);
                    on_notice(msg);
                    return SupervisionStopReason::RestartLimitExceeded {
                        restarts: panic_times.len(),
                    };
                }

                let attempt = panic_times.len();
                let delay = backoff_base * (1u32 << (attempt.saturating_sub(1).min(4) as u32));
                let notice = format!(
                    "Background task '{task_name}' crashed ({safe_reason}). Restarting (attempt {attempt}/{max_restarts})..."
                );
                on_notice(notice);
                tokio::time::sleep(delay).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_injected_panic_logs_redacted_restarts_and_stops_at_limit() {
        let dir = tempdir().unwrap();
        let logger = Arc::new(RedactedJsonLogger::new(dir.path().to_path_buf()));
        let notices = Arc::new(Mutex::new(Vec::<String>::new()));
        let notices_cb = notices.clone();
        let runs = Arc::new(AtomicUsize::new(0));
        let runs_cb = runs.clone();

        let secret = ["AIza", "SyD_InjectedPanicSecretKey1234567890"].concat();

        let reason = run_supervised_task(
            "test_watcher",
            logger.clone(),
            Arc::new(move |msg| notices_cb.lock().unwrap().push(msg)),
            MAX_RESTARTS_PER_WINDOW,
            RESTART_WINDOW,
            Duration::from_millis(2),
            move || {
                let c = runs_cb.fetch_add(1, Ordering::SeqCst);
                let s = secret.clone();
                Box::pin(async move {
                    panic!("simulated crash #{c} with key {s}");
                })
            },
        )
        .await;

        assert_eq!(
            reason,
            SupervisionStopReason::RestartLimitExceeded { restarts: 6 }
        );
        assert_eq!(runs.load(Ordering::SeqCst), 6);

        let all_notices = notices.lock().unwrap().join("\n");
        assert!(all_notices.contains("stopped after 6 crashes"));
        assert!(!all_notices.contains("InjectedPanicSecretKey"));
        assert!(all_notices.contains("[REDACTED]"));
    }

    #[test]
    fn test_release_profile_uses_panic_unwind_for_supervision() {
        let workspace_toml = include_str!("../../../Cargo.toml");
        let release_section = workspace_toml
            .split("[profile.release]")
            .nth(1)
            .expect("workspace Cargo.toml must define [profile.release]");
        assert!(
            release_section.contains("panic = \"unwind\""),
            "[profile.release] must set panic = \"unwind\" so run_supervised_task can catch panics"
        );
        assert!(
            !release_section.contains("panic = \"abort\""),
            "[profile.release] must not set panic = \"abort\""
        );
    }
}
