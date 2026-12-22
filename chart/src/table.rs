//! The per-Ship table the views are made of.

use std::fmt::Debug;

use common::shared::ShipId;
use common::views::{EntityId, KeyedSource};

/// Six optional values, one per Ship, in `ShipId` order.
///
/// Asking for an identifier outside the roster returns `&None` instead of panicking.
#[derive(Debug)]
pub(crate) struct ShipTable<T> {
    slots: [Option<T>; 6],
    none: Option<T>,
}

impl<T> ShipTable<T> {
    /// Builds the table from one value per Ship, in `ShipId` order.
    pub(crate) fn new(slots: [Option<T>; 6]) -> Self {
        Self { slots, none: None }
    }

    /// A table with nothing in it.
    pub(crate) fn empty() -> Self {
        Self::new(std::array::from_fn(|_| None))
    }
}

impl<T: Debug + Send> KeyedSource for ShipTable<T> {
    type Key = ShipId;
    type Value = Option<T>;

    fn iter(&self) -> Box<dyn Iterator<Item = (ShipId, &Option<T>)> + '_> {
        Box::new(self.slots.iter().enumerate().map(|(i, v)| (ShipId::from_index(i), v)))
    }

    fn get(&self, key: ShipId) -> &Option<T> {
        self.slots.get(key.index()).unwrap_or(&self.none)
    }
}
