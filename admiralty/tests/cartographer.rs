//! The Cartographer's commands through its channel manager: pause, dump,
//! step, change of mode and deadline, disconnection; a Cartographer that
//! leaves or never reads cannot stop or slow the game.

#![allow(clippy::too_many_lines)]

mod fake;

use std::time::{Duration, Instant};

use admiralty::protocol::{AdmiraltyToCartographer, CartographerToAdmiralty, TurnMode};
use admiralty::{CHANNEL_CAPACITY, ShipMain, channels, play, play_on};
use common::geometry::DefaultMap;
use common::messages::harness_prelude::{CartographerChannelManager, CartographerMessageManager, CommsOutcome};
use common::shared::ShipId;
use crossbeam_channel::{Receiver, unbounded};
use fake::{FakeChart, Seen, holder, params, silent, spectator_positions};

/// Spawns the six Ships on their WG managers and returns the Admiralty's
/// endpoints and the Cartographer's WG manager, for `play_on`.
fn start_ships(
    ships: Vec<ShipMain<DefaultMap>>,
) -> (
    common::messages::channels::channel_generation::AdmiraltyEndpoints<DefaultMap>,
    CartographerChannelManager,
) {
    let (admiralty, mut managers, cartographer) = channels::<DefaultMap>(CHANNEL_CAPACITY);
    for (ship, main) in ShipId::ALL.into_iter().zip(ships) {
        let manager = managers.remove(&ship).unwrap();
        std::thread::spawn(move || main(manager));
    }
    (admiralty, cartographer)
}

fn send(cart: &CartographerChannelManager, cmd: CartographerToAdmiralty) {
    assert!(matches!(cart.send_to_admiralty(cmd), CommsOutcome::Success(None)));
}

/// The next `State`, waiting at most `wait`.
fn state_within(cart: &CartographerChannelManager, wait: Duration) -> Option<AdmiraltyToCartographer> {
    let t = Instant::now();
    loop {
        if let CommsOutcome::Success(Some(s)) = cart.try_receive_from_admiralty() {
            return Some(s);
        }
        if t.elapsed() >= wait {
            return None;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The rounds opened to any Ship since the last call, from the Ships' own log.
///
/// "No `State` arrived" cannot show a pause: with a silent Ship and a 5 s
/// deadline no `State` would arrive in a few hundred ms anyway. A `RoundOpen`
/// is sent at the start of a round, so no `Open` means no round started.
fn opened(log: &Receiver<(ShipId, Seen)>) -> Vec<u32> {
    std::iter::from_fn(|| log.try_recv().ok())
        .filter_map(|(_, x)| if let Seen::Open(r) = x { Some(r) } else { None })
        .collect()
}

/// Sends `ExpireTurn` for Ship 0 every 20 ms until a `State` arrives (at most 3 s).
fn expire_until_state(cart: &CartographerChannelManager) -> Option<AdmiraltyToCartographer> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(3) {
        let _ = cart.send_to_admiralty(CartographerToAdmiralty::ExpireTurn { ship: ShipId(0) });
        if let Some(s) = state_within(cart, Duration::from_millis(20)) {
            return Some(s);
        }
    }
    None
}

#[test]
fn cartographer_pause_dump_step_mode_expire_and_disconnect() {
    let (tx, rx) = unbounded();
    // Ship 0 never answers and the deadline is 5 s: only ExpireTurn keeps rounds short.
    let mut ships: Vec<ShipMain<DefaultMap>> = vec![silent(tx.clone())];
    for _ in 1..6 {
        ships.push(holder(tx.clone()));
    }
    let (admiralty, cart) = start_ships(ships);
    // Paused before the first round: nothing is played.
    send(&cart, CartographerToAdmiralty::Pause);
    let game = std::thread::spawn(move || {
        play_on::<FakeChart>(8, &params(6, 5_000), TurnMode::Simultaneous, admiralty).unwrap()
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(state_within(&cart, Duration::ZERO).is_none(), "paused before round 1");
    assert_eq!(opened(&rx), Vec::<u32>::new(), "paused: no Ship was opened for round 1");
    // Dump answers while paused.
    send(&cart, CartographerToAdmiralty::Dump);
    let Some(AdmiraltyToCartographer::State { round, state, .. }) = state_within(&cart, Duration::from_secs(1)) else {
        panic!("no answer to Dump")
    };
    assert_eq!((round, spectator_positions(&state).len()), (1, 6));
    // Step: exactly one round, ended early by ExpireTurn, then paused again.
    send(&cart, CartographerToAdmiralty::Step);
    let Some(AdmiraltyToCartographer::State { round, mode, .. }) = expire_until_state(&cart) else {
        panic!("Step did not play round 1")
    };
    assert_eq!((round, mode), (1, TurnMode::Simultaneous));
    std::thread::sleep(Duration::from_millis(300));
    assert!(state_within(&cart, Duration::ZERO).is_none(), "paused again after Step");
    let after_step = opened(&rx);
    assert!(after_step.contains(&1), "Step opened round 1: {after_step:?}");
    assert!(
        !after_step.contains(&2),
        "paused again: round 2 did not start: {after_step:?}"
    );
    // SetMode + Step: the next round is Sequential.
    send(
        &cart,
        CartographerToAdmiralty::SetMode {
            mode: TurnMode::Sequential,
        },
    );
    send(&cart, CartographerToAdmiralty::Step);
    let Some(AdmiraltyToCartographer::State { round, mode, .. }) = expire_until_state(&cart) else {
        panic!("Step did not play round 2")
    };
    assert_eq!((round, mode), (2, TurnMode::Sequential));
    // Shorter deadline, resume, then the Cartographer goes away: the game still ends.
    send(&cart, CartographerToAdmiralty::SetDeadline { deadline_ms: 10 });
    send(&cart, CartographerToAdmiralty::Resume);
    drop(cart);
    let start = Instant::now();
    let e = game.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(3), "new deadline not used");
    assert_eq!(e.record().rounds.len(), 6);
    let modes: Vec<TurnMode> = e.record().rounds.iter().map(|r| r.mode).collect();
    assert_eq!(modes[0], TurnMode::Simultaneous);
    assert!(modes[1..].iter().all(|m| *m == TurnMode::Sequential));
}

#[test]
fn a_cartographer_that_leaves_while_paused_does_not_stop_the_game() {
    let (tx, _rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| holder(tx.clone())).collect();
    let (admiralty, cart) = start_ships(ships);
    send(&cart, CartographerToAdmiralty::Pause);
    let game =
        std::thread::spawn(move || play_on::<FakeChart>(12, &params(4, 50), TurnMode::Sequential, admiralty).unwrap());
    std::thread::sleep(Duration::from_millis(100));
    drop(cart);
    let e = game.join().unwrap();
    assert_eq!(e.record().rounds.len(), 4);
}

#[test]
fn a_cartographer_that_never_reads_does_not_slow_the_game() {
    let (tx, _rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| holder(tx.clone())).collect();
    // 40 rounds, one State each: far more than the channel holds.
    let (admiralty, _cart) = start_ships(ships);
    let start = Instant::now();
    let e = play_on::<FakeChart>(13, &params(40, 100), TurnMode::Simultaneous, admiralty).unwrap();
    assert!(start.elapsed() < Duration::from_secs(5), "took {:?}", start.elapsed());
    assert_eq!(e.record().rounds.len(), 40);
}

#[test]
fn play_spawns_the_cartographer_on_its_wg_manager() {
    let (tx, _rx) = unbounded();
    let ships: Vec<ShipMain<DefaultMap>> = (0..6).map(|_| holder(tx.clone())).collect();
    let (got_tx, got_rx) = unbounded();
    let cartographer: admiralty::CartographerMain = Box::new(move |cart| {
        let mut rounds = Vec::new();
        while let CommsOutcome::Success(Some(AdmiraltyToCartographer::State { round, .. })) =
            cart.wait_receive_from_admiralty()
        {
            rounds.push(round);
        }
        let _ = got_tx.send(rounds);
    });
    let e = play::<FakeChart>(14, &params(5, 50), TurnMode::Simultaneous, ships, Some(cartographer)).unwrap();
    assert_eq!(e.record().rounds.len(), 5);
    let rounds = got_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(
        rounds,
        vec![1, 2, 3, 4, 5],
        "one State per round, then the channel closes"
    );
}
