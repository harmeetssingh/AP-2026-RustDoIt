//! - [`pu`]: PU, the moody Island (random waits, one Clue per visit).
//! - [`huss`]: Huss, the bureaucratic Island (fixed waits, no chance at all).

pub mod huss;
pub mod pu;

pub use huss::Huss;
pub use pu::Pu;
