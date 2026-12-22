//! Our Chart implementation
#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

pub mod generation;

mod apply;
mod chart;
mod roster;
mod round;
mod rules;
mod state;
mod table;
mod views;

#[cfg(test)]
mod tests;

pub use chart::{Chart, ValidatedAction};
pub use roster::{BasicIsland, BasicRoster, IslandBuilder, Roster, boxed};
