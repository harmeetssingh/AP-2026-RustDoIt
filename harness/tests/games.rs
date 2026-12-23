//! Whole games through the harness, with stub Ships.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use admiralty::protocol::{Outcome, StartError};
use common::conformance::GenError;
use common::messages::harness_prelude::Action;
use common::shared::{ShipId, TurnMode};
use harness::cli::Config;
use harness::{GameChart, ReplayCheck, check_replay, run_game};

use support::{ciurma, config, flooding, holders, panicking, silent, watched};

#[test]
fn hostile_ships_cannot_stop_the_game() {
    for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
        let mut ships = vec![panicking(), silent(), flooding()];
        ships.extend(ciurma().into_iter().skip(3));
        // a 40 ms deadline: the silent Ship must be cut off every round
        let report = run_game::<GameChart>(&config(15, 40, mode), ships).expect("generates");
        assert!(report.outcome.is_some(), "every game ends with an outcome");
        assert_eq!(report.replay, ReplayCheck::Matches);
        // the panicking and the silent Ship (ids 0 and 1) hold in every round
        for round in &report.record.rounds {
            for applied in round.applied.iter().filter(|a| a.ship.0 < 2) {
                assert_eq!(applied.action, Action::Hold);
            }
        }
    }
}

#[test]
fn holders_reach_the_round_cap_in_both_modes() {
    for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
        let report = run_game::<GameChart>(&config(5, 200, mode), holders()).expect("generates");
        assert_eq!(report.rounds, 5);
        let Some(Outcome::RoundCap { ranking }) = report.outcome else {
            panic!("expected the round cap, got {:?}", report.outcome);
        };
        assert!(ranking.iter().all(|s| s.sunk_round.is_none() && s.full_clues == 0));
        assert_eq!(report.record.rounds.len(), 5);
        assert!(report.record.rounds.iter().all(|r| r.mode == mode));
        assert_eq!(report.replay, ReplayCheck::Matches);
    }
}

#[test]
fn a_game_is_not_replayed_unless_asked() {
    let config = Config {
        verify_replay: false,
        ..config(3, 200, TurnMode::Simultaneous)
    };
    let report = run_game::<GameChart>(&config, holders()).expect("generates");
    assert_eq!(report.replay, ReplayCheck::Skipped);
}

#[test]
fn a_tampered_history_is_caught_by_the_replay() {
    let report = run_game::<GameChart>(&config(3, 100, TurnMode::Simultaneous), holders()).expect("generates");
    let mut history = report.history.clone();
    history.push(Vec::new());
    assert_eq!(
        check_replay::<GameChart>(&report.record, &history),
        ReplayCheck::Diverged { round: 3 }
    );
    let mut record = report.record.clone();
    record.params.archipelago_radius = 0;
    assert!(matches!(
        check_replay::<GameChart>(&record, &report.history),
        ReplayCheck::Failed(_)
    ));
}

#[test]
fn the_same_seed_plays_the_same_game() {
    let a = run_game::<GameChart>(&config(8, 200, TurnMode::Simultaneous), holders()).expect("generates");
    let b = run_game::<GameChart>(&config(8, 200, TurnMode::Simultaneous), holders()).expect("generates");
    assert_eq!(a.record, b.record);
    assert_eq!(a.history, b.history);
    assert_eq!(a.outcome, b.outcome);
}

#[test]
fn a_failed_generation_starts_no_ship() {
    let started = Arc::new(AtomicBool::new(false));
    let mut bad = config(5, 100, TurnMode::Simultaneous);
    bad.params.archipelago_radius = bad.params.vision_range;
    let ships = ShipId::ALL.iter().map(|_| watched(&started)).collect();
    let result = run_game::<GameChart>(&bad, ships);
    assert_eq!(result.err(), Some(StartError::Generation(GenError::VisionRangeTooHigh)));
    assert!(!started.load(Ordering::SeqCst));
}
