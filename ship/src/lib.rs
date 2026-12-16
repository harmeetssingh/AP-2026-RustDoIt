//! The `RustDoIt` ship
#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

pub mod brain;
pub mod bridge;
pub mod compute;
pub mod crew;
pub mod logbook;
pub mod lookout;
pub mod memory;
pub mod phrases;
#[cfg(test)]
mod test_utils;
pub mod tuning;

use common::geometry::Map;
use common::messages::api::ship::ShipChannelManager;
use common::shiptrait::ship_trait::ShipTrait;

/// `RustDoIt`'s ship to be traded
pub struct RustDoItShip<T: Map + Clone + PartialEq + Send> {
    channels: ShipChannelManager<T>,
    tuning: tuning::Tuning,
}

impl<T: Map + Clone + PartialEq + Send> ShipTrait<T> for RustDoItShip<T> {
    fn new(channels: ShipChannelManager<T>) -> Self {
        Self {
            channels,
            tuning: tuning::Tuning::default(),
        }
    }

    fn run(&mut self) {
        bridge::sail(&self.channels, &self.tuning);
    }
}
