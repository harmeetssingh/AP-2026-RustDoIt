//! Ships that misbehave, with real threads and the channels: a Ship that
//! never answers, panics, floods, guesses tokens or vanishes counts as `Hold`,
//! the game still ends on time, and every Ship gets `GameOver` exactly once.
//!
//! These tests go through `admiralty::play`, so they also cover the transport
//! (deadlines, draining, full channels). The deadlines are short (15–50 ms) to
//! keep the suite fast; the time limits asserted are generous, so a slow
//! machine does not make them fail.

#![allow(clippy::too_many_lines)]

mod fake;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use admiralty::protocol::{Action, EndReason, Rejection, TurnMode};
use admiralty::{ShipMain, play};
use common::geometry::DefaultMap;
use common::shared::ShipId;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use fake::{
    FakeChart, Seen, deaf, flooder, forger, holder, panicker, params, quitter, scripted, silent, vanished, wrong_round,
};

/// What every Ship reported, grouped by Ship, in arrival order.
type Seen6 = BTreeMap<ShipId, Vec<Seen>>;

/// Both modes, for the tests that must hold in each of them.
const MODES: [TurnMode; 2] = [TurnMode::Simultaneous, TurnMode::Sequential];

/// Groups what each Ship saw, once every scripted Ship has finished.
///
/// The test gives its own `Sender` back (`tx`), so the channel disconnects
/// exactly when the last Ship thread has returned and dropped its clone.
/// A scripted Ship returns as soon as the Admiralty drops its channels, which
/// happens when `play` returns. So, unlike a fixed sleep, this never misses a
/// late report on a slow machine. The 5 s timeout only stops a Ship that
/// would never return from hanging the suite; such a Ship fails the test.
fn seen(tx: Sender<(ShipId, Seen)>, log: &Receiver<(ShipId, Seen)>) -> Seen6 {
    drop(tx);
    let mut m: Seen6 = BTreeMap::new();
    loop {
        match log.recv_timeout(Duration::from_secs(5)) {
            Ok((s, x)) => m.entry(s).or_default().push(x),
            Err(RecvTimeoutError::Disconnected) => return m,
            Err(RecvTimeoutError::Timeout) => panic!("a scripted Ship did not return after the game"),
        }
    }
}

/// The `GameOver` reasons a Ship received (must be exactly one).
fn overs(v: &[Seen]) -> Vec<EndReason> {
    v.iter()
        .filter_map(|x| if let Seen::Over(_, r) = x { Some(*r) } else { None })
        .collect()
}

/// Every action the Chart applied for `ship`, in order.
fn applied(chart: &FakeChart, ship: ShipId) -> Vec<Action> {
    chart.log.iter().filter(|l| l.1 == ship).map(|l| l.2).collect()
}

/// Six Ships that never answer: each round lasts one deadline, everybody
/// holds, and every round is opened exactly once for every Ship.
#[test]
fn silent_ships_hold_and_the_game_ends_on_time() {
    for mode in MODES {
        let (tx, rx) = unbounded();
        let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| silent(tx.clone())).collect();
        let start = Instant::now();
        let e = play::<FakeChart>(1, &params(10, 20), mode, ships, None).unwrap();
        // Simultaneous: 10 rounds × 20 ms; Sequential: 10 × 6 × 20 ms = 1.2 s.
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{mode:?}: took {:?}",
            start.elapsed()
        );
        assert_eq!(e.record().rounds.len(), 10, "{mode:?}");
        assert!(e.chart().log.iter().all(|l| l.2 == Action::Hold), "{mode:?}");
        let m = seen(tx, &rx);
        for s in ShipId::ALL {
            let v = &m[&s];
            assert_eq!(v[0], Seen::Welcome, "{mode:?}: Welcome comes first");
            for round in 1..=10 {
                assert_eq!(
                    v.iter().filter(|x| **x == Seen::Open(round)).count(),
                    1,
                    "{mode:?}, ship {}: round {round} opened once",
                    s.0
                );
            }
            assert_eq!(overs(v), vec![EndReason::RoundCap], "{mode:?}");
            assert!(matches!(v.last(), Some(Seen::Over(..))), "GameOver is the last message");
            assert!(!v.contains(&Seen::AfterOver));
        }
    }
}

/// One Ship of each bad kind in the same game. None of them can stop the
/// game, slow it beyond one deadline per round, or get an action applied
/// that it was not entitled to.
#[test]
fn hostile_and_broken_ships_cannot_stop_the_game() {
    for mode in MODES {
        let (tx, rx) = unbounded();
        let ships: Vec<ShipMain<DefaultMap>> = vec![
            holder(tx.clone()),      // 0: the only honest one
            panicker(),              // 1: panics after two messages
            wrong_round(tx.clone()), // 2: always names the next round
            flooder(),               // 3: 1 real Hold + 100 fakes per round
            quitter(tx.clone()),     // 4: stops answering after round 3
            deaf(2_000),             // 5: never reads, its channel fills up
        ];
        let start = Instant::now();
        let e = play::<FakeChart>(3, &params(30, 15), mode, ships, None).unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "{mode:?}: took {:?}",
            start.elapsed()
        );
        assert_eq!(e.record().rounds.len(), 30, "{mode:?}");
        let m = seen(tx, &rx);
        for s in [0, 2, 4].map(ShipId) {
            assert_eq!(overs(&m[&s]), vec![EndReason::RoundCap], "{mode:?}, ship {}", s.0);
            assert!(!m[&s].contains(&Seen::AfterOver));
        }
        // Wrong rounds are discarded without an answer (Protocol, "Two modes,
        // one Ship": "submissions for closed rounds are discarded") and played as Hold.
        assert!(!m[&ShipId(2)].iter().any(|x| matches!(x, Seen::Result(_, Some(_)))));
        assert!(applied(e.chart(), ShipId(2)).iter().all(|a| *a == Action::Hold));
        // The flooder's fake Declares (wrong rounds, fake tokens) never count.
        assert!(applied(e.chart(), ShipId(3)).iter().all(|a| *a == Action::Hold));
        assert!(e.chart().declared.is_none());
        // Every Ship, even the panicked and the deaf one, has one action per round.
        for s in ShipId::ALL {
            assert_eq!(applied(e.chart(), s).len(), 30, "{mode:?}, ship {}", s.0);
        }
    }
}

/// A Ship that guesses tokens is told `RoundError` every round and holds;
/// a Ship that vanished before the game holds every round.
#[test]
fn guessed_tokens_are_rejected_and_vanished_ships_hold() {
    for mode in MODES {
        let (tx, rx) = unbounded();
        let ships: Vec<ShipMain<DefaultMap>> = vec![
            forger(tx.clone()),
            vanished(),
            holder(tx.clone()),
            holder(tx.clone()),
            holder(tx.clone()),
            holder(tx.clone()),
        ];
        let e = play::<FakeChart>(11, &params(5, 50), mode, ships, None).unwrap();
        assert_eq!(e.record().rounds.len(), 5);
        assert!(applied(e.chart(), ShipId(0)).iter().all(|a| *a == Action::Hold));
        assert!(applied(e.chart(), ShipId(1)).iter().all(|a| *a == Action::Hold));
        assert_eq!(
            applied(e.chart(), ShipId(1)).len(),
            5,
            "{mode:?}: the vanished Ship still holds"
        );
        assert!(e.chart().declared.is_none(), "{mode:?}: a forged Declare never wins");
        let m = seen(tx, &rx);
        let stale = m[&ShipId(0)]
            .iter()
            .filter(|x| matches!(x, Seen::Result(_, Some(Rejection::RoundError))))
            .count();
        assert_eq!(stale, 5, "{mode:?}: one RoundResult with RoundError per round");
    }
}

/// A Ship whose thread panics in round 1 holds for the rest of the game,
/// and the others still get their single `GameOver`.
#[test]
fn a_ship_that_panics_holds_every_round() {
    for mode in MODES {
        let (tx, rx) = unbounded();
        let mut ships: Vec<ShipMain<DefaultMap>> = vec![holder(tx.clone()), panicker()];
        for _ in 2..6 {
            ships.push(holder(tx.clone()));
        }
        let e = play::<FakeChart>(5, &params(10, 30), mode, ships, None).unwrap();
        assert_eq!(e.record().rounds.len(), 10, "{mode:?}: the game reaches the round cap");
        assert_eq!(
            applied(e.chart(), ShipId(1)),
            vec![Action::Hold; 10],
            "{mode:?}: the panicked Ship holds every round"
        );
        let m = seen(tx, &rx);
        for s in [0, 2, 3, 4, 5].map(ShipId) {
            assert_eq!(overs(&m[&s]), vec![EndReason::RoundCap], "{mode:?}, ship {}", s.0);
        }
    }
}

/// Edge case: every Ship panics. Nobody is left to answer, yet the game
/// still runs to the round cap and every action is `Hold`.
#[test]
fn six_panicking_ships_still_reach_the_round_cap() {
    for mode in MODES {
        let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| panicker()).collect();
        let start = Instant::now();
        let e = play::<FakeChart>(8, &params(6, 20), mode, ships, None).unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{mode:?}: took {:?}",
            start.elapsed()
        );
        assert_eq!(e.record().rounds.len(), 6, "{mode:?}");
        assert_eq!(e.chart().log.len(), 6 * 6, "{mode:?}: one action per Ship per round");
        assert!(e.chart().log.iter().all(|l| l.2 == Action::Hold), "{mode:?}");
    }
}

/// Edge case: all six Ships vanish before the game starts. Their channels
/// are closed from the first message, so no round waits for a deadline.
#[test]
fn six_vanished_ships_do_not_wait_for_deadlines() {
    for mode in MODES {
        let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| vanished()).collect();
        let start = Instant::now();
        // Deadline of 1 s: if the transport waited for a dead Ship even once
        // per round, the 5 rounds would take at least 5 s.
        let e = play::<FakeChart>(9, &params(5, 1_000), mode, ships, None).unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "{mode:?}: took {:?}",
            start.elapsed()
        );
        assert_eq!(e.record().rounds.len(), 5, "{mode:?}");
        assert!(e.chart().log.iter().all(|l| l.2 == Action::Hold), "{mode:?}");
    }
}

/// Fewer than six Ships: the missing ones hold every round (doc of `play`).
#[test]
fn missing_ships_hold_every_round() {
    let (tx, rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = vec![holder(tx.clone()), holder(tx.clone())];
    let e = play::<FakeChart>(4, &params(3, 20), TurnMode::Simultaneous, ships, None).unwrap();
    assert_eq!(e.record().rounds.len(), 3);
    for s in ShipId::ALL {
        assert_eq!(applied(e.chart(), s), vec![Action::Hold; 3], "ship {}", s.0);
    }
    let m = seen(tx, &rx);
    assert_eq!(m.len(), 2, "only the two Ships given were started");
}

/// `GameOver` comes exactly once, last, to every Ship, both after a correct
/// declaration and at the round cap, in both modes.
#[test]
fn game_over_is_sent_exactly_once_to_every_ship() {
    // Ship 0 declares in round 2 (the fake Treasure is at its start), or nobody does.
    for (declares, reason, rounds) in [(true, EndReason::Declared, 2u32), (false, EndReason::RoundCap, 5)] {
        for mode in MODES {
            let (tx, rx) = unbounded();
            let first = scripted(tx.clone(), Duration::ZERO, move |_, r| {
                Some((
                    r,
                    if declares && r == 2 {
                        Action::Declare
                    } else {
                        Action::Hold
                    },
                ))
            });
            let mut ships: Vec<ShipMain<DefaultMap>> = vec![first];
            for _ in 1..6 {
                ships.push(holder(tx.clone()));
            }
            let e = play::<FakeChart>(6, &params(5, 30), mode, ships, None).unwrap();
            // The declaration ends the game in round 2, not at the cap.
            assert_eq!(e.record().rounds.len(), rounds as usize, "{mode:?}");
            let m = seen(tx, &rx);
            for s in ShipId::ALL {
                let v = &m[&s];
                assert_eq!(overs(v), vec![reason], "{mode:?}, ship {}", s.0);
                assert_eq!(
                    v.last(),
                    Some(&Seen::Over(rounds, reason)),
                    "{mode:?}, ship {}: GameOver is the last message and names the last round",
                    s.0
                );
                assert!(!v.contains(&Seen::AfterOver), "nothing after GameOver");
            }
        }
    }
}
