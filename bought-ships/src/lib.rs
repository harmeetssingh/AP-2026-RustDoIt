//! The ships we bought at the fair:
//! - Whole Lotta Panic
//! - Crab Harbour
//! - Rustein Island
//! - In Rust We Trust
//! - `Unwrap() and Pray`
//! - Unsafe

#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

use admiralty::protocol::WelcomeMap;
use admiralty::{ShipMain, ship_main};
use in_rust_we_trust::InRustWeTrustShip;
use rustein_island_ship::RusteinShip;

/// Returns the bought ships
#[must_use]
pub fn bought_ships() -> Vec<ShipMain<WelcomeMap>> {
    vec![
        ship_main::<WelcomeMap, InRustWeTrustShip<WelcomeMap>>(),
        ship_main::<WelcomeMap, RusteinShip>(),
        // TODO: add the other ships
    ]
}
