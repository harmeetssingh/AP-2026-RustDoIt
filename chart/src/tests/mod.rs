//! Tests of the Chart on hand-made seas.

mod properties;
mod scenarios;

use std::collections::{BTreeMap, BTreeSet};

use common::clues::Clue;
use common::conformance::Chart as _;
use common::geometry::{Cell, DefaultMap, Direction, Terrain};
use common::messages::messages::info_types::Action;
use common::shared::{IslandId, Params, Round, Seed, ShipId};
use common::views::{Event, Rejection, Report};
use common::wind::wind_at;

use crate::chart::Chart;
use crate::generation::{IslandSpec, World};
use crate::roster::{BasicRoster, Roster};

/// The radius of the hand-made seas.
pub(super) const RADIUS: u32 = 4;

/// The centre of the sea.
pub(super) const ORIGIN: Cell = Cell { q: 0, r: 0 };

/// Parameters for the hand-made seas: recommended values on a sea of radius [`RADIUS`].
pub(super) fn params() -> Params {
    Params::default()
        .with_archipelago_radius(RADIUS)
        .with_vision_range(3)
        .with_bombard_range(2)
        .with_bombard_damage(1)
        .with_hull_strength(3)
        .with_round_cap(200)
}

/// Shorthand for a cell.
pub(super) const fn cell(q: i32, r: i32) -> Cell {
    Cell { q, r }
}

/// A weather seed whose wind blows towards `towards` in `round`.
pub(super) fn wind_seed(round: Round, towards: Direction) -> Seed {
    (0..10_000)
        .find(|&seed| wind_at(seed, round) == towards)
        .unwrap_or_default()
}

/// A hand-made sea: clear water except for `land`, with one Island per footprint.
pub(super) struct Sea {
    terrain: BTreeMap<Cell, Terrain>,
    islands: Vec<IslandSpec>,
    treasure: Cell,
    weather_seed: Seed,
}

impl Sea {
    /// Open water, the Treasure at `treasure`, the wind towards East in round 1.
    pub(super) fn new(treasure: Cell) -> Self {
        Self {
            terrain: Cell::disc(ORIGIN, RADIUS).map(|c| (c, Terrain::Clear)).collect(),
            islands: Vec::new(),
            treasure,
            weather_seed: wind_seed(1, Direction::East),
        }
    }

    /// Sets the terrain of `cells`.
    pub(super) fn with(mut self, terrain: Terrain, cells: &[Cell]) -> Self {
        for &c in cells {
            self.terrain.insert(c, terrain);
        }
        self
    }

    /// Adds an Island on `footprint` holding `clue`.
    pub(super) fn island(mut self, footprint: &[Cell], clue: Clue) -> Self {
        let id = IslandId(u8::try_from(self.islands.len()).expect("few islands"));
        for &c in footprint {
            self.terrain.insert(c, Terrain::Island(id));
        }
        self.islands.push(IslandSpec {
            id,
            footprint: footprint.iter().copied().collect(),
            clue,
            seed: u64::from(id.0),
        });
        self
    }

    /// Builds the Chart with roster `R`.
    pub(super) fn chart_with<R: Roster>(self) -> Chart<R> {
        let map = DefaultMap::try_new(RADIUS, self.terrain).expect("valid hand-made sea");
        let world = World {
            map,
            treasure: self.treasure,
            islands: self.islands,
            weather_seed: self.weather_seed,
        };
        Chart::from_world(world, params())
    }

    /// Builds the Chart with [`BasicRoster`].
    pub(super) fn chart(self) -> Chart<BasicRoster> {
        self.chart_with()
    }
}

/// Validates and applies one action.
pub(super) fn play<R: Roster>(chart: &mut Chart<R>, ship: u8, action: Action) -> Result<(), Rejection> {
    let valid = chart.validate(ShipId(ship), &action)?;
    chart.apply(valid);
    Ok(())
}

/// Moves a Ship by hand, to set up a scenario.
pub(super) fn put<R: Roster>(chart: &mut Chart<R>, ship: u8, at: Cell) {
    chart.ships[usize::from(ship)].position = Some(at);
}

/// The reports carrying an event that matches `pred`.
pub(super) fn find(reports: &[Report], pred: impl Fn(&Event) -> bool) -> Vec<&Report> {
    reports.iter().filter(|r| pred(&r.event)).collect()
}

/// A set of Ship identifiers.
pub(super) fn ships(ids: &[u8]) -> BTreeSet<ShipId> {
    ids.iter().map(|&i| ShipId(i)).collect()
}

#[test]
fn the_chart_can_be_handed_to_another_thread() {
    fn assert_send<T: Send>() {}
    assert_send::<Chart<BasicRoster>>();
}
