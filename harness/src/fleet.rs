//! Ship slots and the `HoldShip` stub.

use admiralty::protocol::WelcomeMap;
use admiralty::{ShipMain, ship_main};
use common::geometry::Map;
use common::messages::harness_prelude::{
    Action, AdmiraltyToShip, CommsOutcome, ShipChannelManager, ShipMessageManager, ShipToAdmiralty,
};
use common::shared::ShipId;
use common::shiptrait::ship_trait::ShipTrait;
use rustdoit_ship::RustDoItShip;

/// La Ciurma in the six real slots, a `HoldShip` elsewhere.
#[must_use = "the Ship sails only if this is handed to the Admiralty"]
pub fn slot(ship: ShipId) -> ShipMain<WelcomeMap> {
    match ship.0 {
        0..=5 => ship_main::<WelcomeMap, RustDoItShip<WelcomeMap>>(),
        _ => hold(),
    }
}

/// The six Ships of a game: the ones bought at the fair, and La Ciurma in the other slots.
#[must_use]
pub fn fleet() -> Vec<ShipMain<WelcomeMap>> {
    let mut ships = bought_ships::bought_ships();
    ships.truncate(ShipId::ALL.len());
    while ships.len() < ShipId::ALL.len() {
        ships.push(ship_main::<WelcomeMap, RustDoItShip<WelcomeMap>>());
    }
    ships
}

/// A `ShipMain` that always replies with `Hold`.
#[must_use = "the Ship sails only if this is handed to the Admiralty"]
pub fn hold() -> ShipMain<WelcomeMap> {
    ship_main::<WelcomeMap, HoldShip<WelcomeMap>>()
}

/// Stub ship that answers every round with `Hold` and returns at `GameOver`.
pub struct HoldShip<M: Map + Clone + PartialEq + Send> {
    channels: ShipChannelManager<M>,
}

// manual Debug because ShipChannelManager doesn't implement it
impl<M: Map + Clone + PartialEq + Send> std::fmt::Debug for HoldShip<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HoldShip").finish_non_exhaustive()
    }
}

impl<M: Map + Clone + PartialEq + Send> ShipTrait<M> for HoldShip<M> {
    fn new(channels: ShipChannelManager<M>) -> Self {
        Self { channels }
    }

    fn run(&mut self) {
        loop {
            match self.channels.receive_from_admiralty() {
                CommsOutcome::Success(Some(AdmiraltyToShip::RoundOpen { round, token, .. })) => {
                    let _ = self.channels.send_to_admiralty(ShipToAdmiralty::Submit {
                        round,
                        token,
                        action: Action::Hold,
                        outbox: Vec::new(),
                    });
                }
                CommsOutcome::Success(Some(AdmiraltyToShip::GameOver { .. })) | CommsOutcome::NonExistent => return,
                _ => {}
            }
        }
    }
}
