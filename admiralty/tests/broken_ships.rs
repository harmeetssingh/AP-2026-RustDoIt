//! Ships that misbehave, with real threads and the channels: a Ship that
//! never answers, panics, floods, guesses tokens or vanishes counts as `Hold`,
//! the game still ends on time, and every Ship gets `GameOver` exactly once.

#![allow(clippy::too_many_lines)]

mod fake;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use admiralty::protocol::{Action, EndReason, Rejection, TurnMode};
use admiralty::{ShipMain, play};
use common::geometry::DefaultMap;
use common::shared::ShipId;
use crossbeam_channel::{Receiver, unbounded};
use fake::{
    FakeChart, Seen, deaf, flooder, forger, holder, panicker, params, quitter, scripted, silent, vanished, wrong_round,
};

type Seen6 = BTreeMap<ShipId, Vec<Seen>>;

/// Waits a moment for the Ship threads to report, then groups what each saw.
fn seen(log: &Receiver<(ShipId, Seen)>) -> Seen6 {
    std::thread::sleep(Duration::from_millis(100));
    let mut m: Seen6 = BTreeMap::new();
    while let Ok((s, x)) = log.try_recv() {
        m.entry(s).or_default().push(x);
    }
    m
}

/// The `GameOver` reasons a Ship received.
fn overs(v: &[Seen]) -> Vec<EndReason> {
    v.iter()
        .filter_map(|x| if let Seen::Over(_, r) = x { Some(*r) } else { None })
        .collect()
}

/// Every action applied for `ship`.
fn applied(chart: &FakeChart, ship: ShipId) -> Vec<Action> {
    chart.log.iter().filter(|l| l.1 == ship).map(|l| l.2).collect()
}

#[test]
fn silent_ships_hold_and_the_game_ends_on_time() {
    let (tx, rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| silent(tx.clone())).collect();
    let start = Instant::now();
    let e = play::<FakeChart>(1, &params(10, 20), TurnMode::Simultaneous, ships, None).unwrap();
    assert!(start.elapsed() < Duration::from_secs(3), "took {:?}", start.elapsed());
    assert_eq!(e.record().rounds.len(), 10);
    assert!(e.chart().log.iter().all(|l| l.2 == Action::Hold));
    let m = seen(&rx);
    for s in ShipId::ALL {
        let v = &m[&s];
        assert_eq!(v[0], Seen::Welcome, "Welcome comes first");
        assert_eq!(v.iter().filter(|x| **x == Seen::Open(1)).count(), 1);
        assert_eq!(overs(v), vec![EndReason::RoundCap]);
        assert!(matches!(v.last(), Some(Seen::Over(..))), "GameOver is the last message");
        assert!(!v.contains(&Seen::AfterOver));
    }
}

#[test]
fn hostile_and_broken_ships_cannot_stop_the_game() {
    for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
        let (tx, rx) = unbounded();
        let ships: Vec<ShipMain<DefaultMap>> = vec![
            holder(tx.clone()),
            panicker(),
            wrong_round(tx.clone()),
            flooder(),
            quitter(tx.clone()),
            deaf(2_000),
        ];
        let start = Instant::now();
        let e = play::<FakeChart>(3, &params(30, 15), mode, ships, None).unwrap();
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "{mode:?}: took {:?}",
            start.elapsed()
        );
        assert_eq!(e.record().rounds.len(), 30, "{mode:?}");
        let m = seen(&rx);
        for s in [0, 2, 4].map(ShipId) {
            assert_eq!(overs(&m[&s]), vec![EndReason::RoundCap], "{mode:?}, ship {}", s.0);
            assert!(!m[&s].contains(&Seen::AfterOver));
        }
        // Wrong rounds are discarded without an answer (Protocol §7.3) and played as Hold.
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

#[test]
fn guessed_tokens_are_rejected_and_vanished_ships_hold() {
    for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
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
        let m = seen(&rx);
        let stale = m[&ShipId(0)]
            .iter()
            .filter(|x| matches!(x, Seen::Result(_, Some(Rejection::RoundError))))
            .count();
        assert_eq!(stale, 5, "{mode:?}: one RoundResult with RoundError per round");
    }
}

#[test]
fn a_ship_that_panics_holds_every_round() {
    for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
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
        let m = seen(&rx);
        for s in [0, 2, 3, 4, 5].map(ShipId) {
            assert_eq!(overs(&m[&s]), vec![EndReason::RoundCap], "{mode:?}, ship {}", s.0);
        }
    }
}

#[test]
fn game_over_is_sent_exactly_once_to_every_ship() {
    // Ship 0 declares in round 2 (the fake Treasure is at its start), or nobody does.
    for (declares, reason) in [(true, EndReason::Declared), (false, EndReason::RoundCap)] {
        for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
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
            play::<FakeChart>(6, &params(5, 30), mode, ships, None).unwrap();
            let m = seen(&rx);
            for s in ShipId::ALL {
                let v = &m[&s];
                assert_eq!(overs(v), vec![reason], "{mode:?}, ship {}", s.0);
                assert!(matches!(v.last(), Some(Seen::Over(..))), "GameOver is the last message");
                assert!(!v.contains(&Seen::AfterOver), "nothing after GameOver");
            }
        }
    }
}
