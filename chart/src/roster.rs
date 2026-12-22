//! Which Island implementations a game may place, and the minimal Island used by default.

use std::collections::BTreeSet;

use common::clues::Clue;
use common::islandtrait::island::{Island, IslandInit, IslandResponse, MoorResponse};
use common::shared::{Round, Seed, ShipId};

/// Builds one boxed Island from the [`IslandInit`] the Chart hands it.
pub type IslandBuilder = fn(IslandInit) -> Box<dyn Island + Send>;

/// The Island implementations a game may place.
///
/// The Chart picks one builder per generated Island, deterministically from that Island's seed,
/// so the same game seed always places the same implementations in the same spots.
pub trait Roster {
    /// The available builders, in a fixed order. An empty list falls back to [`BasicIsland`].
    fn builders() -> Vec<IslandBuilder>;
}

/// Boxes any [`Island`] type, so that `boxed::<MyIsland>` can be listed in a [`Roster`].
#[must_use]
pub fn boxed<I: Island + Send + 'static>(init: IslandInit) -> Box<dyn Island + Send> {
    Box::new(I::new(init))
}

/// A roster made only of [`BasicIsland`]: the default, and what the Chart's own tests use.
#[derive(Debug, Clone, Copy, Default)]
pub struct BasicRoster;

impl Roster for BasicRoster {
    fn builders() -> Vec<IslandBuilder> {
        vec![boxed::<BasicIsland>]
    }
}

/// Picks the builder for an Island with the given seed.
pub(crate) fn pick_builder<R: Roster>(seed: Seed) -> IslandBuilder {
    let builders = R::builders();
    let Ok(len) = u64::try_from(builders.len()) else {
        return boxed::<BasicIsland>;
    };
    if len == 0 {
        return boxed::<BasicIsland>;
    }
    usize::try_from(seed % len)
        .ok()
        .and_then(|index| builders.get(index).copied())
        .unwrap_or(boxed::<BasicIsland>)
}

/// The simplest honest Island: unlimited berths, no wait, the full Clue on the first ask.
///
/// It refuses only Ships that are not moored, and answers [`IslandResponse::NothingMore`] once a
/// Ship already holds its Clue. It offers no repairs and no history.
#[derive(Debug, Clone)]
pub struct BasicIsland {
    clue: Clue,
    moored: BTreeSet<ShipId>,
    served: BTreeSet<ShipId>,
}

impl Island for BasicIsland {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            moored: BTreeSet::new(),
            served: BTreeSet::new(),
        }
    }

    fn moor(&mut self, ship: ShipId) {
        self.moored.insert(ship);
    }

    fn can_moor(&self, _ship: ShipId) -> MoorResponse {
        MoorResponse::Accepted
    }

    fn is_moored(&self, ship: ShipId) -> bool {
        self.moored.contains(&ship)
    }

    fn leave_berth(&mut self, ship: ShipId) {
        self.moored.remove(&ship);
    }

    fn ask_clue(&mut self, ship: ShipId) -> IslandResponse {
        if !self.moored.contains(&ship) {
            IslandResponse::Refused
        } else if self.served.insert(ship) {
            IslandResponse::Respond(self.clue)
        } else {
            IslandResponse::NothingMore
        }
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        self.moored.contains(&ship).then_some(0)
    }

    fn has_more_to_offer(&self, ship: ShipId) -> bool {
        !self.served.contains(&ship)
    }

    fn round_advance(&mut self, _round: Round) {}
}
