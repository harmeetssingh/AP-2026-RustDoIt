//! Memory: everything the ship knows

pub mod beliefs;
pub mod sea_map;
pub mod state;

use common::geometry::Map;
use common::shared::{Params, Seed, ShipId};

use crate::tuning::Tuning;
use beliefs::Beliefs;
use sea_map::{Ci, SeaMap};
use state::State;

/// Data from `Welcome`
pub struct ShipWelcome<T: Map> {
    /// Our ship
    pub me: ShipId,
    /// All ships in the game
    pub roster: Vec<ShipId>,
    /// Game parameters
    pub params: Params,
    /// The map
    pub map: T,
    /// Wind seed
    pub wind_seed: Seed,
}

/// What the ship knows
pub struct Memory<T: Map> {
    /// The map
    pub sea_map: SeaMap<T>,
    /// Clues and candidates
    pub beliefs: Beliefs,
    /// Our ship and what we saw
    pub state: State,
    /// Tunable numbers
    pub tuning: Tuning,
}

impl<T: Map> Memory<T> {
    /// Builds the memory
    #[must_use]
    pub fn new(welcome: ShipWelcome<T>, tuning: Tuning) -> Self {
        let sea_map = SeaMap::new(
            welcome.map,
            welcome.params,
            welcome.me,
            welcome.roster,
            welcome.wind_seed,
        );
        let beliefs = Beliefs::new(sea_map.admissible());
        let state = State::initial(sea_map.start(), welcome.params.hull_strength);
        Self {
            sea_map,
            beliefs,
            state,
            tuning,
        }
    }

    /// Our cell
    #[must_use]
    pub fn here(&self) -> Option<Ci> {
        self.sea_map.index(self.state.position)
    }

    /// How far ahead routes look
    #[must_use]
    pub fn horizon(&self) -> u32 {
        // half speed against the wind, so 4 times the radius is enough
        self.sea_map
            .params()
            .archipelago_radius
            .saturating_mul(4)
            .saturating_add(self.tuning.horizon_extra)
    }
}
