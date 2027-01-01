//! The state: our ship, the rivals, the islandsclear

use std::collections::{BTreeMap, BTreeSet};

use common::geometry::Cell;
use common::messages::messages::info_types::Action;
use common::shared::{IslandId, Round, ShipId};
use common::views::Rejection;

/// Last time we saw a ship
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sighting {
    /// Cell
    pub cell: Cell,
    /// Round
    pub round: Round,
}

/// What we saw of an island
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IslandSeen {
    /// Times we moored there
    pub moorings: u32,
    /// Waits received
    pub waits: Vec<u32>,
    /// Times it refused us
    pub refusals: u32,
    /// Round from which we can try again
    pub retry_from: Round,
}

/// Wait in progress
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingWait {
    /// The island
    pub island: IslandId,
    /// Round to ask again
    pub ask_from_round: Round,
}

/// Our state and what we know of the others
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// Current round
    pub round: Round,
    /// Our cell
    pub position: Cell,
    /// Hull left
    pub hull: u32,
    /// Moored
    pub moored: bool,
    /// Island we are moored at
    pub mooring: Option<IslandId>,
    /// Ally (we make none)
    pub ally: Option<ShipId>,
    /// We sank
    pub sunk: bool,
    /// Ships we see now
    pub visible: Vec<(ShipId, Cell)>,
    /// Last sighting of each ship
    pub sightings: BTreeMap<ShipId, Sighting>,
    /// Sunk ships
    pub sunk_ships: BTreeSet<ShipId>,
    /// Last ship that hit us
    pub hit_by: Option<(ShipId, Round)>,
    /// Hull of the rivals, when we know it (from `Hit` and `StruckRock`)
    pub rival_hulls: BTreeMap<ShipId, u32>,
    /// What we know of each island
    pub islands: BTreeMap<IslandId, IslandSeen>,
    /// Wait in progress
    pub wait: Option<PendingWait>,
    /// Last action sent
    pub last_action: Option<Action>,
    /// Last rejection
    pub last_rejection: Option<Rejection>,
}

impl State {
    /// State at the start of the game
    #[must_use]
    pub fn initial(start: Cell, hull: u32) -> Self {
        Self {
            round: 0,
            position: start,
            hull,
            moored: false,
            mooring: None,
            ally: None,
            sunk: false,
            visible: Vec::new(),
            sightings: BTreeMap::new(),
            sunk_ships: BTreeSet::new(),
            hit_by: None,
            rival_hulls: BTreeMap::new(),
            islands: BTreeMap::new(),
            wait: None,
            last_action: None,
            last_rejection: None,
        }
    }
}
