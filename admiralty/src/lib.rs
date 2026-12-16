//! It knows no rule of its own: it opens the
//! rounds, asks the [`protocol::Chart`] to validate and apply the actions, and
//! relays the letters between the Ships.
//!
//! - [`protocol`]: the messages and views, re-exported, and the `Chart` interface;
//! - [`conflict_order`]: the order of a round;
//! - [`engine`]: every rule of the Admiralty, pure and deterministic;
//! - [`transport`]: threads, the channels and the deadlines;
//! - [`record`]: the typed game record and its replay;
//! - [`play`]: builds the channels, spawns the Ships and the Cartographer and runs the game.

pub mod conflict_order;
pub mod engine;
pub mod protocol;
pub mod record;
pub mod transport;

use std::collections::BTreeMap;

use common::messages::channels::channel_generation::AdmiraltyEndpoints;
use common::messages::harness_prelude::{
    CartographerChannelManager, ChannelGenerationInterface, ChannelGenerator, ShipChannelManager,
};
use common::shared::{Params, Seed, ShipId};
use common::shiptrait::ship_trait::ShipTrait;
use logging::Fields;

use crate::engine::{Engine, ctx};
use crate::protocol::{Chart, StartError, TurnMode, WelcomeMap};

/// Capacity of every channel. Bounded, so a Ship that floods only fills its own channel.
///
/// A message sent to a full channel is dropped (Protocol, "Channel capacity"),
/// except `GameOver` (see [`transport`]).
pub const CHANNEL_CAPACITY: usize = 16;

/// The code of one Ship: it gets only its own `ShipChannelManager`
/// ("There is no handshake": a Ship cannot reach any other endpoint).
pub type ShipMain<M> = Box<dyn FnOnce(ShipChannelManager<M>) + Send>;

/// The code of the Cartographer: it gets only its WG `CartographerChannelManager`.
pub type CartographerMain = Box<dyn FnOnce(CartographerChannelManager) + Send>;

/// The Admiralty's endpoints, one `ShipChannelManager` per Ship and the
/// Cartographer's manager, made by the WG `ChannelGenerator`.
pub type Channels<M> = (
    AdmiraltyEndpoints<M>,
    BTreeMap<ShipId, ShipChannelManager<M>>,
    CartographerChannelManager,
);

/* Same steps as the `generate_all_channel_managers`, except that the
Admiralty keeps its raw endpoints (to wait on every Ship and on the
Cartographer with one `Select`) instead of an `AdmiraltyChannelManager`.*/
/// Generates the WG channels for the six Ships and the Cartographer, each
/// bounded to `capacity` messages.
///
/// Every Ship id of [`ShipId::ALL`] gets exactly one manager; nobody else can
/// obtain it afterwards.
#[must_use]
pub fn channels<M: common::geometry::Map + Clone + PartialEq + Send>(capacity: usize) -> Channels<M> {
    let mut generator = ChannelGenerator::<M>::generate_channels(ShipId::ALL.into_iter(), capacity);
    let admiralty = generator.get_admiralty_endpoints();
    let ships = ShipId::ALL
        .into_iter()
        .map(|ship| (ship, ShipChannelManager::new(&mut generator, ship)))
        .collect();
    let cartographer = CartographerChannelManager::new(&mut generator);
    (admiralty, ships, cartographer)
}

/// A [`ShipMain`] that builds a WG [`ShipTrait`] Ship on its manager and runs it.
#[must_use = "the Ship runs only when the returned closure is called"]
pub fn ship_main<M, S>() -> ShipMain<M>
where
    M: common::geometry::Map + Clone + PartialEq + Send + 'static,
    S: ShipTrait<M>,
{
    Box::new(|channels| S::new(channels).run())
}

/*The harness. `ships[i]` plays `ShipId(i)`; each gets a thread named `ship-i`
and only its own manager, so no Ship can read another's channel. Threads
are not joined: a Ship that never returns cannot hold up the end of the
game. A thread that cannot be spawned, or that panics, drops its manager,
and the transport treats that Ship as holding. Without a Cartographer its
manager is dropped, and the game runs without one.*/
/// Generates the world and the WG channels, spawns one thread per Ship (and
/// one for the Cartographer, if given), runs the game in `mode` and returns
/// the finished engine ([`Engine::record`], [`Engine::history`]).
///
/// Ships beyond the sixth are ignored; a missing Ship holds every round.
/// Never panics because of a Ship or the Cartographer: a thread that cannot be
/// spawned is logged and its Ship holds.
///
/// # Errors
/// The Chart's generation error, or a map that cannot be sent
/// ([`StartError`]); no thread is spawned in that case.
pub fn play<C: Chart>(
    seed: Seed,
    params: &Params,
    mode: TurnMode,
    ships: Vec<ShipMain<WelcomeMap>>,
    cartographer: Option<CartographerMain>,
) -> Result<Engine<C>, StartError> {
    let engine = Engine::<C>::start(seed, params, mode)?;
    let (admiralty, mut managers, cart) = channels::<WelcomeMap>(CHANNEL_CAPACITY);
    for (ship, main) in ShipId::ALL.into_iter().zip(ships) {
        let Some(manager) = managers.remove(&ship) else {
            continue;
        };
        let spawned = std::thread::Builder::new()
            .name(format!("ship-{}", ship.0))
            .spawn(move || main(manager));
        if spawned.is_err() {
            logging::warn(
                ctx(None, Some(ship)),
                Fields::default(),
                "thread could not be spawned, it holds",
            );
        }
    }
    drop(managers);
    if let Some(main) = cartographer {
        let spawned = std::thread::Builder::new()
            .name("cartographer".into())
            .spawn(move || main(cart));
        if spawned.is_err() {
            logging::warn(
                ctx(None, None),
                Fields::default(),
                "cartographer thread could not be spawned",
            );
        }
    }
    Ok(transport::run(engine, admiralty))
}

/// Runs a game on channels the harness already made (for example with
/// [`channels`]), with Ships and Cartographer started by the harness itself.
///
/// Same guarantees as [`play`]: it returns once the game is over.
///
/// # Errors
/// As [`play`].
pub fn play_on<C: Chart>(
    seed: Seed,
    params: &Params,
    mode: TurnMode,
    admiralty: AdmiraltyEndpoints<WelcomeMap>,
) -> Result<Engine<C>, StartError> {
    let engine = Engine::<C>::start(seed, params, mode)?;
    Ok(transport::run(engine, admiralty))
}
