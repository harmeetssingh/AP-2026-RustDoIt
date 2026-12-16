//! The stopwatch: a component to keep track of how much time is left to decide

use std::time::{Duration, Instant};

/// The round's budget: a share of `deadline_ms`, measured from when the `RoundOpen` arrives.
#[derive(Clone, Copy, Debug)]
pub struct Stopwatch {
    started: Instant, //when it started
    budget: Duration, //how much time it can afford
}

impl Stopwatch {
    /// Starts now, with `share_percent` % of `deadline_ms`.
    #[must_use]
    pub fn start(deadline_ms: u32, share_percent: u32) -> Self {
        let ms = u64::from(deadline_ms) * u64::from(share_percent.min(100)) / 100;
        Self {
            started: Instant::now(),
            budget: Duration::from_millis(ms),
        }
    }

    /// No limit: for tests that must be deterministic.
    #[must_use]
    pub fn unlimited() -> Self {
        Self {
            started: Instant::now(),
            budget: Duration::MAX,
        }
    }

    /// Time left.
    #[must_use]
    pub fn remaining(&self) -> Duration {
        self.budget.saturating_sub(self.started.elapsed())
    }

    /// True when the budget is spent.
    #[must_use]
    pub fn expired(&self) -> bool {
        self.remaining().is_zero()
    }
}
