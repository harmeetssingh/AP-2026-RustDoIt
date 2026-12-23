//! Terminal Cartographer setup for `--watch`.

use std::time::Duration;

use admiralty::CartographerMain;
use admiralty::protocol::{Chart, StartError, welcome_map};
use cartographer::{Cartographer, CartographerConfig, spawn_stdin_reader};
use crossbeam_channel::Receiver;

use crate::cli::Config;

/// How long to wait after the game for the last rounds to be drawn.
pub const FINISH_TIMEOUT: Duration = Duration::from_secs(5);

/// A Cartographer ready to be attached to a game, and the signal that it has finished.
pub struct Watcher {
    /// The thread the engine starts for the Cartographer.
    pub main: CartographerMain,
    /// Disconnects when the Cartographer has finished drawing.
    pub done: Receiver<()>,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher").finish_non_exhaustive()
    }
}

impl Watcher {
    /// Waits, for at most [`FINISH_TIMEOUT`], until the Cartographer has finished.
    ///
    /// `admiralty::play` does not join the Cartographer thread, so we wait here
    /// before exiting. Never panics.
    pub fn wait(done: &Receiver<()>) {
        let _ = done.recv_timeout(FINISH_TIMEOUT);
    }
}

/// Builds a Cartographer for `config`. It draws the world of `config`, which
/// is generated once more here, so that the game itself is not handed over.
///
/// # Errors
/// Fails if world generation or the conversion of its map fails.
pub fn cartographer<C: Chart>(config: &Config) -> Result<Watcher, StartError> {
    let chart = C::generate(config.seed, &config.params).map_err(StartError::Generation)?;
    let map = welcome_map(chart.map()).map_err(StartError::Map)?;
    let (finished, done) = crossbeam_channel::bounded::<()>(0);
    let main: CartographerMain = Box::new(move |comms| {
        // dropped when the Cartographer returns, which disconnects `done`
        let _finished = finished;
        let (commands, user_commands) = crossbeam_channel::unbounded();
        // not joined: it blocks on stdin until the process exits
        let _reader = spawn_stdin_reader(commands);
        Cartographer::new(map, comms, user_commands, CartographerConfig::default()).run(&mut std::io::stdout());
    });
    Ok(Watcher { main, done })
}
