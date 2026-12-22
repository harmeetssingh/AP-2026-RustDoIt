//! What the Chart remembers about each Ship and each Island.

use std::collections::{BTreeMap, BTreeSet};

use common::clues::Clue;
use common::geometry::Cell;
use common::islandtrait::island::Island;
use common::shared::{IslandId, Round, ShipId};

/// The number of Ships in every game.
pub(crate) const SHIP_COUNT: usize = 6;

/// Every Ship identifier on the roster, in order.
pub(crate) const ROSTER: [ShipId; SHIP_COUNT] = [ShipId(0), ShipId(1), ShipId(2), ShipId(3), ShipId(4), ShipId(5)];

/// The index of `ship` in the roster, or `None` if it is not on it.
pub(crate) fn slot(ship: ShipId) -> Option<usize> {
    let index = usize::from(ship.0);
    (index < SHIP_COUNT).then_some(index)
}

/// How a Ship went down, recorded at the moment it sank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sinking {
    /// The round in which it sank.
    pub(crate) round: Round,
    /// How many Clues issued by the Chart it held at full strength just before sinking.
    pub(crate) full_clues: usize,
}

/// The state of one Ship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShipState {
    /// Its cell; `None` once it has sunk.
    pub(crate) position: Option<Cell>,
    /// Hull points left, never above `hull_strength`.
    pub(crate) hull: u32,
    /// Every Clue it holds, whoever it came from.
    pub(crate) clues: BTreeSet<Clue>,
    /// Its ally, if it has one.
    pub(crate) ally: Option<ShipId>,
    /// Its one outgoing alliance proposal, if any.
    pub(crate) proposal: Option<ShipId>,
    /// The Island it is moored at, if any.
    pub(crate) moored_at: Option<IslandId>,
    /// Set when it sinks.
    pub(crate) sunk: Option<Sinking>,
}

impl ShipState {
    /// A Ship afloat on `start`, at full hull, with nothing else.
    pub(crate) fn new(start: Cell, hull: u32) -> Self {
        Self {
            position: Some(start),
            hull,
            clues: BTreeSet::new(),
            ally: None,
            proposal: None,
            moored_at: None,
            sunk: None,
        }
    }

    /// Its cell, if it is afloat.
    pub(crate) fn afloat_at(&self) -> Option<Cell> {
        if self.sunk.is_some() { None } else { self.position }
    }

    /// Whether it is still in the game.
    pub(crate) fn is_afloat(&self) -> bool {
        self.afloat_at().is_some()
    }
}

/// One Island placed in the Archipelago.
pub(crate) struct IslandSlot {
    /// Its identifier.
    pub(crate) id: IslandId,
    /// The land cells it occupies.
    pub(crate) footprint: BTreeSet<Cell>,
    /// The implementation that decides how it behaves.
    pub(crate) island: Box<dyn Island + Send>,
    /// The rounds each Ship spent moored here, as recorded by the Chart.
    pub(crate) visits: BTreeMap<ShipId, BTreeSet<Round>>,
}

impl IslandSlot {
    /// Whether `cell` is next to this Island's footprint.
    pub(crate) fn is_adjacent_to(&self, cell: Cell) -> bool {
        cell.neighbours().iter().any(|n| self.footprint.contains(n))
    }

    /// Records that `ship` was moored here during `round`.
    pub(crate) fn record_visit(&mut self, ship: ShipId, round: Round) {
        self.visits.entry(ship).or_default().insert(round);
    }

    /// Keeps only the history entries the Chart itself recorded.
    pub(crate) fn filter_history(&self, claimed: BTreeMap<ShipId, Vec<Round>>) -> BTreeMap<ShipId, Vec<Round>> {
        claimed
            .into_iter()
            .filter_map(|(ship, rounds)| {
                let known = self.visits.get(&ship)?;
                let kept: Vec<Round> = rounds.into_iter().filter(|r| known.contains(r)).collect();
                (!kept.is_empty()).then_some((ship, kept))
            })
            .collect()
    }
}

impl std::fmt::Debug for IslandSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IslandSlot")
            .field("id", &self.id)
            .field("footprint", &self.footprint)
            .field("visits", &self.visits)
            .finish_non_exhaustive()
    }
}
