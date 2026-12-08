//! Standalone timer primitive — `Stopwatch`.
//!
//! Pause-aware elapsed-time clock used inside
//! `meditate_core::session::Session` (which owns the higher-level
//! phase/state machine).

use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub enum Stopwatch {
    Running {
        running_since: Duration,
        prior_accumulated: Duration,
    },
    Paused {
        accumulated: Duration,
    },
}

impl Stopwatch {
    pub fn started_at(now: Duration) -> Self {
        Self::Running {
            running_since: now,
            prior_accumulated: Duration::ZERO,
        }
    }

    pub fn paused_at(self, now: Duration) -> Self {
        Self::Paused {
            accumulated: self.elapsed(now),
        }
    }

    pub fn resumed_at(self, now: Duration) -> Self {
        Self::Running {
            running_since: now,
            prior_accumulated: self.elapsed(now),
        }
    }

    pub fn elapsed(&self, now: Duration) -> Duration {
        match self {
            Self::Running {
                running_since,
                prior_accumulated,
            } => *prior_accumulated + now.saturating_sub(*running_since),
            Self::Paused { accumulated } => *accumulated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopwatch_elapsed_is_now_minus_started_at() {
        let stopwatch = Stopwatch::started_at(Duration::from_secs(100));
        assert_eq!(stopwatch.elapsed(Duration::from_secs(110)), Duration::from_secs(10));
    }

    #[test]
    fn paused_stopwatch_does_not_accumulate_elapsed_after_pause() {
        let stopwatch = Stopwatch::started_at(Duration::from_secs(100))
            .paused_at(Duration::from_secs(110));
        assert_eq!(stopwatch.elapsed(Duration::from_secs(200)), Duration::from_secs(10));
    }

    #[test]
    fn resumed_stopwatch_continues_from_accumulated_elapsed() {
        let stopwatch = Stopwatch::started_at(Duration::from_secs(100))
            .paused_at(Duration::from_secs(110))
            .resumed_at(Duration::from_secs(200));
        assert_eq!(stopwatch.elapsed(Duration::from_secs(210)), Duration::from_secs(20));
    }
}
