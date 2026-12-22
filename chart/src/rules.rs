//! Whether an action is legal right now (Main §5.3–§5.7).

use common::geometry::{Cell, Direction, Map, visible};
use common::islandtrait::island::MoorResponse;
use common::messages::messages::info_types::Action;
use common::shared::{IslandId, ShipId};
use common::views::Rejection;
use common::wind::wind_at;

use crate::chart::Chart;
use crate::roster::Roster;
use crate::state::slot;

/// The six hex directions.
const DIRECTIONS: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

/// A legal action, with its identifiers already resolved to indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plan {
    /// Sail to a neighbouring water cell.
    Move { to: Cell },
    /// Moor at the Island in this slot.
    Moor { island: usize },
    /// Ask the Island in this slot for its Clue.
    AskClue { island: usize },
    /// Fire on this Ship.
    Bombard { target: usize },
    /// Propose an alliance to this Ship.
    Propose { to: usize },
    /// Accept this Ship's proposal.
    Accept { proposer: usize },
    /// End the alliance with this Ship.
    Break { ally: usize },
    /// Claim the Treasure lies in the current cell.
    Declare,
    /// Do nothing.
    Hold,
}

impl<R: Roster> Chart<R> {
    /// Decides whether `ship` may play `action` now, without changing anything.
    pub(crate) fn check(&self, ship: ShipId, action: &Action) -> Result<Plan, Rejection> {
        if self.outcome.is_some() {
            return Err(Rejection::RoundError);
        }
        let me = slot(ship).ok_or(Rejection::TargetHasSunk)?;
        let state = &self.ships[me];
        let position = state.afloat_at().ok_or(Rejection::TargetHasSunk)?;

        match *action {
            Action::Move { to } => self.check_move(position, to),
            Action::Moor { island } => self.check_moor(ship, position, island),
            Action::AskClue => {
                let island = state.moored_at.ok_or(Rejection::NotMoored)?;
                self.island_slot(island)
                    .map(|island| Plan::AskClue { island })
                    .ok_or(Rejection::NotMoored)
            }
            Action::Bombard { target } => self.check_bombard(me, position, target),
            Action::ProposeAlliance { to } => {
                let to = self.other_afloat(me, to)?;
                match state.ally {
                    Some(with) => Err(Rejection::AlreadyAllied { with }),
                    None => Ok(Plan::Propose { to }),
                }
            }
            Action::AcceptAlliance { proposer } => self.check_accept(me, ship, proposer),
            Action::BreakAlliance => {
                let ally = state.ally.and_then(slot).ok_or(Rejection::NotAllied)?;
                Ok(Plan::Break { ally })
            }
            Action::Declare => Ok(Plan::Declare),
            Action::Hold => Ok(Plan::Hold),
            // An action added to the protocol after this Chart was written.
            _ => Err(Rejection::RoundError),
        }
    }

    /// The slot of the Island with identifier `id`.
    pub(crate) fn island_slot(&self, id: IslandId) -> Option<usize> {
        self.islands.iter().position(|s| s.id == id)
    }

    /// Resolves another afloat Ship named by `me`: itself is a missing proposal, anyone gone has sunk.
    fn other_afloat(&self, me: usize, other: ShipId) -> Result<usize, Rejection> {
        let index = slot(other).ok_or(Rejection::TargetHasSunk)?;
        if index == me {
            return Err(Rejection::NoSuchProposal);
        }
        if self.ships[index].is_afloat() {
            Ok(index)
        } else {
            Err(Rejection::TargetHasSunk)
        }
    }

    fn check_move(&self, from: Cell, to: Cell) -> Result<Plan, Rejection> {
        let direction = DIRECTIONS
            .into_iter()
            .find(|&d| from.neighbour(d) == to)
            .ok_or(Rejection::NotANeighbour)?;
        let terrain = self.map.terrain(to).ok_or(Rejection::OutsideArchipelago)?;
        if terrain.is_land() {
            return Err(Rejection::CellIsLand);
        }
        // The wind names where it blows towards: the shut course is the opposite one.
        if direction.relative_angle(wind_at(self.weather_seed, self.round)) == 3 {
            return Err(Rejection::AgainstTheWind);
        }
        if self.ships.iter().any(|s| s.afloat_at() == Some(to)) {
            return Err(Rejection::CellOccupied);
        }
        Ok(Plan::Move { to })
    }

    fn check_moor(&self, ship: ShipId, position: Cell, id: IslandId) -> Result<Plan, Rejection> {
        let island = self.island_slot(id).ok_or(Rejection::NotANeighbour)?;
        let slot = &self.islands[island];
        if !slot.is_adjacent_to(position) {
            return Err(Rejection::NotANeighbour);
        }
        let already_here = crate::state::slot(ship).is_some_and(|i| self.ships[i].moored_at == Some(id));
        if already_here {
            return Err(Rejection::IslandRefused);
        }
        match slot.island.can_moor(ship) {
            MoorResponse::Accepted => Ok(Plan::Moor { island }),
            MoorResponse::NoBerth => Err(Rejection::NoBerth),
            _ => Err(Rejection::IslandRefused),
        }
    }

    fn check_bombard(&self, me: usize, position: Cell, target: ShipId) -> Result<Plan, Rejection> {
        let index = slot(target).ok_or(Rejection::TargetHasSunk)?;
        if index == me {
            return Err(Rejection::NotVisible);
        }
        let at = self.ships[index].afloat_at().ok_or(Rejection::TargetHasSunk)?;
        if position.distance(at) > self.params.bombard_range {
            return Err(Rejection::OutOfRange);
        }
        if !visible(&self.map, position, at, self.params.vision_range) {
            return Err(Rejection::NotVisible);
        }
        Ok(Plan::Bombard { target: index })
    }

    fn check_accept(&self, me: usize, ship: ShipId, proposer: ShipId) -> Result<Plan, Rejection> {
        let index = self.other_afloat(me, proposer)?;
        if let Some(with) = self.ships[me].ally {
            return Err(Rejection::AlreadyAllied { with });
        }
        if let Some(with) = self.ships[index].ally {
            return Err(Rejection::AlreadyAllied { with });
        }
        if self.ships[index].proposal != Some(ship) {
            return Err(Rejection::NoSuchProposal);
        }
        Ok(Plan::Accept { proposer: index })
    }
}
