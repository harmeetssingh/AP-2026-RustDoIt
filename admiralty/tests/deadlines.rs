//! Deadlines and turn modes, with real threads and channels: a Simultaneous
//! round lasts one deadline, late answers are `Hold`, Sequential opens one Ship
//! at a time in the round's order and gives each its own deadline, and 200
//! rounds in both modes replay exactly.

#![allow(clippy::too_many_lines)]

mod fake;

use std::time::{Duration, Instant};

use admiralty::conflict_order::{base_order, round_order};
use admiralty::protocol::{Action, TurnMode};
use admiralty::record::replay;
use admiralty::{ShipMain, play};
use common::geometry::DefaultMap;
use common::shared::ShipId;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use fake::{FakeChart, Seen, holder, params, scripted, silent};

/// Everything the Ships reported, in arrival order, once every Ship thread is gone.
///
/// The test gives its own `Sender` back (`tx`), so the channel disconnects
/// exactly when the last Ship has returned: no fixed sleep, no race with a
/// late report. The 5 s timeout only stops a Ship that never returns.
fn seen(tx: Sender<(ShipId, Seen)>, log: &Receiver<(ShipId, Seen)>) -> Vec<(ShipId, Seen)> {
    drop(tx);
    let mut all = Vec::new();
    loop {
        match log.recv_timeout(Duration::from_secs(5)) {
            Ok(x) => all.push(x),
            Err(RecvTimeoutError::Disconnected) => return all,
            Err(RecvTimeoutError::Timeout) => panic!("a scripted Ship did not return after the game"),
        }
    }
}

/// How long a game of `rounds` rounds takes in `mode`, with six Ships that
/// answer `Hold` after `delay` (`None`: never answer) and a `deadline_ms` deadline.
fn timed(mode: TurnMode, rounds: u32, deadline_ms: u32, delay: Option<Duration>) -> Duration {
    let (tx, _rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = (0..6)
        .map(|_| match delay {
            Some(d) => scripted(tx.clone(), d, |_, r| Some((r, Action::Hold))),
            None => silent(tx.clone()),
        })
        .collect();
    let start = Instant::now();
    let e = play::<FakeChart>(6, &params(rounds, deadline_ms), mode, ships, None).unwrap();
    assert_eq!(e.record().rounds.len(), rounds as usize);
    start.elapsed()
}

#[test]
fn a_simultaneous_round_lasts_one_deadline_not_six() {
    let (tx, _rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| silent(tx.clone())).collect();
    let start = Instant::now();
    play::<FakeChart>(2, &params(3, 150), TurnMode::Simultaneous, ships, None).unwrap();
    let took = start.elapsed();
    // 3 rounds × 150 ms; six deadlines per round would be 2.7 s.
    assert!(took >= Duration::from_millis(450), "rounds ended early: {took:?}");
    assert!(took < Duration::from_millis(1500), "waited once per Ship: {took:?}");
}

#[test]
fn deadline_takes_on_time_answers_and_holds_late_ones() {
    let (tx, _rx) = unbounded();
    let late = scripted(tx.clone(), Duration::from_millis(400), |_, r| {
        Some((r, Action::Declare))
    });
    let quick = scripted(tx.clone(), Duration::from_millis(5), |_, r| Some((r, Action::Declare)));
    let mut ships: Vec<ShipMain<DefaultMap>> = vec![late, quick];
    for _ in 2..6 {
        ships.push(holder(tx.clone()));
    }
    let e = play::<FakeChart>(4, &params(2, 100), TurnMode::Simultaneous, ships, None).unwrap();
    let r1: Vec<_> = e.chart().log.iter().filter(|l| l.0 == 1).collect();
    assert!(
        r1.iter().any(|l| l.1 == ShipId(1) && l.2 == Action::Declare),
        "on-time answer applied"
    );
    assert!(
        r1.iter().any(|l| l.1 == ShipId(0) && l.2 == Action::Hold),
        "late answer is Hold"
    );
}

#[test]
fn two_hundred_rounds_both_modes_and_identical_replay() {
    for mode in [TurnMode::Simultaneous, TurnMode::Sequential] {
        let (tx, _rx) = unbounded();
        let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| holder(tx.clone())).collect();
        let start = Instant::now();
        let e = play::<FakeChart>(99, &params(200, 200), mode, ships, None).unwrap();
        assert!(start.elapsed() < Duration::from_secs(20));
        assert_eq!(e.record().rounds.len(), 200);
        assert!(e.record().rounds.iter().all(|r| r.mode == mode));
        let again = replay::<FakeChart>(e.record()).unwrap();
        assert_eq!(&again[..], e.history());
        // Application order is the conflict order in every round.
        for r in &e.record().rounds {
            let got: Vec<ShipId> = r.applied.iter().map(|a| a.ship).collect();
            let want: Vec<ShipId> = round_order(base_order(99), r.round, |_| true).map(ShipId).collect();
            assert_eq!(got, want, "round {}", r.round);
        }
    }
}

#[test]
fn sequential_opens_one_ship_at_a_time_in_order() {
    let (tx, rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| holder(tx.clone())).collect();
    play::<FakeChart>(5, &params(1, 200), TurnMode::Sequential, ships, None).unwrap();
    // In Sequential a Ship is opened only after the one before has answered,
    // so the order of the reports is the order of the openings.
    let opens: Vec<ShipId> = seen(tx, &rx)
        .into_iter()
        .filter(|(_, x)| *x == Seen::Open(1))
        .map(|(s, _)| s)
        .collect();
    let want: Vec<ShipId> = round_order(base_order(5), 1, |_| true).map(ShipId).collect();
    assert_eq!(opens, want);
}

#[test]
fn sequential_waits_for_each_ship_in_turn() {
    // Six Ships that answer after 30 ms. Simultaneous: the six wait together,
    // about 30 ms a round. Sequential: one after the other, at least 180 ms.
    // The order of the `RoundOpen`s alone cannot tell the modes apart.
    let delay = Some(Duration::from_millis(30));
    let simultaneous = timed(TurnMode::Simultaneous, 3, 1_000, delay);
    let sequential = timed(TurnMode::Sequential, 3, 1_000, delay);
    assert!(
        sequential >= Duration::from_millis(540),
        "Sequential too fast: {sequential:?}"
    );
    assert!(
        simultaneous < Duration::from_millis(450),
        "Simultaneous waited per Ship: {simultaneous:?}"
    );
}

#[test]
fn sequential_gives_every_ship_its_own_deadline() {
    // Six silent Ships, 50 ms deadline, 2 rounds: 6 deadlines a round in
    // Sequential (at least 600 ms), one in Simultaneous (about 100 ms).
    let sequential = timed(TurnMode::Sequential, 2, 50, None);
    let simultaneous = timed(TurnMode::Simultaneous, 2, 50, None);
    assert!(
        sequential >= Duration::from_millis(600),
        "a Ship lost its deadline: {sequential:?}"
    );
    assert!(
        sequential < Duration::from_secs(3),
        "waited more than one deadline per Ship: {sequential:?}"
    );
    assert!(
        simultaneous >= Duration::from_millis(100),
        "rounds ended early: {simultaneous:?}"
    );
    assert!(
        simultaneous < Duration::from_millis(500),
        "waited once per Ship: {simultaneous:?}"
    );
}
