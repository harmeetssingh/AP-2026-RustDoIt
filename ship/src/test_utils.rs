//! Hand-made maps and memories for unit tests

use std::collections::BTreeSet;

use common::geometry::{Cell, DefaultMap, Map, Terrain};
use common::shared::{Params, Seed, ShipId};
use common::views::{KeyedSource, ShipStatus, ShipView};

use crate::memory::{Memory, ShipWelcome};
use crate::tuning::Tuning;

/// The cell at axial coordinates `(q, r)`
#[must_use]
pub fn cell(q: i32, r: i32) -> Cell {
    Cell { q, r }
}

/// A map of `radius` where every cell is `Clear` except those in `special`
///
/// # Panics
///
/// Panics if a cell in `special` lies outside the map. If a cell appears
/// twice, the first entry wins.
#[must_use]
pub fn map(radius: u32, special: &[(Cell, Terrain)]) -> DefaultMap {
    let cells: Vec<(Cell, Terrain)> = cell(0, 0)
        .disc(radius)
        .map(|c| {
            let t = special
                .iter()
                .find(|(s, _)| *s == c)
                .map_or(Terrain::Clear, |&(_, t)| t);
            (c, t)
        })
        .collect();
    assert!(
        special.iter().all(|(s, _)| cells.iter().any(|(c, _)| c == s)),
        "special cells must be inside the map"
    );
    DefaultMap::try_new(radius, cells).expect("a full disc is a valid map")
}

/// Hull shown by [`view`], below the starting hull so a copy is visible
pub const VIEW_HULL: u32 = 2;

/// A `Memory` of ship 0, with all six ships in the roster, default params on
/// the map radius and default tuning
#[must_use]
pub fn memory(map: DefaultMap, wind_seed: Seed) -> Memory<DefaultMap> {
    let params = Params::default().with_archipelago_radius(map.radius());
    let welcome = ShipWelcome {
        me: ShipId(0),
        roster: ShipId::ALL.to_vec(),
        params,
        map,
        wind_seed,
    };
    Memory::new(welcome, Tuning::default())
}

/// Ship positions by id, for [`view`]
#[derive(Debug)]
struct Positions([Option<Cell>; 6]);

impl KeyedSource for Positions {
    type Key = ShipId;
    type Value = Option<Cell>;

    fn iter(&self) -> Box<dyn Iterator<Item = (ShipId, &Option<Cell>)> + '_> {
        Box::new(ShipId::ALL.into_iter().zip(self.0.iter()))
    }

    fn get(&self, key: ShipId) -> &Option<Cell> {
        &self.0[usize::from(key.0)]
    }
}

/// The `ShipView` of ship 0 afloat at `position` with hull [`VIEW_HULL`],
/// seeing each ship of `others` at its cell
///
/// # Panics
///
/// Panics if a ship id in `others` is not 0 to 5.
#[must_use]
pub fn view(position: Cell, moored: bool, others: &[(ShipId, Cell)]) -> ShipView {
    let mut cells = [None; 6];
    cells[0] = Some(position);
    for &(id, c) in others {
        cells[usize::from(id.0)] = Some(c);
    }
    ShipView {
        ship_position: Box::new(Positions(cells)),
        ship_status: ShipStatus::Afloat {
            position,
            hull: VIEW_HULL,
            moored,
            ally: None,
            owned_clues: BTreeSet::new(),
        },
    }
}
