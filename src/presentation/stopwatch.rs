//! The elapsed-time clock of a presentation, which can be paused and reset.
//! Time is passed in, so it can be tested without waiting.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Stopwatch {
    /// Time counted before the current run.
    accumulated: Duration,
    /// When the current run began, or `None` while paused.
    running_since: Option<Instant>,
}

impl Stopwatch {
    /// A stopwatch that starts counting at `now`.
    pub fn started(now: Instant) -> Self {
        Self {
            accumulated: Duration::ZERO,
            running_since: Some(now),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running_since.is_some()
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        match self.running_since {
            Some(since) => self.accumulated + now.saturating_duration_since(since),
            None => self.accumulated,
        }
    }

    pub fn pause(&mut self, now: Instant) {
        if self.running_since.is_some() {
            self.accumulated = self.elapsed(now);
            self.running_since = None;
        }
    }

    pub fn resume(&mut self, now: Instant) {
        if self.running_since.is_none() {
            self.running_since = Some(now);
        }
    }

    pub fn toggle(&mut self, now: Instant) {
        if self.is_running() {
            self.pause(now);
        } else {
            self.resume(now);
        }
    }

    /// Back to zero. A running stopwatch keeps running and a paused one stays paused.
    pub fn reset(&mut self, now: Instant) {
        self.accumulated = Duration::ZERO;
        if self.running_since.is_some() {
            self.running_since = Some(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn counts_from_the_moment_it_starts() {
        let t0 = Instant::now();
        let watch = Stopwatch::started(t0);
        assert!(watch.is_running());
        assert_eq!(watch.elapsed(t0), Duration::ZERO);
        assert_eq!(watch.elapsed(t0 + secs(16)), secs(16));
    }

    #[test]
    fn a_paused_stopwatch_stands_still() {
        let t0 = Instant::now();
        let mut watch = Stopwatch::started(t0);
        watch.pause(t0 + secs(10));
        assert!(!watch.is_running());
        assert_eq!(watch.elapsed(t0 + secs(10)), secs(10));
        assert_eq!(watch.elapsed(t0 + secs(500)), secs(10));
    }

    #[test]
    fn resuming_continues_from_where_it_stopped() {
        let t0 = Instant::now();
        let mut watch = Stopwatch::started(t0);
        watch.pause(t0 + secs(10));
        watch.resume(t0 + secs(100));
        assert_eq!(watch.elapsed(t0 + secs(100)), secs(10));
        assert_eq!(watch.elapsed(t0 + secs(105)), secs(15));
    }

    #[test]
    fn pausing_twice_or_resuming_twice_changes_nothing() {
        let t0 = Instant::now();
        let mut watch = Stopwatch::started(t0);
        watch.resume(t0 + secs(5)); // already running
        assert_eq!(watch.elapsed(t0 + secs(8)), secs(8));
        watch.pause(t0 + secs(10));
        watch.pause(t0 + secs(20)); // already paused
        assert_eq!(watch.elapsed(t0 + secs(30)), secs(10));
    }

    #[test]
    fn toggle_flips_between_running_and_paused() {
        let t0 = Instant::now();
        let mut watch = Stopwatch::started(t0);
        watch.toggle(t0 + secs(4));
        assert!(!watch.is_running());
        watch.toggle(t0 + secs(9));
        assert!(watch.is_running());
        assert_eq!(watch.elapsed(t0 + secs(11)), secs(6));
    }

    #[test]
    fn reset_goes_back_to_zero_and_keeps_running() {
        let t0 = Instant::now();
        let mut watch = Stopwatch::started(t0);
        watch.reset(t0 + secs(30));
        assert!(watch.is_running());
        assert_eq!(watch.elapsed(t0 + secs(30)), Duration::ZERO);
        assert_eq!(watch.elapsed(t0 + secs(33)), secs(3));
    }

    #[test]
    fn reset_while_paused_stays_paused_at_zero() {
        let t0 = Instant::now();
        let mut watch = Stopwatch::started(t0);
        watch.pause(t0 + secs(20));
        watch.reset(t0 + secs(25));
        assert!(!watch.is_running());
        assert_eq!(watch.elapsed(t0 + secs(99)), Duration::ZERO);
    }

    #[test]
    fn asking_for_a_time_before_the_start_does_not_go_negative() {
        let t0 = Instant::now();
        let watch = Stopwatch::started(t0 + secs(10));
        assert_eq!(watch.elapsed(t0), Duration::ZERO);
    }
}
