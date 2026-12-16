//! All the ship's tunable numbers, in one place
//! These variables don't have an optimal number

/// Project's constants
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// Percentile of `deadline_ms`, in which we can decide.
    pub budget_percent: u32,
    /// Max number of probable cells to start brute-force declaring the cells to find the treasure
    pub dig_max: usize,
    /// Extra number of turns to calculate the routes forward
    pub horizon_extra: u32,
    /// Longest wait accepted for the confirming `AskClue` once we hold the island's weakened clue
    pub confirm_wait_max: u32,
    /// Rounds before trying again an island that refused to give a clue
    pub pause_after_refusal: u32,
    /// Rounds before trying again a refused mooring (`NoBerth`, `IslandRefused`)
    pub mooring_pause: u32,
    /// Alert radius while moored, beyond `bombard_range`
    pub alert_extra: u32,
    /// If true, routes and the Guard never enter rocks
    pub rocks_forbidden: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            budget_percent: 80,
            dig_max: 3,
            horizon_extra: 8,
            confirm_wait_max: 3,
            pause_after_refusal: 15,
            mooring_pause: 3,
            alert_extra: 1,
            rocks_forbidden: true, //true for the fair
        }
    }
}
