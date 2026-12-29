//! A game with the bought ships to check that they play with the Admiralty and the Chart

use admiralty::protocol::WelcomeMap;
use admiralty::{ShipMain, ship_main};
use bought_ships::bought_ships;
use common::shared::TurnMode;
use harness::cli::Config;
use harness::{GameChart, ReplayCheck, run_game};
use rustdoit_ship::RustDoItShip;

fn fleet() -> Vec<ShipMain<WelcomeMap>> {
    let mut ships = bought_ships();
    while ships.len() < 6 {
        ships.push(ship_main::<WelcomeMap, RustDoItShip<WelcomeMap>>());
    }
    ships
}

/// Plays one whole game and checks that it ends and replays the same
fn play(seed: u64, mode: TurnMode) {
    let mut config = Config {
        seed,
        mode,
        verify_replay: true,
        ..Config::default()
    };
    config.params.round_cap = 200;

    let report = run_game::<GameChart>(&config, fleet()).unwrap();

    assert!(report.outcome.is_some());
    assert_eq!(report.replay, ReplayCheck::Matches);
}

#[test]
fn simultaneous_games_end_and_replay_the_same() {
    play(1, TurnMode::Simultaneous);
    play(2, TurnMode::Simultaneous);
}

#[test]
fn sequential_games_end_and_replay_the_same() {
    play(1, TurnMode::Sequential);
    play(2, TurnMode::Sequential);
}
