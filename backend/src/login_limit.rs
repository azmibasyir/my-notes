use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Five failed password attempts within the window block the key for a while.
const MAX_FAILURES: u32 = 5;
const FAILURE_WINDOW: Duration = Duration::from_secs(15 * 60);
const BLOCK_DURATION: Duration = Duration::from_secs(15 * 60);

/// Hard cap so a flood of spoofed or rotating client keys cannot grow the map
/// without bound. Stale entries are pruned when the cap is reached.
const MAX_ENTRIES: usize = 2_048;

#[derive(Debug)]
struct Entry {
    failures: u32,
    window_started: Instant,
    blocked_until: Option<Instant>,
    last_seen: Instant,
}

/// In-memory login throttle. The API is intentionally single-process, so this
/// state does not need to be shared across replicas.
#[derive(Clone, Debug)]
pub struct LoginLimiter {
    entries: Arc<Mutex<HashMap<String, Entry>>>,
    max_failures: u32,
    window: Duration,
    block: Duration,
}

impl Default for LoginLimiter {
    fn default() -> Self {
        Self::new(MAX_FAILURES, FAILURE_WINDOW, BLOCK_DURATION)
    }
}

impl LoginLimiter {
    pub fn new(max_failures: u32, window: Duration, block: Duration) -> Self {
        Self {
            entries: Arc::new(Mutex::new(HashMap::new())),
            max_failures,
            window,
            block,
        }
    }

    /// Returns the remaining block time in seconds, or `None` when the key is
    /// allowed to try again.
    pub fn retry_after(&self, key: &str) -> Option<u64> {
        let now = Instant::now();
        let mut entries = self.lock();

        let expired = entries
            .get(key)
            .is_some_and(|entry| match entry.blocked_until {
                Some(until) => until <= now,
                None => entry.window_started.elapsed() >= self.window,
            });
        if expired {
            entries.remove(key);
            return None;
        }

        entries
            .get(key)
            .and_then(|entry| match entry.blocked_until {
                Some(until) if until > now => Some(seconds_until(until, now)),
                _ => None,
            })
    }

    /// Records a failed password attempt. Returns the block duration when this
    /// attempt reaches the threshold.
    pub fn record_failure(&self, key: &str) -> Option<u64> {
        let now = Instant::now();
        let mut entries = self.lock();
        self.prune(&mut entries, now);

        let entry = entries.entry(key.to_owned()).or_insert_with(|| Entry {
            failures: 0,
            window_started: now,
            blocked_until: None,
            last_seen: now,
        });

        if let Some(until) = entry.blocked_until {
            if until > now {
                return Some(seconds_until(until, now));
            }
            *entry = Entry {
                failures: 0,
                window_started: now,
                blocked_until: None,
                last_seen: now,
            };
        } else if entry.window_started.elapsed() >= self.window {
            *entry = Entry {
                failures: 0,
                window_started: now,
                blocked_until: None,
                last_seen: now,
            };
        }

        entry.failures += 1;
        entry.last_seen = now;

        if entry.failures >= self.max_failures {
            let until = now + self.block;
            entry.blocked_until = Some(until);
            Some(seconds_until(until, now))
        } else {
            None
        }
    }

    /// A successful login clears the failure history for this key.
    pub fn clear(&self, key: &str) {
        self.lock().remove(key);
    }

    fn prune(&self, entries: &mut HashMap<String, Entry>, now: Instant) {
        if entries.len() < MAX_ENTRIES {
            return;
        }

        let ttl = self.window + self.block;
        entries.retain(|_, entry| {
            let active = entry.blocked_until.is_some_and(|until| until > now)
                || entry.window_started.elapsed() < self.window;
            active && now.duration_since(entry.last_seen) < ttl
        });

        // If every remaining key is still active, evict the least recently seen
        // one so the map stays bounded. An attacker can push out another
        // client's throttle, but cannot bypass its own.
        if entries.len() < MAX_ENTRIES {
            return;
        }
        let Some(oldest) = entries
            .iter()
            .min_by_key(|(_, entry)| entry.last_seen)
            .map(|(key, _)| key.clone())
        else {
            return;
        };
        entries.remove(&oldest);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn seconds_until(deadline: Instant, now: Instant) -> u64 {
    let remaining = deadline.saturating_duration_since(now);
    remaining
        .as_secs()
        .saturating_add(u64::from(remaining.subsec_nanos() > 0))
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_the_configured_number_of_failures() {
        let limiter = LoginLimiter::new(2, Duration::from_secs(60), Duration::from_secs(30));

        assert_eq!(limiter.retry_after("client"), None);
        assert_eq!(limiter.record_failure("client"), None);
        assert!(limiter.record_failure("client").is_some());
        assert!(limiter.retry_after("client").is_some());
    }

    #[test]
    fn successful_login_clears_the_counter() {
        let limiter = LoginLimiter::new(2, Duration::from_secs(60), Duration::from_secs(30));

        assert_eq!(limiter.record_failure("client"), None);
        limiter.clear("client");
        assert_eq!(limiter.record_failure("client"), None);
        assert_eq!(limiter.retry_after("client"), None);
    }

    #[test]
    fn keys_are_independent() {
        let limiter = LoginLimiter::new(1, Duration::from_secs(60), Duration::from_secs(30));

        assert!(limiter.record_failure("one").is_some());
        assert!(limiter.retry_after("one").is_some());
        assert_eq!(limiter.retry_after("two"), None);
    }
}
