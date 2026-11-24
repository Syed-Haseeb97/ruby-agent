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

/// Rate limiter & batch queue for task step progress notifications (D2).
/// Enforces at most 1 notification message per 5 seconds for normal step completions
/// by queueing & batching intermediate steps (never dropping them).
/// Failures and completion bypass the rate limiter and flush immediately.
#[derive(Clone)]
pub struct StepRateLimiter {
    last_sent: Arc<Mutex<Option<Instant>>>,
    pending_batch: Arc<Mutex<Vec<String>>>,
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
            pending_batch: Arc::new(Mutex::new(Vec::new())),
            interval,
        }
    }

    /// Checks if a step progress message is allowed to be sent immediately.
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

    /// Queues a normal step completion line. If `interval` has elapsed since the last send,
    /// drains all queued lines into one batched message and returns `Some(msg)`.
    /// Otherwise keeps it queued and returns `None` (never dropped).
    pub fn enqueue_or_flush(&self, line: String) -> Option<String> {
        let mut batch = self.pending_batch.lock().unwrap();
        batch.push(line);

        let now = Instant::now();
        let mut last = self.last_sent.lock().unwrap();
        let can_send = match *last {
            Some(prev) => now.duration_since(prev) >= self.interval,
            None => true,
        };
        if can_send {
            *last = Some(now);
            let drained: Vec<String> = batch.drain(..).collect();
            Some(drained.join("\n"))
        } else {
            None
        }
    }

    /// Flushes any queued step lines if `interval` has elapsed since `last_sent`.
    pub fn flush_if_ready(&self) -> Option<String> {
        let mut batch = self.pending_batch.lock().unwrap();
        if batch.is_empty() {
            return None;
        }
        let now = Instant::now();
        let mut last = self.last_sent.lock().unwrap();
        let can_send = match *last {
            Some(prev) => now.duration_since(prev) >= self.interval,
            None => true,
        };
        if can_send {
            *last = Some(now);
            let drained: Vec<String> = batch.drain(..).collect();
            Some(drained.join("\n"))
        } else {
            None
        }
    }

    /// Bypasses the 5s rate limit for failures and completion (D2):
    /// drains any queued step lines, appends `urgent_line` if present,
    /// updates `last_sent`, and returns the combined message immediately.
    pub fn flush_bypass_for_urgent(&self, urgent_line: Option<String>) -> Option<String> {
        let mut batch = self.pending_batch.lock().unwrap();
        let mut lines: Vec<String> = batch.drain(..).collect();
        if let Some(u) = urgent_line {
            lines.push(u);
        }
        if lines.is_empty() {
            return None;
        }
        *self.last_sent.lock().unwrap() = Some(Instant::now());
        Some(lines.join("\n"))
    }

    /// Resets the rate limiter and clears any pending batch for a fresh task or testing.
    pub fn reset(&self) {
        *self.last_sent.lock().unwrap() = None;
        self.pending_batch.lock().unwrap().clear();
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
