//! Game harness: builds the Chart, spawns the 6 Ship threads via `admiralty::play`,
//! and prints the final summary.

use std::io::Write;

pub mod cli;
pub mod fleet;
pub mod summary;
pub mod watch;

use summary::Summary;

use admiralty::CartographerMain;
use admiralty::ShipMain;
use admiralty::protocol::{Chart, GenError, Outcome, Report, StartError, WelcomeMap};
use admiralty::record::{GameRecord, replay};
use common::shared::Round;

use crate::cli::{Command, Config, USAGE};

/// Exit codes of the `rustdoit-harness` binary.
pub mod exit {
    /// The game was played (or the help was printed).
    pub const OK: u8 = 0;
    /// The world could not be generated, so no game started.
    pub const START_FAILED: u8 = 1;
    /// The command line was invalid; nothing was played.
    pub const BAD_COMMAND_LINE: u8 = 2;
    /// The replay did not match the game, or the world could not be regenerated for it.
    pub const REPLAY_DIVERGED: u8 = 3;
    /// The record could not be written to the `--record` path.
    pub const RECORD_FAILED: u8 = 4;
}

/// What the replay of a game found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ReplayCheck {
    /// No replay was asked for (`--verify-replay` not given).
    Skipped,
    /// The replay produced the same reports as the game.
    Matches,
    /// The replay differs from the game, first at this round index.
    Diverged {
        /// The index in the history of the first differing round.
        round: usize,
    },
    /// The world of the record could not be generated again.
    Failed(GenError),
}

/// The Chart the harness plays on: our Chart, with the group's Islands.
pub type GameChart = rustdoit_chart::Chart<rustdoit_chart::GroupRoster>;

/// Everything one finished game leaves behind.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GameReport {
    /// The last round played (0 if none was).
    pub rounds: Round,
    /// The outcome the Chart reports, `None` if the game did not end.
    pub outcome: Option<Outcome>,
    /// The record of the game, seed included.
    pub record: GameRecord,
    /// The reports sent to the Ships, round by round.
    pub history: Vec<Vec<Report>>,
    /// The result of the replay, if one was asked for.
    pub replay: ReplayCheck,
}

/// Runs one game without a Cartographer.
///
/// # Errors
/// Fails if the world cannot be generated; then no Ship is started.
pub fn run_game<C: Chart>(config: &Config, ships: Vec<ShipMain<WelcomeMap>>) -> Result<GameReport, StartError> {
    run_game_with::<C>(config, ships, None)
}

/// Same as [`run_game`], but with an optional Cartographer thread.
///
/// Returns once the game is over. A Ship that panics or never answers holds
/// every round; the game still ends.
///
/// # Errors
/// Same as [`run_game`].
pub fn run_game_with<C: Chart>(
    config: &Config,
    ships: Vec<ShipMain<WelcomeMap>>,
    cartographer: Option<CartographerMain>,
) -> Result<GameReport, StartError> {
    // an unused slot is dropped now: otherwise `play` keeps the channel open and logs drops
    let cartographer = cartographer.unwrap_or_else(|| Box::new(drop));
    let engine = admiralty::play::<C>(config.seed, &config.params, config.mode, ships, Some(cartographer))?;
    let record = engine.record().clone();
    let history = engine.history().to_vec();
    let replay = if config.verify_replay {
        check_replay::<C>(&record, &history)
    } else {
        ReplayCheck::Skipped
    };
    let rounds: Round = record.rounds.last().map_or(0, |r| r.round);
    Ok(GameReport {
        rounds,
        outcome: engine.chart().outcome(),
        record,
        history,
        replay,
    })
}

/// Replays `record` on a fresh Chart and compares the reports with `history`.
///
/// Never panics: a record whose world cannot be generated is `Failed`.
#[must_use]
pub fn check_replay<C: Chart>(record: &GameRecord, history: &[Vec<Report>]) -> ReplayCheck {
    match replay::<C>(record) {
        Ok(replayed) => match first_divergence(history, &replayed) {
            None => ReplayCheck::Matches,
            Some(round) => ReplayCheck::Diverged { round },
        },
        Err(e) => ReplayCheck::Failed(e),
    }
}

/// The index of the first round where `a` and `b` differ, or where one of them ends first.
/// `None` when they are equal.
#[must_use]
pub fn first_divergence(a: &[Vec<Report>], b: &[Vec<Report>]) -> Option<usize> {
    let common = a.iter().zip(b).position(|(x, y)| x != y);
    common.or_else(|| (a.len() != b.len()).then(|| a.len().min(b.len())))
}

/// The whole binary, so it can be tested. Parses `args`, plays one game and
/// writes the output to `out` and the errors to `err`. `ships` is only called
/// for a valid command line. Returns an exit code from [`exit`].
pub fn execute<C, I, S, O, E>(
    args: I,
    ships: impl FnOnce() -> Vec<ShipMain<WelcomeMap>>,
    out: &mut O,
    err: &mut E,
) -> u8
where
    C: Chart,
    I: IntoIterator<Item = S>,
    S: Into<String>,
    O: Write,
    E: Write,
{
    let config = match cli::parse(args) {
        Ok(Command::Run(config)) => config,
        Ok(Command::Help) => {
            let _ = writeln!(out, "{USAGE}");
            return exit::OK;
        }
        Err(e) => {
            let _ = writeln!(err, "error: {e}\n\n{USAGE}");
            return exit::BAD_COMMAND_LINE;
        }
    };
    let (cartographer, done) = if config.watch {
        match watch::cartographer::<C>(&config) {
            Ok(w) => (Some(w.main), Some(w.done)),
            Err(e) => {
                let _ = writeln!(err, "error: {e}");
                return exit::START_FAILED;
            }
        }
    } else {
        (None, None)
    };
    let report = match run_game_with::<C>(&config, ships(), cartographer) {
        Ok(report) => report,
        Err(e) => {
            let _ = writeln!(err, "error: {e}");
            return exit::START_FAILED;
        }
    };
    if let Some(done) = &done {
        watch::Watcher::wait(done);
    }
    let summary = Summary {
        rounds: report.rounds,
        outcome: report.outcome,
    };
    let _ = writeln!(out, "{summary}");
    // the summary is printed even when the record cannot be written
    let mut code = exit::OK;
    if let Some(path) = &config.record
        && let Err(e) = std::fs::write(path, format!("{:#?}\n", report.record))
    {
        let _ = writeln!(err, "error: cannot write the record to {}: {e}", path.display());
        code = exit::RECORD_FAILED;
    }
    match report.replay {
        ReplayCheck::Skipped => code,
        ReplayCheck::Matches => {
            let _ = writeln!(out, "replay: matches");
            code
        }
        // a replay failure takes priority over a record failure
        ReplayCheck::Diverged { round } => {
            let _ = writeln!(err, "replay: diverges at round index {round}");
            exit::REPLAY_DIVERGED
        }
        ReplayCheck::Failed(e) => {
            let _ = writeln!(err, "replay: cannot regenerate the world: {e}");
            exit::REPLAY_DIVERGED
        }
    }
}
