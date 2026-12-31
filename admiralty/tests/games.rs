//! Integration tests: whole games with our Chart (with the group's Islands)
//! and real Ships on their own threads, 10 fixed seeds in both turn modes.
//!
//! Every game must end without a panic, within the round cap, and with an
//! outcome; every Ship but the `mailer` must really play (not only `Hold`);
//! and its record must replay to exactly the reports the game produced.
//!
//! Three fleets: six of our Ships; five of ours with one `mailer` that sends a
//! letter with a Clue every round, so the Chart's `learn` is replayed too (our
//! Ships send no letters); and the Ships we bought, with ours in the places
//! still free.

use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use admiralty::engine::Engine;
use admiralty::protocol::{Action, AdmiraltyToShip, Chart as _, Letter, ShipToAdmiralty, TurnMode, WelcomeMap};
use admiralty::record::replay;
use admiralty::{ShipMain, play, ship_main};
use bought_ships::bought_ships;
use common::clues::Clue;
use common::geometry::Cell;
use common::messages::harness_prelude::{CommsOutcome, ShipMessageManager};
use common::shared::{Params, Seed, ShipId};
use rustdoit_chart::{Chart, GroupRoster};
use rustdoit_ship::RustDoItShip;

type RealChart = Chart<GroupRoster>;

/// Builds the six Ships of a fleet, in `ShipId` order.
type Fleet = fn() -> Vec<ShipMain<WelcomeMap>>;

/// The 10 fixed seeds; each is played in both turn modes.
const SEEDS: [Seed; 10] = [1, 2, 3, 5, 8, 13, 21, 34, 55, 89];

/// How long a Ship may take to end its thread once the game is over.
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);

/// Default parameters with a longer deadline: a busy machine must not turn an
/// answer into a `Hold`. The Ships answer at once, so the games are not slower.
fn params() -> Params {
    Params::default().with_round_deadline_ms(10_000)
}

/// Tells the test how a Ship's thread ended: `true` if it panicked.
struct ExitReport {
    ship: usize,
    tx: Sender<(usize, bool)>,
}

impl Drop for ExitReport {
    fn drop(&mut self) {
        let _ = self.tx.send((self.ship, std::thread::panicking()));
    }
}

/// Plays a game with `ships` and returns it once every Ship's thread has ended.
///
/// # Panics
/// If the game does not start, or if a Ship's thread panics or is still
/// running [`EXIT_TIMEOUT`] after the game. Without this check a Ship that
/// panics would only hold, and the game would still pass.
fn play_watched(at: &str, seed: Seed, mode: TurnMode, ships: Vec<ShipMain<WelcomeMap>>) -> Engine<RealChart> {
    let (tx, exits) = channel();
    let count = ships.len();
    let watched = ships
        .into_iter()
        .enumerate()
        .map(|(ship, main)| {
            let report = ExitReport { ship, tx: tx.clone() };
            Box::new(move |ch| {
                let _report = report;
                main(ch);
            }) as ShipMain<WelcomeMap>
        })
        .collect();
    let e = play::<RealChart>(seed, &params(), mode, watched, None).unwrap_or_else(|err| panic!("{at}: {err:?}"));
    for _ in 0..count {
        let (ship, panicked) = exits
            .recv_timeout(EXIT_TIMEOUT)
            .unwrap_or_else(|_| panic!("{at}: a Ship is still running after the game"));
        assert!(!panicked, "{at}: Ship {ship} panicked");
    }
    e
}

/// One of our Ships.
fn ours() -> ShipMain<WelcomeMap> {
    ship_main::<WelcomeMap, RustDoItShip<WelcomeMap>>()
}

/// Holds every round and sends the next Ship a letter with a Clue.
fn mailer() -> ShipMain<WelcomeMap> {
    Box::new(|ch| {
        let mut me = ShipId(0);
        loop {
            match ch.receive_from_admiralty() {
                CommsOutcome::Success(Some(AdmiraltyToShip::Welcome { ship, .. })) => me = ship,
                CommsOutcome::Success(Some(AdmiraltyToShip::RoundOpen { round, token, .. })) => {
                    let letter = Letter {
                        to: ShipId((me.0 + 1) % 6),
                        clues: vec![Clue::Within {
                            centre: Cell { q: 0, r: 0 },
                            radius: 3,
                        }],
                        text: format!("round {round}: look near the centre"),
                    };
                    let _ = ch.send_to_admiralty(ShipToAdmiralty::Submit {
                        round,
                        token,
                        action: Action::Hold,
                        outbox: vec![letter],
                    });
                }
                CommsOutcome::Success(Some(AdmiraltyToShip::GameOver { .. })) | CommsOutcome::NonExistent => {
                    return;
                }
                _ => {}
            }
        }
    })
}

/// Six of our Ships.
fn our_fleet() -> Vec<ShipMain<WelcomeMap>> {
    (0..6).map(|_| ours()).collect()
}

/// The Ships we bought, then ours up to six. A Ship added to `bought_ships`
/// plays here with no change to this file.
fn bought_fleet() -> Vec<ShipMain<WelcomeMap>> {
    let mut ships = bought_ships();
    ships.extend((ships.len()..6).map(|_| ours()));
    ships
}

/// The fleets every seed is played with: a name and a way to build six Ships.
fn fleets() -> Vec<(&'static str, Fleet)> {
    vec![
        ("ours", our_fleet),
        ("ours + mailer", || {
            let mut ships = vec![mailer()];
            ships.extend((1..6).map(|_| ours()));
            ships
        }),
        ("bought + ours", bought_fleet),
    ]
}

/// Plays one game and checks everything a finished game must satisfy.
///
/// # Panics
/// If the game breaks one of those rules; the message says which game.
fn check_game(seed: Seed, mode: TurnMode, fleet: &str, ships: Vec<ShipMain<WelcomeMap>>) {
    let at = format!("seed {seed}, {mode:?}, fleet {fleet}");
    let round_cap = params().round_cap;
    let e = play_watched(&at, seed, mode, ships);
    let record = e.record();

    let rounds = u32::try_from(record.rounds.len()).unwrap();
    assert!(rounds >= 1, "{at}: no round was played");
    assert!(rounds <= round_cap, "{at}: {rounds} rounds, cap {round_cap}");
    assert!(e.chart().outcome().is_some(), "{at}: the game ended without an outcome");

    // One Ship at a time: a single live Ship must not hide five dead ones.
    // The mailer (Ship 0 of its fleet) only holds.
    let mailer = fleet.contains("mailer").then_some(ShipId(0));
    for ship in ShipId::ALL.into_iter().filter(|s| Some(*s) != mailer) {
        let acted = record
            .rounds
            .iter()
            .flat_map(|r| &r.applied)
            .any(|a| a.ship == ship && a.action != Action::Hold);
        assert!(acted, "{at}: Ship {} did nothing but Hold", ship.0);
    }
    if mailer.is_some() {
        assert!(
            record.rounds.iter().any(|r| !r.letters.is_empty()),
            "{at}: the mailer's letters are not in the record"
        );
    }

    let again = replay::<RealChart>(record).unwrap_or_else(|err| panic!("{at}: replay failed: {err:?}"));
    assert_eq!(
        again.len(),
        e.history().len(),
        "{at}: replay has a different number of rounds"
    );
    for (i, (a, b)) in again.iter().zip(e.history()).enumerate() {
        assert_eq!(a, b, "{at}: replay differs at round {}", i + 1);
    }
}

/// Plays every seed of `SEEDS` in `mode` with every fleet.
///
/// # Panics
/// As [`check_game`].
fn play_all(mode: TurnMode) {
    for (name, build) in fleets() {
        for seed in SEEDS {
            check_game(seed, mode, name, build());
        }
    }
}

#[test]
fn ten_simultaneous_games_end_and_replay() {
    play_all(TurnMode::Simultaneous);
}

#[test]
fn ten_sequential_games_end_and_replay() {
    play_all(TurnMode::Sequential);
}

#[test]
fn the_same_seed_gives_the_same_game() {
    // Our Ships answer long before the deadline, so the threads cannot change
    // what is played: the same seed must give the same record.
    for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
        let at = format!("seed 4, {mode:?}");
        let first = play_watched(&at, 4, mode, our_fleet());
        let second = play_watched(&at, 4, mode, our_fleet());
        assert_eq!(first.record(), second.record(), "{mode:?}");
        assert_eq!(first.history(), second.history(), "{mode:?}");
    }
}
