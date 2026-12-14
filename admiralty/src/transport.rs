//! The channels are the WG ones: [`run`] takes the Admiralty's
//! [`AdmiraltyEndpoints`] from the `ChannelGenerator`, so the Ships and the
//! Cartographer use the WG `ShipChannelManager` and `CartographerChannelManager`.
//! The Admiralty reads the endpoints directly (their fields are public) instead
//! of going through `AdmiraltyChannelManager`, because that manager waits for one
//! Ship at a time and cannot wait on the Cartographer at the same moment.
//!
//! Every rule goes through [`Engine`]; this module only moves messages
//! and measures time. Its promises:
//! - it never panics and never blocks on a Ship: every receive has a deadline,
//!   every send to a Ship is `try_send`;
//! - one `Select` waits on every Ship still expected *and* on the Cartographer,
//!   so a round lasts at most one deadline however many Ships are slow *or
//!   flood their channel*, and the Cartographer's commands are read while
//!   submissions are being collected;
//! - every loop that reads a Ship's channel without waiting reads at most what
//!   was already there when it started, so a Ship that keeps writing cannot
//!   keep the Admiralty busy for ever;
//! - a submission already waiting when the deadline expires still counts :
//!   after the timeout every expected Ship is read once more without waiting;
//! - a Ship whose channel disconnects (its thread ended or panicked) holds for
//!   the rest of the game and is never waited for again;
//! - a message to a Ship whose channel is full is dropped, except
//!   `GameOver`, which is retried for one deadline: a Ship that never learns
//!   the game is over could wait for ever;
//! - the Cartographer is optional: absent or disconnected, the game goes on.

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::BuildHasher;
use std::time::{Duration, Instant};

use common::messages::channels::channel_generation::AdmiraltyEndpoints;
use common::messages::channels::channel_types::{AdmiraltyToCartographerChannel, AdmiraltyToShipChannel};
use common::shared::{Round, ShipId};
use crossbeam_channel::{Receiver, Select, TryRecvError, TrySendError};
use logging::Fields;

use crate::engine::{Engine, Outgoing, ctx};
use crate::protocol::{
    AdmiraltyToShip, CartographerToAdmiralty, Chart, ShipToAdmiralty, ToShip, TurnMode, command_name,
};

/*Token nonces. `RandomState` draws its keys from the operating system once per
process; hashing a counter with them gives numbers a Ship cannot predict.
This is not game randomness: tokens never change the rules, so they need not
be reproducible (the replay does not use them).*/
struct Mint {
    keys: RandomState,
    counter: u64,
}

impl Mint {
    fn new() -> Self {
        Self {
            keys: RandomState::new(),
            counter: 0,
        }
    }

    fn next(&mut self) -> u64 {
        self.counter = self.counter.wrapping_add(1);
        self.keys.hash_one(self.counter)
    }
}

/*What the Cartographer controls. `step` means "play one round, then pause";
`next_mode` takes effect at the start of the next round.*/
struct Control {
    paused: bool,
    step: bool,
    deadline_ms: u32,
    next_mode: Option<TurnMode>,
}

/*Everything `run` carries around, so the helpers take one argument instead of six.
`dead`: Ships whose channel disconnected; they are never written to or waited for again.*/
struct Wires<C: Chart> {
    links: BTreeMap<ShipId, AdmiraltyToShipChannel<C::Map>>,
    cart: Option<AdmiraltyToCartographerChannel>,
    dead: BTreeSet<ShipId>,
    control: Control,
}

// What one `select` produced, taken out so the `Select` borrows end before acting.
// (Not called `Event`, which is the WG game event.)
enum Ready {
    Command(Option<CartographerToAdmiralty>),
    Ship(ShipId, Option<ShipToAdmiralty>),
}

/*The main loop. Each round: read pending commands, wait while paused, apply a
mode change, then `begin_round` => `open_for` => `submit` => `finish_round`. Simultaneous opens every Ship and collects until one deadline,
then submits in conflict order; Sequential opens, collects and submits one
Ship at a time, in the same order.*/
/// Runs a whole game and returns the finished engine (record, history, Chart).
///
/// `endpoints` are the Admiralty's side of the channels. A Ship without an
/// endpoint, or whose other end was dropped, holds every round; a dropped
/// Cartographer endpoint means the game runs without one.
/// Never panics on anything a Ship or the Cartographer sends, and returns once
/// the Chart reports an outcome or the round cap is reached. While the
/// Cartographer keeps the game paused, it waits for its next command.
pub fn run<C: Chart>(mut engine: Engine<C>, endpoints: AdmiraltyEndpoints<C::Map>) -> Engine<C> {
    let mut w = Wires {
        links: endpoints.ships,
        cart: Some(endpoints.cartographer),
        dead: BTreeSet::new(),
        control: Control {
            paused: false,
            step: false,
            deadline_ms: engine.chart().params().round_deadline_ms,
            next_mode: None,
        },
    };
    let mut mint = Mint::new();

    for (ship, msg) in engine.welcomes() {
        send_ship(&mut w, ship, msg);
    }

    while !engine.is_over() {
        poll_commands(&mut engine, &mut w);
        wait_while_paused(&mut engine, &mut w);
        if let Some(mode) = w.control.next_mode.take() {
            engine.set_mode(mode);
        }
        let order = engine.begin_round();
        let Some(round) = engine.round() else { break };
        // Old submissions (earlier rounds, duplicates) are thrown away unread
        // (Protocol, "Deadlines"). Bounded by what is queued now: a Ship that
        // keeps writing must not keep this loop running.
        for link in w.links.values() {
            drain(&link.rx);
        }
        let deadline_ms = w.control.deadline_ms;
        match engine.mode() {
            TurnMode::Simultaneous => {
                let mut expected = BTreeSet::new();
                for &ship in &order {
                    if let Some(msg) = engine.open_for(ship, deadline_ms, mint.next())
                        && send_ship(&mut w, ship, msg)
                    {
                        expected.insert(ship);
                    }
                }
                let mut got = collect(&mut engine, &mut w, expected, round, deadline_ms);
                for &ship in &order {
                    let out = engine.submit(ship, got.remove(&ship));
                    deliver(&mut w, out);
                }
            }
            TurnMode::Sequential => {
                for &ship in &order {
                    // `None`: sunk earlier this round, or the game is already over.
                    let Some(msg) = engine.open_for(ship, deadline_ms, mint.next()) else {
                        continue;
                    };
                    let mut got = BTreeMap::new();
                    if send_ship(&mut w, ship, msg) {
                        got = collect(&mut engine, &mut w, BTreeSet::from([ship]), round, deadline_ms);
                    }
                    let out = engine.submit(ship, got.remove(&ship));
                    deliver(&mut w, out);
                }
            }
        }
        let out = engine.finish_round();
        deliver(&mut w, out);
        if w.control.step {
            w.control.step = false;
            w.control.paused = true;
        }
    }
    logging::info(
        ctx(None, None),
        Fields::default(),
        format_args!("game finished after {} rounds", engine.record().rounds.len()),
    );
    engine
}

/*Reads the commands already waiting, without blocking. Without this a Pause
sent between two rounds would only be seen while the next round collects.*/
fn poll_commands<C: Chart>(engine: &mut Engine<C>, w: &mut Wires<C>) {
    loop {
        let Some(link) = w.cart.as_ref() else { return };
        match link.rx.try_recv() {
            Ok(cmd) => command(engine, w, &cmd, None),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                logging::warn(
                    ctx(None, None),
                    Fields::default(),
                    "cartographer disconnected: the game goes on",
                );
                w.cart = None;
                return;
            }
        }
    }
}

/*While paused, the only thing to wait for is the Cartographer. If it goes
away, nobody can resume the game, so it resumes by itself.*/
fn wait_while_paused<C: Chart>(engine: &mut Engine<C>, w: &mut Wires<C>) {
    while w.control.paused {
        let Some(link) = w.cart.as_ref() else {
            w.control.paused = false;
            return;
        };
        if let Ok(cmd) = link.rx.recv() {
            command(engine, w, &cmd, None);
        } else {
            logging::warn(
                ctx(None, None),
                Fields::default(),
                "cartographer disconnected while paused: resuming",
            );
            w.cart = None;
            w.control.paused = false;
        }
    }
}
/*Applies one Cartographer command. `expected` is the set of Ships being
waited for, when a round is collecting: `ExpireTurn` removes a Ship from it,
so that Ship holds (the engine counts it as a missed deadline). `Dump`
answers at once with `try_send`, never blocking. The command is logged by
name only: `SetMode` must not reveal the mode.*/
fn command<C: Chart>(
    engine: &mut Engine<C>,
    w: &mut Wires<C>,
    cmd: &CartographerToAdmiralty,
    expected: Option<&mut BTreeSet<ShipId>>,
) {
    logging::info(
        ctx(engine.round(), None),
        Fields::default(),
        format_args!("cartographer command {}", command_name(cmd)),
    );
    let control = &mut w.control;
    match cmd {
        CartographerToAdmiralty::Pause => control.paused = true,
        CartographerToAdmiralty::Resume => {
            control.paused = false;
            control.step = false;
        }
        CartographerToAdmiralty::Step => {
            control.paused = false;
            control.step = true;
        }
        CartographerToAdmiralty::SetMode { mode } => control.next_mode = Some(*mode),
        CartographerToAdmiralty::SetDeadline { deadline_ms } => control.deadline_ms = *deadline_ms,
        CartographerToAdmiralty::ExpireTurn { ship } => {
            if let Some(e) = expected {
                e.remove(ship);
            }
        }
        CartographerToAdmiralty::Dump => {
            if let Some(link) = w.cart.as_ref()
                && link.tx.try_send(engine.dump()).is_err()
            {
                logging::warn(
                    ctx(engine.round(), None),
                    Fields::default(),
                    "dump dropped: cartographer channel full or closed",
                );
            }
        }
    }
}

/*Throws away what is queued in `rx` now, and nothing that arrives meanwhile.*/
fn drain(rx: &Receiver<ShipToAdmiralty>) {
    for _ in 0..rx.len() {
        if rx.try_recv().is_err() {
            break;
        }
    }
}

/*Waits for one submission from each expected Ship, until the deadline. One
`Select` covers the expected Ships and the Cartographer. At the deadline,
whatever is already in the channels still counts. The result is a
map, so the caller submits in conflict order, not in arrival order.

The deadline is checked at the top of every iteration, not only by
`select_deadline`: crossbeam returns a ready operation even when the deadline
has passed, so a Ship that keeps sending submissions for the wrong round would
otherwise keep this loop alive past the deadline, for ever (Protocol,
"Hostile input": a bad behaviour must never stop the game).*/
fn collect<C: Chart>(
    engine: &mut Engine<C>,
    w: &mut Wires<C>,
    mut expected: BTreeSet<ShipId>,
    round: Round,
    deadline_ms: u32,
) -> BTreeMap<ShipId, ShipToAdmiralty> {
    let deadline = Instant::now() + Duration::from_millis(u64::from(deadline_ms));
    let mut got = BTreeMap::new();
    expected.retain(|s| !w.dead.contains(s) && w.links.contains_key(s));
    while !expected.is_empty() {
        if Instant::now() >= deadline {
            sweep(w, &expected, round, &mut got);
            break;
        }
        let ships: Vec<ShipId> = expected.iter().copied().collect();
        let mut sel = Select::new();
        for s in &ships {
            if let Some(l) = w.links.get(s) {
                sel.recv(&l.rx);
            }
        }
        let cart_index = w.cart.as_ref().map(|c| sel.recv(&c.rx));
        let Ok(op) = sel.select_deadline(deadline) else {
            drop(sel);
            sweep(w, &expected, round, &mut got);
            break;
        };
        let index = op.index();
        let event = if Some(index) == cart_index {
            match w.cart.as_ref() {
                Some(c) => Ready::Command(op.recv(&c.rx).ok()),
                None => break,
            }
        } else {
            let Some(&ship) = ships.get(index) else { break };
            let Some(l) = w.links.get(&ship) else { break };
            Ready::Ship(ship, op.recv(&l.rx).ok())
        };
        drop(sel);
        match event {
            Ready::Command(Some(cmd)) => command(engine, w, &cmd, Some(&mut expected)),
            Ready::Command(None) => {
                logging::warn(
                    ctx(Some(round), None),
                    Fields::default(),
                    "cartographer disconnected: the game goes on",
                );
                w.cart = None;
            }
            Ready::Ship(ship, Some(msg)) => {
                if accept(ship, msg, round, &mut got) {
                    expected.remove(&ship);
                }
            }
            Ready::Ship(ship, None) => {
                logging::warn(
                    ctx(Some(round), Some(ship)),
                    Fields::default(),
                    "disconnected, it holds from now on",
                );
                w.dead.insert(ship);
                expected.remove(&ship);
            }
        }
    }
    got
}

/*At the deadline: a submission already waiting still counts. Reads each
expected Ship's queue once, at most as many messages as are there now.*/
fn sweep<C: Chart>(
    w: &Wires<C>,
    expected: &BTreeSet<ShipId>,
    round: Round,
    got: &mut BTreeMap<ShipId, ShipToAdmiralty>,
) {
    for &s in expected {
        let Some(l) = w.links.get(&s) else { continue };
        for _ in 0..l.rx.len() {
            let Ok(msg) = l.rx.try_recv() else { break };
            if accept(s, msg, round, got) {
                break;
            }
        }
    }
}

/*Keeps the first submission for the open round and reports whether it did.
A submission for another round is ignored here, so it cannot take the place
of a later, correct one; the token is checked by the engine.*/
fn accept(ship: ShipId, msg: ShipToAdmiralty, round: Round, got: &mut BTreeMap<ShipId, ShipToAdmiralty>) -> bool {
    let ShipToAdmiralty::Submit { round: r, .. } = &msg;
    if *r == round {
        got.insert(ship, msg);
        true
    } else {
        logging::warn(
            ctx(Some(round), Some(ship)),
            Fields::default(),
            format_args!("submitted for round {r}, discarded"),
        );
        false
    }
}

/*Sends to a Ship without blocking, and returns whether it was delivered.
Full channel: dropped, except `GameOver` (waits up to one deadline).
Disconnected: the Ship is marked dead (logged once). A Ship that only stopped
writing is still written to, so it can still get its `GameOver`.*/
fn send_ship<C: Chart>(w: &mut Wires<C>, ship: ShipId, msg: ToShip<C>) -> bool {
    let Some(link) = w.links.get(&ship) else {
        return false;
    };
    let game_over = matches!(msg, AdmiraltyToShip::GameOver { .. });
    match link.tx.try_send(msg) {
        Ok(()) => true,
        Err(TrySendError::Full(msg)) if game_over => {
            let wait = Duration::from_millis(u64::from(w.control.deadline_ms.max(1)));
            let ok = link.tx.send_timeout(msg, wait).is_ok();
            if !ok {
                logging::warn(
                    ctx(None, Some(ship)),
                    Fields::default(),
                    "GameOver could not be delivered",
                );
            }
            ok
        }
        Err(TrySendError::Full(_)) => {
            logging::warn(
                ctx(None, Some(ship)),
                Fields::default(),
                "channel full, message dropped",
            );
            false
        }
        Err(TrySendError::Disconnected(_)) => {
            if w.dead.insert(ship) {
                logging::warn(
                    ctx(None, Some(ship)),
                    Fields::default(),
                    "disconnected, it holds from now on",
                );
            }
            false
        }
    }
}

/*Delivers what the engine produced: to Ships through `send_ship`, to the
Cartographer with `try_send` (a full channel drops the state, a closed one
removes the Cartographer).*/
fn deliver<C: Chart>(w: &mut Wires<C>, out: Vec<Outgoing<C>>) {
    for o in out {
        match o {
            Outgoing::Ship(ship, msg) => {
                send_ship(w, ship, msg);
            }
            Outgoing::Cartographer(msg) => {
                let Some(c) = w.cart.as_ref() else { continue };
                match c.tx.try_send(msg) {
                    Ok(()) => {}
                    Err(TrySendError::Full(_)) => {
                        logging::warn(
                            ctx(None, None),
                            Fields::default(),
                            "cartographer channel full: state dropped",
                        );
                    }
                    Err(TrySendError::Disconnected(_)) => {
                        logging::warn(
                            ctx(None, None),
                            Fields::default(),
                            "cartographer disconnected: the game goes on",
                        );
                        w.cart = None;
                    }
                }
            }
        }
    }
}
