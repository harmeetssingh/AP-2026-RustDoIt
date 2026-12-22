//! What each Ship may see, and what a spectator sees (Main §6.2).

use common::geometry::Cell;
use common::shared::ShipId;
use common::views::{ShipStatus, ShipView, SpectatorView};

use crate::chart::Chart;
use crate::roster::Roster;
use crate::state::{ROSTER, slot};
use crate::table::ShipTable;

impl<R: Roster> Chart<R> {
    /// The view of `ship`: `None` off the roster, a bare `Sunk` status once it has sunk.
    pub(crate) fn ship_view(&self, ship: ShipId) -> Option<ShipView> {
        let me = &self.ships[slot(ship)?];
        if let Some(sinking) = me.sunk {
            return Some(ShipView {
                ship_position: Box::new(ShipTable::<Cell>::empty()),
                ship_status: ShipStatus::Sunk {
                    sunk_round: sinking.round,
                    full_strength_clues_at_sinking: sinking.full_clues,
                },
            });
        }
        let position = me.afloat_at()?;
        let ally = me.ally.and_then(slot).map(|i| &self.ships[i]);
        let positions = std::array::from_fn(|i| {
            let other = self.ships[i].afloat_at()?;
            let seen = ROSTER[i] == ship || self.sees(me, other) || ally.is_some_and(|a| self.sees(a, other));
            seen.then_some(other)
        });
        Some(ShipView {
            ship_position: Box::new(ShipTable::new(positions)),
            ship_status: ShipStatus::Afloat {
                position,
                hull: me.hull,
                moored: me.moored_at.is_some(),
                ally: me.ally,
                owned_clues: me.clues.clone(),
            },
        })
    }

    /// Everything: every position, every Ship's own view, and the reports of the last closed round.
    pub(crate) fn full_view(&self) -> SpectatorView {
        SpectatorView {
            ship_position: Box::new(ShipTable::new(std::array::from_fn(|i| self.ships[i].afloat_at()))),
            ship_views: Box::new(ShipTable::new(ROSTER.map(|id| self.ship_view(id)))),
            events: self.last_events.clone(),
        }
    }
}
