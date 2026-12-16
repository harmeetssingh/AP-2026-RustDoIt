//! Hand-made maps and memories for unit tests

use common::geometry::{Cell, DefaultMap, Terrain};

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
