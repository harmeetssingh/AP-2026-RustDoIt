//! The navigator: islands, mooring, defence and escape

use super::{Context, Pirate, Proposal};
use common::geometry::Map;

/// Handles island tour, mooring, defence and escape
#[derive(Debug, Default)]
pub struct Navigator;
// TODO stub: store `target: Option<IslandId>` and `confirmed: BTreeSet<IslandId>`

impl<T: Map> Pirate<T> for Navigator {
    fn name(&self) -> &'static str {
        "Navigator"
    }

    fn propose(&mut self, _map: &T, _ctx: &Context<'_>) -> Vec<Proposal> {
        // TODO stub: implement defence, escape, at_island and tour once Memory and Arrivals exist
        Vec::new()
    }
}
