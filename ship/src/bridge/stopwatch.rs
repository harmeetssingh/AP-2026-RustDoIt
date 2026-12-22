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

#[cfg(test)]
mod tests {
    //! What the stopwatch promises: the budget is a capped share of the deadline, it only
    //! shrinks, and the arithmetic never panics. No test sleeps longer than [`TINY_SLEEP`], and
    //! no assertion depends on how fast the machine is.

    use std::thread::sleep;
    use std::time::Duration;

    use super::Stopwatch;
    use crate::tuning::Tuning;

    /// A deadline of zero: the round is already over when it opens.
    const NO_DEADLINE_MS: u32 = 0;
    /// One hour: far more than any test takes, so the budget cannot run out during it.
    const LARGE_DEADLINE_MS: u32 = 60 * 60 * 1000;
    /// The deadline of case 3 of the task.
    const ONE_SECOND_MS: u32 = 1000;
    /// Half of the deadline.
    const HALF_SHARE: u32 = 50;
    /// The whole deadline: the cap of the share.
    const FULL_SHARE: u32 = 100;
    /// Two and a half times the deadline: must be capped at [`FULL_SHARE`].
    const OVER_FULL_SHARE: u32 = 250;
    /// No share at all.
    const ZERO_SHARE: u32 = 0;
    /// The only sleep of these tests: long enough for the clock to move, too short to matter.
    const TINY_SLEEP: Duration = Duration::from_millis(2);
    /// Far less than the unlimited budget, far more than any test takes.
    const AGES: Duration = Duration::from_secs(1_000_000_000);

    /// The share of the deadline the ship uses, as `sail` passes it.
    fn budget_percent() -> u32 {
        Tuning::default().budget_percent
    }

    /// The budget `start(deadline_ms, share_percent)` must grant: `share_percent` % of
    /// `deadline_ms`, with the share capped at 100 %.
    fn budget_of(deadline_ms: u32, share_percent: u32) -> Duration {
        let ms = u64::from(deadline_ms) * u64::from(share_percent.min(FULL_SHARE)) / u64::from(FULL_SHARE);
        Duration::from_millis(ms)
    }

    /// A deadline of 0 leaves no time at all: the ship must `Hold` at once (main §6.1: a late
    /// ship is recorded as playing `Hold`, so it is better to send it ourselves).
    #[test]
    fn zero_deadline_is_expired_immediately_with_nothing_remaining() {
        let stopwatch = Stopwatch::start(NO_DEADLINE_MS, budget_percent());

        assert!(stopwatch.expired());
        assert_eq!(stopwatch.remaining(), Duration::ZERO);
    }

    /// A share of 0 % leaves no time either, whatever the deadline.
    #[test]
    fn zero_share_is_expired_immediately_with_nothing_remaining() {
        let stopwatch = Stopwatch::start(LARGE_DEADLINE_MS, ZERO_SHARE);

        assert!(stopwatch.expired());
        assert_eq!(stopwatch.remaining(), Duration::ZERO);
    }

    /// With a large deadline, right after the start there is time left, but never more than the
    /// ship's share of the deadline.
    #[test]
    fn large_deadline_starts_unexpired_with_at_most_the_budget_share_remaining() {
        let budget = budget_of(LARGE_DEADLINE_MS, budget_percent());

        let stopwatch = Stopwatch::start(LARGE_DEADLINE_MS, budget_percent());

        assert!(!stopwatch.expired());
        assert!(stopwatch.remaining() > Duration::ZERO);
        assert!(stopwatch.remaining() <= budget);
    }

    /// The budget is the share of the deadline, not the whole deadline: 50 % of 1000 ms leaves
    /// at most 500 ms.
    #[test]
    fn half_share_of_one_second_leaves_at_most_half_a_second() {
        let half_a_second = budget_of(ONE_SECOND_MS, HALF_SHARE);

        let stopwatch = Stopwatch::start(ONE_SECOND_MS, HALF_SHARE);

        assert!(stopwatch.remaining() <= half_a_second);
    }

    /// `unlimited()` never runs out: tests that must be deterministic can rely on it.
    #[test]
    fn unlimited_is_never_expired_even_after_a_short_sleep() {
        let stopwatch = Stopwatch::unlimited();

        sleep(TINY_SLEEP);

        assert!(!stopwatch.expired());
        assert!(stopwatch.remaining() > AGES);
    }

    /// A share above 100 % is capped: the ship never plans beyond the deadline itself.
    #[test]
    fn share_above_full_is_capped_at_the_whole_deadline() {
        let whole_deadline = budget_of(LARGE_DEADLINE_MS, FULL_SHARE);

        let stopwatch = Stopwatch::start(LARGE_DEADLINE_MS, OVER_FULL_SHARE);

        assert!(!stopwatch.expired());
        assert!(stopwatch.remaining() <= whole_deadline);
    }

    /// The largest inputs never overflow: `u32::MAX` ms with a `u32::MAX` % share gives the
    /// whole `u32::MAX` ms, without panicking.
    #[test]
    fn largest_deadline_and_share_do_not_panic() {
        let whole_deadline = budget_of(u32::MAX, FULL_SHARE);

        let stopwatch = Stopwatch::start(u32::MAX, u32::MAX);

        assert!(!stopwatch.expired());
        assert!(stopwatch.remaining() <= whole_deadline);
    }

    /// Time only runs one way: a later reading of `remaining()` is never larger than an earlier
    /// one.
    #[test]
    fn remaining_never_grows_over_time() {
        let stopwatch = Stopwatch::start(LARGE_DEADLINE_MS, budget_percent());

        let before = stopwatch.remaining();
        sleep(TINY_SLEEP);
        let after = stopwatch.remaining();

        assert!(after <= before);
    }

    /// Even with no limit, `remaining()` never grows.
    #[test]
    fn unlimited_remaining_never_grows_over_time() {
        let stopwatch = Stopwatch::unlimited();

        let before = stopwatch.remaining();
        sleep(TINY_SLEEP);
        let after = stopwatch.remaining();

        assert!(after <= before);
    }

    /// `Stopwatch` is `Copy`: a copy keeps the original start, so copying does not restart the
    /// clock.
    #[test]
    fn a_copy_keeps_the_original_start() {
        let original = Stopwatch::start(LARGE_DEADLINE_MS, budget_percent());
        sleep(TINY_SLEEP);

        let copy = original;
        let fresh = Stopwatch::start(LARGE_DEADLINE_MS, budget_percent());

        assert!(copy.remaining() < fresh.remaining());
    }
}
