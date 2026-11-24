//! Rate limiter for unknown/unauthorized senders.
//! Ensures at most one warning per unknown sender per 60 seconds without logging message content.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct SenderRateLimiter {
    last_logged: Arc<Mutex<HashMap<i64, Instant>>>,
    cooldown: Duration,
}

impl Default for SenderRateLimiter {
    fn default() -> Self {
        Self::new(Duration::from_secs(60))
    }
}

impl SenderRateLimiter {
    pub fn new(cooldown: Duration) -> Self {
        Self {
            last_logged: Arc::new(Mutex::new(HashMap::new())),
            cooldown,
        }
    }

    /// Checks if a log warning should be emitted for an unknown sender.
    /// Returns true if cooldown has elapsed (and records new timestamp), false otherwise.
    pub fn should_log(&self, sender_id: i64) -> bool {
        let now = Instant::now();
        if let Ok(mut lock) = self.last_logged.lock() {
            if let Some(last) = lock.get(&sender_id) {
                if now.duration_since(*last) < self.cooldown {
                    return false;
                }
            }
            lock.insert(sender_id, now);
            true
        } else {
            false
        }
    }
}

/// Rate limiter for task step progress notifications.
/// Enforces at most 1 short notification message per 5 seconds.
#[derive(Clone)]
pub struct StepRateLimiter {
    last_sent: Arc<Mutex<Option<Instant>>>,
    interval: Duration,
}

impl Default for StepRateLimiter {
    fn default() -> Self {
        Self::new(Duration::from_secs(5))
    }
}

impl StepRateLimiter {
    pub fn new(interval: Duration) -> Self {
        Self {
            last_sent: Arc::new(Mutex::new(None)),
            interval,
        }
    }

    /// Checks if a step progress message is allowed to be sent.
    /// Returns true and updates the timestamp if at least `interval` has elapsed.
    pub fn should_send(&self) -> bool {
        let now = Instant::now();
        let mut lock = self.last_sent.lock().unwrap();
        if let Some(last) = *lock {
            if now.duration_since(last) < self.interval {
                return false;
            }
        }
        *lock = Some(now);
        true
    }

    /// Resets the rate limiter for a fresh task or testing.
    pub fn reset(&self) {
        *self.last_sent.lock().unwrap() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step_rate_limiter_5s_interval() {
        let limiter = StepRateLimiter::new(Duration::from_millis(50));
        assert!(limiter.should_send(), "First notification must be allowed");
        assert!(
            !limiter.should_send(),
            "Immediate subsequent notification must be rate-limited"
        );

        std::thread::sleep(Duration::from_millis(55));
        assert!(
            limiter.should_send(),
            "Notification after interval must be allowed"
        );
    }
}
