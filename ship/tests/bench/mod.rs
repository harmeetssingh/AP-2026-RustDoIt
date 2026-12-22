//! The test bench: a fake sea where our ship plays without the real Admiralty and
//! Chart. Owner: Majheaale (C3, spec v1.5 §5.11).
//!
//! The bench acts as the Admiralty for one ship, ours, with `ShipId(0)`. It applies
//! the rules of main §5.4 in a reduced form (movement, mooring, clues, shots at still
//! ships, declaration) and returns a [`MatchResult`] that tests can check.
//!
//! The bench builds on purpose the "nasty" cases in which the v1.0 ship lost: islands
//! that first give a weakened clue, islands that refuse a mooring one round in n,
//! still ships that can be seen and sunk. Leaving a berth always resets the wait
//! (protocol §8.2). With [`TestSea::with_real_islands`] the policy of the fake islands
//! is replaced by real ones that implement the Common Code `Island` trait.
//!
//! Everything is deterministic: the sea comes from a linear congruential generator and a
//! seed, with no new dependency, and the same actions always give the same messages.

// Every file in `tests/` is its own crate and uses only part of the bench: without
// this line the compiler would report the rest as unused.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::fmt;
use std::thread;

use common::clues::Clue;
use common::geometry::{Cell, DefaultMap, Direction, Map, Terrain, visible};
use common::islandtrait::island::{Island, IslandResponse, MoorResponse, OptionalServiceResponse};
use common::messages::api::admiralty::{AdmiraltyChannelManager, AdmiraltyMessageManager};
use common::messages::api::generate_all_channel_managers;
use common::messages::api::ship::CommsOutcome;
use common::messages::messages::info_types::{Action, Delivered, EndReason, Outcome, ShipStanding};
use common::messages::messages::message_types::{AdmiraltyToShip, ShipToAdmiralty};
use common::shared::{IslandId, Params, Round, Seed, ShipId, TurnToken};
use common::shiptrait::ship_trait::ShipTrait;
use common::views::{Event, KeyedSource, Rejection, ShipStatus, ShipView};
use common::wind::wind_at;
use rustdoit_ship::RustDoItShip;

/// Our ship on the bench.
pub const US: ShipId = ShipId(0);

/// Channel capacity (spec §5.11, step 1). Plenty: the bench sends at most one message
/// at a time.
const CHANNEL_CAPACITY: usize = 16;

/// How many treasures to try on one seed before changing seed (spec §5.11, step 5).
const TREASURE_ATTEMPTS: u32 = 100;

/// How many derived seeds [`TestSea::generate`] tries before giving up.
const SEED_ATTEMPTS: u32 = 1000;

/// How many random cells to draw when placing islands or rocks on one seed.
const PLACEMENT_ATTEMPTS: u32 = 10_000;

/// Minimum distance between two islands, and between an island and a corner
/// (spec §5.11, step 2).
const ISLAND_SPACING: u32 = 3;

/// Islands, rocks and radius of the simple sea (spec §5.11, step 1).
const ISLAND_COUNT: usize = 6;
const ROCK_COUNT: usize = 4;
const SIMPLE_RADIUS: u32 = 8;

/// The islands' waits, in turn (spec §5.11).
const WAITS: [u32; 3] = [0, 2, 5];

/// The index of the island that always refuses `AskClue`: one in six (spec §5.11).
const REFUSING_ISLAND: usize = 5;

/// The six directions in the Common Code order (0 = East ... 5 = South-east).
const DIRECTIONS: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

/// Relative angle between a move and the wind that makes the move "against the wind":
/// the wind tells where it blows to, so the opposite direction (3 of 6) is closed.
const AGAINST_THE_WIND: u8 = 3;

// ---------------------------------------------------------------------------
// The sea
// ---------------------------------------------------------------------------

/// A bench island, with its answer policy (spec §5.11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestIsland {
    /// Its identifier.
    pub id: IslandId,
    /// The island's land cells (usually one).
    pub cells: Vec<Cell>,
    /// The clue it gives: always true, that is `clue.holds(treasure)`.
    pub clue: Clue,
    /// Rounds to wait after the first question; 0 = answers at once.
    pub wait: u32,
    /// If true, it always answers `Refused` to `AskClue`.
    pub refuses: bool,
    /// The first answer, weakened; `None` = gives the full clue straight away.
    pub weak: Option<Clue>,
    /// Rounds to wait, after the weak clue, for the full one.
    pub full_wait: u32,
    /// `Some(n)`: refuses `Moor` (`IslandRefused`) in rounds that are multiples of `n`.
    /// `Some(0)` is treated as "never closed".
    pub closed_every: Option<u32>,
}

/// A fake sea: map, islands, treasure and everything a match needs (spec §5.11).
///
/// It is `Clone` only while it has no real islands: see [`TestSea::with_real_islands`].
pub struct TestSea {
    /// The archipelago map.
    pub map: DefaultMap,
    /// The match parameters. [`TestSea::play`] sends them with `round_cap` set to its
    /// `round_max` and `round_deadline_ms` set to [`TestSea::deadline_ms`].
    pub params: Params,
    /// The wind seed, for `wind_at`.
    pub wind_seed: Seed,
    /// The treasure cell.
    pub treasure: Cell,
    /// The islands, in id order.
    pub islands: Vec<TestIsland>,
    /// Still ships: they do not play, they are visible and they can be sunk. They start
    /// with a full hull. Put them on distinct water cells other than our starting
    /// corner: the bench does not check it.
    pub other_ships: Vec<(ShipId, Cell)>,
    /// If true, every round a false letter arrives from `ShipId(1)`.
    pub lying_mail: bool,
    /// Every round's deadline, in milliseconds.
    pub deadline_ms: u32,
    /// Real islands that replace the policy of the first `TestIsland`s, in the same
    /// order. Empty unless [`TestSea::with_real_islands`] was called.
    real_islands: Vec<Box<dyn Island>>,
}

/// A copy of the sea.
///
/// # Panics
///
/// Panics if the sea has real islands: a `Box<dyn Island>` cannot be copied, and
/// sharing it would make two matches influence each other. Build the sea twice instead.
impl Clone for TestSea {
    fn clone(&self) -> Self {
        assert!(
            self.real_islands.is_empty(),
            "a TestSea with real islands cannot be cloned: build it again from the seed"
        );
        Self {
            map: self.map.clone(),
            params: self.params,
            wind_seed: self.wind_seed,
            treasure: self.treasure,
            islands: self.islands.clone(),
            other_ships: self.other_ships.clone(),
            lying_mail: self.lying_mail,
            deadline_ms: self.deadline_ms,
            real_islands: Vec::new(),
        }
    }
}

impl fmt::Debug for TestSea {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestSea")
            .field("params", &self.params)
            .field("wind_seed", &self.wind_seed)
            .field("treasure", &self.treasure)
            .field("islands", &self.islands)
            .field("other_ships", &self.other_ships)
            .field("lying_mail", &self.lying_mail)
            .field("deadline_ms", &self.deadline_ms)
            .field("real_islands", &self.real_islands.len())
            .finish_non_exhaustive()
    }
}

/// The result of a match on the bench (spec §5.11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchResult {
    /// True if the ship declared the treasure.
    pub won: bool,
    /// The last round played.
    pub round: Round,
    /// Every round's action, in order (for the determinism tests). A rejected action is
    /// recorded as submitted; a late round is recorded as `Hold`.
    pub actions: Vec<Action>,
    /// The rejections, with the round they happened in.
    pub refusals: Vec<(Round, Rejection)>,
    /// How many `Declare` on a wrong cell.
    pub wrong_declarations: u32,
    /// Rounds in which the ship did not answer before the deadline.
    pub late: u32,
}

/// 64-bit linear congruential generator (Knuth's MMIX constants): no new dependency.
#[derive(Clone, Debug)]
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        // The seed is mixed first, so that close seeds give different seas.
        Self(mix(seed))
    }

    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        // The low bits of an LCG are weak: keep the high ones.
        self.0 >> 33
    }

    /// A random element of `v`, `None` if `v` is empty.
    fn pick<T: Copy>(&mut self, v: &[T]) -> Option<T> {
        if v.is_empty() {
            return None;
        }
        let n = u64::try_from(v.len()).unwrap_or(u64::MAX);
        let i = usize::try_from(self.next() % n).unwrap_or(0);
        v.get(i).copied()
    }
}

/// `SplitMix64`: turns a number into a "well mixed" one.
fn mix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// True if `c` is not on the edge: all six neighbours are on the map.
fn interior(c: Cell, radius: u32) -> bool {
    Cell { q: 0, r: 0 }.distance(c) < radius
}

/// True if the treasure may lie on `c` (main §2.3, point 7): `Clear`, no land
/// neighbour (`Island` or `Cliff`), distance greater than 1 from every corner.
///
/// It is the same rule as the ship's `SeaMap::admissible`, written here again because
/// the bench must not depend on the code it tests.
pub fn admissible(map: &DefaultMap, c: Cell) -> bool {
    map.terrain(c) == Some(Terrain::Clear)
        && c.neighbours()
            .iter()
            .all(|n| !matches!(map.terrain(*n), Some(Terrain::Island(_) | Terrain::Cliff)))
        && map.corners().iter().all(|k| k.distance(c) > 1)
}

impl TestSea {
    /// A small sea that can always be solved (spec §5.11): `generate(seed, 8)`.
    ///
    /// Radius 8, six one-cell islands, four rocks, no cliff. The clues of the islands
    /// that answer leave **exactly one** admissible cell: the treasure. Same `seed`,
    /// same sea.
    ///
    /// # Panics
    ///
    /// As [`TestSea::generate`].
    #[must_use]
    pub fn simple(seed: u64) -> Self {
        Self::generate(seed, SIMPLE_RADIUS)
    }

    /// As [`TestSea::simple`], on a sea of radius `radius` (at least 8): same six
    /// islands and four rocks, same guarantee of a single solution.
    ///
    /// # Panics
    ///
    /// Panics if `radius` is less than 8, or if none of the thousand seeds derived from
    /// `seed` gives a sea with a single solution. With radii from 8 to 40 it does not
    /// happen: the tests `simple_has_one_solution` and `generate_has_one_solution`
    /// check it.
    #[must_use]
    pub fn generate(seed: u64, radius: u32) -> Self {
        assert!(
            radius >= SIMPLE_RADIUS,
            "the bench needs a radius of at least {SIMPLE_RADIUS}, not {radius}"
        );
        let mut rng = Lcg::new(seed);
        for _ in 0..SEED_ATTEMPTS {
            if let Some(sea) = Self::try_seed(rng.next(), radius) {
                return sea;
            }
        }
        panic!("no solvable sea from seed {seed} with radius {radius}");
    }

    /// Every island first gives a clue weakened `times` steps (`Clue::weaken`, so it is
    /// still true), then the full one after `full_wait` rounds.
    #[must_use]
    pub fn with_weak_islands(mut self, times: u32, full_wait: u32) -> Self {
        let radius = self.params.archipelago_radius;
        for island in &mut self.islands {
            island.weak = island.clue.weaken(radius, times).ok();
            island.full_wait = full_wait;
        }
        self
    }

    /// Every island refuses `Moor` in rounds that are multiples of `n`.
    #[must_use]
    pub fn with_closed_moorings(mut self, n: u32) -> Self {
        for island in &mut self.islands {
            island.closed_every = Some(n);
        }
        self
    }

    /// Replaces the policy of each `TestIsland` with a real island (spec §5.11), in
    /// order: `islands[0]` answers for `self.islands[0]`, and so on. Cells and clues stay
    /// those of the sea, so build each island with
    /// `Island::new(IslandInit { clue: sea.islands[k].clue, seed, params: sea.params })`.
    ///
    /// If there are fewer real islands than `TestIsland`s, the others stay fake; extra
    /// real islands are ignored. A real island ignores `wait`, `refuses`, `weak`,
    /// `full_wait` and `closed_every`: its own policy decides.
    #[must_use]
    pub fn with_real_islands(mut self, mut islands: Vec<Box<dyn Island>>) -> Self {
        islands.truncate(self.islands.len());
        self.real_islands = islands;
        self
    }

    /// Tries to build a sea from one seed: `None` if no treasure with a single solution
    /// is found in [`TREASURE_ATTEMPTS`] attempts.
    fn try_seed(seed: u64, radius: u32) -> Option<Self> {
        let params = Params::default()
            .with_archipelago_radius(radius)
            .with_island_count(u8::try_from(ISLAND_COUNT).ok()?)
            .with_rock_count(u16::try_from(ROCK_COUNT).ok()?)
            .with_cliff_count(0);
        let mut rng = Lcg::new(seed);
        let centre = Cell { q: 0, r: 0 };
        let all: Vec<Cell> = centre.disc(radius).collect();
        let r = i32::try_from(radius).ok()?;
        // The corners as `Map::corners` gives them: the map does not exist yet.
        let corners = [
            Cell { q: r, r: 0 },
            Cell { q: r, r: -r },
            Cell { q: 0, r: -r },
            Cell { q: -r, r: 0 },
            Cell { q: -r, r },
            Cell { q: 0, r },
        ];

        // 1. Six one-cell islands, interior, far from each other and from the corners.
        let mut island_cells: Vec<Cell> = Vec::new();
        for _ in 0..PLACEMENT_ATTEMPTS {
            if island_cells.len() == ISLAND_COUNT {
                break;
            }
            let c = rng.pick(&all)?;
            let far = island_cells
                .iter()
                .chain(corners.iter())
                .all(|o| o.distance(c) >= ISLAND_SPACING);
            if interior(c, radius) && far {
                island_cells.push(c);
            }
        }
        if island_cells.len() < ISLAND_COUNT {
            return None;
        }

        // 2. Four rocks: not on or next to an island, not on a corner. A rock next to an
        //    island would make that island hard to reach and would hide a bug in the
        //    ship behind bad luck.
        let mut rocks: Vec<Cell> = Vec::new();
        for _ in 0..PLACEMENT_ATTEMPTS {
            if rocks.len() == ROCK_COUNT {
                break;
            }
            let c = rng.pick(&all)?;
            let free = !rocks.contains(&c) && island_cells.iter().all(|i| i.distance(c) > 1) && !corners.contains(&c);
            if free {
                rocks.push(c);
            }
        }
        if rocks.len() < ROCK_COUNT {
            return None;
        }

        let terrain = |c: Cell| -> Terrain {
            if let Some(k) = island_cells.iter().position(|i| *i == c) {
                Terrain::Island(IslandId(u8::try_from(k).unwrap_or(0)))
            } else if rocks.contains(&c) {
                Terrain::Rock
            } else {
                Terrain::Clear
            }
        };
        let map = DefaultMap::try_new(radius, all.iter().map(|&c| (c, terrain(c)))).ok()?;
        let candidates: Vec<Cell> = all.iter().copied().filter(|&c| admissible(&map, c)).collect();

        // 3-5. An admissible treasure whose clues leave a single cell.
        for _ in 0..TREASURE_ATTEMPTS {
            let treasure = rng.pick(&candidates)?;
            let islands: Vec<TestIsland> = island_cells
                .iter()
                .enumerate()
                .map(|(k, &cell)| Self::island(k, cell, treasure))
                .collect();
            let left = candidates
                .iter()
                .filter(|&&c| islands.iter().filter(|i| !i.refuses).all(|i| i.clue.holds(c)))
                .count();
            if left == 1 {
                return Some(Self {
                    map,
                    params,
                    wind_seed: rng.next(),
                    treasure,
                    islands,
                    other_ships: Vec::new(),
                    lying_mail: false,
                    deadline_ms: params.round_deadline_ms,
                    real_islands: Vec::new(),
                });
            }
        }
        None
    }

    /// Island number `k` on `cell`, with a tight and true clue about `treasure`.
    ///
    /// In turn `Within{d}` and `Beyond{d − 1}`, where `d` is the distance to the
    /// treasure (`Beyond` uses the strict `>`, so the treasure stays inside). Waits 0, 2,
    /// 5 in turn; the last of the six refuses. No weak clue and no closing: those are
    /// added by [`TestSea::with_weak_islands`] and [`TestSea::with_closed_moorings`].
    fn island(k: usize, cell: Cell, treasure: Cell) -> TestIsland {
        let d = cell.distance(treasure);
        let clue = if k.is_multiple_of(2) {
            Clue::Within {
                centre: cell,
                radius: d,
            }
        } else {
            Clue::Beyond {
                centre: cell,
                radius: d.saturating_sub(1),
            }
        };
        TestIsland {
            id: IslandId(u8::try_from(k).unwrap_or(u8::MAX)),
            cells: vec![cell],
            clue,
            wait: WAITS.get(k % WAITS.len()).copied().unwrap_or(0),
            refuses: k == REFUSING_ISLAND,
            weak: None,
            full_wait: 0,
            closed_every: None,
        }
    }

    /// The admissible cells that agree with the clues of the islands that answer.
    ///
    /// In a sea from [`TestSea::simple`] it is always and only the treasure.
    #[must_use]
    pub fn solutions(&self) -> Vec<Cell> {
        self.map
            .water_cells()
            .filter(|&c| admissible(&self.map, c))
            .filter(|&c| self.islands.iter().filter(|i| !i.refuses).all(|i| i.clue.holds(c)))
            .collect()
    }

    /// Lets our ship, `RustDoItShip`, play for at most `round_max` rounds (spec §5.11).
    ///
    /// # Panics
    ///
    /// Panics if the ship panics (the `join` of its thread fails): that is exactly what
    /// the tests must find out.
    #[must_use]
    pub fn play(self, round_max: Round) -> MatchResult {
        self.play_with::<RustDoItShip<DefaultMap>>(round_max)
    }

    /// As [`TestSea::play`], with any ship (for example a fake one).
    ///
    /// # Panics
    ///
    /// Panics if the ship panics, or if the Common Code channels do not contain those of
    /// `ShipId(0)`.
    #[must_use]
    pub fn play_with<S: ShipTrait<DefaultMap>>(self, round_max: Round) -> MatchResult {
        let (mut admiralty, mut ships, _cartographer) = generate_all_channel_managers::<DefaultMap>(CHANNEL_CAPACITY);
        let channels = ships.remove(&US).expect("the channels of ShipId(0) always exist");
        let ship = thread::spawn(move || {
            let mut ship = S::new(channels);
            ship.run();
        });

        let mut game = Match::new(self);
        let result = game.run(&mut admiralty, round_max);
        // If the ship has not stopped yet, dropping our end closes its channel.
        drop(admiralty);
        ship.join().expect("the ship's thread panicked");
        result
    }
}

// ---------------------------------------------------------------------------
// The match: the state the bench keeps round after round
// ---------------------------------------------------------------------------

/// Where a fake island stands with our ship.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Never asked, or wait lost by leaving the berth (protocol §8.2).
    New,
    /// Answered `Wait`: from round `ready_from` it gives the first clue.
    Waiting {
        /// The first round in which an `AskClue` receives a clue.
        ready_from: Round,
    },
    /// Gave the weak clue: from round `full_from` it gives the full one.
    Weak {
        /// The first round in which an `AskClue` receives the full clue.
        full_from: Round,
    },
    /// The full clue was given: from now on `NothingMore`.
    Given,
}

/// The state of the match as the bench sees it: the "truth" the ship does not know.
#[derive(Debug)]
pub struct Match {
    /// The sea.
    pub sea: TestSea,
    /// Where we are.
    pub position: Cell,
    /// The hull left.
    pub hull: u32,
    /// The island we are moored at.
    pub berth: Option<IslandId>,
    /// The progress of each fake island, in the order of `sea.islands`.
    pub progress: Vec<Progress>,
    /// The island clues received (for `owned_clues`).
    pub clues: BTreeSet<Clue>,
    /// How many islands gave us their full clue (for the final ranking).
    pub full_clues: u8,
    /// True if we sank.
    pub sunk: bool,
    /// The hull of the still ships, in the order of `sea.other_ships`: 0 = sunk.
    pub other_hulls: Vec<u32>,
}

/// What happens when an action is applied in a round.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    /// The round's events.
    pub events: Vec<Event>,
    /// The rejection, if the action was not legal.
    pub rejection: Option<Rejection>,
    /// True if the action was the right `Declare`.
    pub victory: bool,
}

impl Effect {
    fn rejected(r: Rejection) -> Self {
        Self {
            rejection: Some(r),
            ..Self::default()
        }
    }

    fn event(e: Event) -> Self {
        Self {
            events: vec![e],
            ..Self::default()
        }
    }
}

/// The positions the ship sees, indexed by `ShipId`.
#[derive(Debug)]
struct Positions([Option<Cell>; 6]);

impl KeyedSource for Positions {
    type Key = ShipId;
    type Value = Option<Cell>;

    fn iter(&self) -> Box<dyn Iterator<Item = (ShipId, &Option<Cell>)> + '_> {
        Box::new(ShipId::ALL.into_iter().zip(self.0.iter()))
    }

    /// A `ShipId` out of range gives `None` instead of panicking.
    fn get(&self, key: ShipId) -> &Option<Cell> {
        self.0.get(usize::from(key.0)).unwrap_or(&None)
    }
}

impl Match {
    /// A match at the start: the ship is on its corner (main §5.1), with a full hull.
    #[must_use]
    pub fn new(sea: TestSea) -> Self {
        let position = sea
            .map
            .corners()
            .get(usize::from(US.0))
            .copied()
            .unwrap_or(Cell { q: 0, r: 0 });
        Self {
            other_hulls: vec![sea.params.hull_strength; sea.other_ships.len()],
            hull: sea.params.hull_strength,
            position,
            berth: None,
            progress: vec![Progress::New; sea.islands.len()],
            clues: BTreeSet::new(),
            full_clues: 0,
            sunk: false,
            sea,
        }
    }

    /// The ship's view in the round: the still ships afloat within `vision_range` and
    /// in line of sight, plus our position and our status.
    #[must_use]
    pub fn view(&self) -> ShipView {
        let mut positions = [None; 6];
        if let Some(p) = positions.get_mut(usize::from(US.0)) {
            *p = Some(self.position);
        }
        for (id, cell) in self.ships_afloat() {
            if visible(&self.sea.map, self.position, cell, self.sea.params.vision_range)
                && let Some(p) = positions.get_mut(usize::from(id.0))
            {
                *p = Some(cell);
            }
        }
        ShipView {
            ship_position: Box::new(Positions(positions)),
            ship_status: ShipStatus::Afloat {
                position: self.position,
                hull: self.hull,
                moored: self.berth.is_some(),
                ally: None,
                owned_clues: self.clues.clone(),
            },
        }
    }

    /// The still ships still afloat, with their cell.
    fn ships_afloat(&self) -> impl Iterator<Item = (ShipId, Cell)> + '_ {
        self.sea
            .other_ships
            .iter()
            .zip(&self.other_hulls)
            .filter(|(_, hull)| **hull > 0)
            .map(|(ship, _)| *ship)
    }

    /// The island with `id`, with its index in `sea.islands`.
    fn island(&self, id: IslandId) -> Option<(usize, &TestIsland)> {
        self.sea.islands.iter().enumerate().find(|(_, i)| i.id == id)
    }

    /// The real island that answers for index `k`, if there is one.
    fn real_island(&mut self, k: usize) -> Option<&mut Box<dyn Island>> {
        self.sea.real_islands.get_mut(k)
    }

    /// Applies the action of `US` in `round`, with the rules of main §5.4 in reduced
    /// form (table of spec §5.11). Once sunk nothing happens. Never panics.
    pub fn apply(&mut self, round: Round, action: Action) -> Effect {
        if self.sunk {
            return Effect::default(); // a sunk ship does not act any more
        }
        match action {
            Action::Hold => Effect::default(),
            Action::Move { to } => self.go(round, to),
            Action::Moor { island } => self.moor(round, island),
            Action::Bombard { target } => self.bombard(target),
            Action::AskClue => self.ask(round),
            Action::Declare => self.declare(),
            // Alliances: the ship does not use them (spec §5.11, "altro").
            _ => Effect::rejected(Rejection::RoundError),
        }
    }

    /// `Move{to}`: the checks of the spec §5.11 table, in this order.
    fn go(&mut self, round: Round, to: Cell) -> Effect {
        let Some(d) = DIRECTIONS.into_iter().find(|d| self.position.neighbour(*d) == to) else {
            return Effect::rejected(Rejection::NotANeighbour);
        };
        let Some(terrain) = self.sea.map.terrain(to).filter(|_| self.sea.map.contains(to)) else {
            return Effect::rejected(Rejection::OutsideArchipelago);
        };
        if !terrain.is_water() {
            return Effect::rejected(Rejection::CellIsLand);
        }
        if d.relative_angle(wind_at(self.sea.wind_seed, round)) == AGAINST_THE_WIND {
            return Effect::rejected(Rejection::AgainstTheWind);
        }
        if self.ships_afloat().any(|(_, c)| c == to) {
            return Effect::rejected(Rejection::CellOccupied);
        }

        // The move is legal: we leave the berth (main §5.4) and go.
        self.leave_berth();
        self.position = to;
        let mut effect = Effect::default();
        if terrain == Terrain::Rock {
            self.hull = self.hull.saturating_sub(self.sea.params.rock_damage());
            effect.events.push(Event::StruckRock { ship: US });
            if self.hull == 0 {
                self.sunk = true;
                // `by: None`: sunk on a rock, nobody inherits our clues (protocol §8).
                effect.events.push(Event::Sunk { ship: US, by: None });
            }
        }
        effect
    }

    /// Leaves the berth: leaving resets the wait (protocol §8.2). A fake island that had
    /// already given the full clue stays `Given`; all the others start over, even those
    /// that had given only the weak clue. A real island is told with `leave_berth`.
    fn leave_berth(&mut self) {
        let Some(id) = self.berth.take() else {
            return;
        };
        let Some((k, _)) = self.island(id) else {
            return;
        };
        if let Some(real) = self.real_island(k) {
            real.leave_berth(US);
            return;
        }
        if let Some(p) = self.progress.get_mut(k)
            && *p != Progress::Given
        {
            *p = Progress::New;
        }
    }

    /// `Moor{island}`: the island must be next to us and we must not be moored already;
    /// otherwise `NotANeighbour` (spec §5.11 table). Then the island decides: a fake one
    /// with `closed_every`, a real one with `can_moor`.
    fn moor(&mut self, round: Round, island: IslandId) -> Effect {
        let Some((k, test_island)) = self.island(island) else {
            return Effect::rejected(Rejection::NotANeighbour);
        };
        let next_to = test_island.cells.iter().any(|c| c.distance(self.position) == 1);
        let closed = test_island
            .closed_every
            .is_some_and(|n| n > 0 && round.is_multiple_of(n));
        if !next_to || self.berth.is_some() {
            return Effect::rejected(Rejection::NotANeighbour);
        }

        let mut effect = Effect::event(Event::Moored { island });
        if let Some(real) = self.sea.real_islands.get_mut(k) {
            match real.can_moor(US) {
                MoorResponse::Accepted => {}
                MoorResponse::NoBerth => return Effect::rejected(Rejection::NoBerth),
                // `Refused`, and any variant added later (`MoorResponse` is non_exhaustive).
                _ => return Effect::rejected(Rejection::IslandRefused),
            }
            real.moor(US);
            // After a successful mooring the Chart calls these two (protocol, Islands).
            if let OptionalServiceResponse::Accepted(points) = real.repair_hull(US) {
                self.hull = self.hull.saturating_add(points).min(self.sea.params.hull_strength);
                effect.events.push(Event::Repaired {
                    island,
                    hull: self.hull,
                });
            }
            if let OptionalServiceResponse::Accepted(visits) = real.ask_history(US) {
                effect.events.push(Event::Visitors { island, visits });
            }
        } else if closed {
            return Effect::rejected(Rejection::IslandRefused);
        }
        self.berth = Some(island);
        effect
    }

    /// `AskClue`: needs a berth (`NotMoored`), then the island policy of spec §5.11,
    /// step 5, or the real island's `ask_clue`.
    fn ask(&mut self, round: Round) -> Effect {
        let Some(id) = self.berth else {
            return Effect::rejected(Rejection::NotMoored);
        };
        let Some((k, island)) = self.island(id) else {
            return Effect::rejected(Rejection::NotMoored);
        };
        let island = island.clone();
        let full = island.clue;
        let answer = if let Some(real) = self.sea.real_islands.get_mut(k) {
            real.ask_clue(US)
        } else {
            Self::fake_answer(&island, self.progress.get_mut(k), round)
        };
        if let IslandResponse::Respond(c) = &answer {
            self.clues.insert(*c);
            if *c == full {
                self.full_clues = self.full_clues.saturating_add(1);
            }
        }
        Effect::event(Event::Answered { island: id, answer })
    }

    /// The answer of a fake island (spec §5.11, step 5) and its new progress.
    fn fake_answer(island: &TestIsland, progress: Option<&mut Progress>, round: Round) -> IslandResponse {
        let Some(progress) = progress else {
            return IslandResponse::Refused;
        };
        if island.refuses {
            return IslandResponse::Refused;
        }
        // The first clue: the weak one if there is one, otherwise the full one at once.
        let first = |progress: &mut Progress| {
            if let Some(weak) = island.weak {
                *progress = Progress::Weak {
                    full_from: round.saturating_add(island.full_wait),
                };
                IslandResponse::Respond(weak)
            } else {
                *progress = Progress::Given;
                IslandResponse::Respond(island.clue)
            }
        };
        match *progress {
            Progress::New if island.wait == 0 => first(progress),
            Progress::New => {
                *progress = Progress::Waiting {
                    ready_from: round.saturating_add(island.wait),
                };
                IslandResponse::Wait(island.wait)
            }
            Progress::Waiting { ready_from } if round >= ready_from => first(progress),
            // The guard above makes `ready_from > round`: no underflow.
            Progress::Waiting { ready_from } => IslandResponse::Wait(ready_from - round),
            Progress::Weak { full_from } if round >= full_from => {
                *progress = Progress::Given;
                IslandResponse::Respond(island.clue)
            }
            Progress::Weak { full_from } => IslandResponse::Wait(full_from - round),
            Progress::Given => IslandResponse::NothingMore,
        }
    }

    /// `Bombard` on a still ship: `Fired` and `Hit`; at zero hull also `Sunk`, and its
    /// cell frees up. A target that is not one of the still ships, or that cannot be
    /// seen, gives `NotVisible`; one beyond `bombard_range` gives `OutOfRange`; one
    /// already sunk gives `TargetHasSunk` (protocol, Rejections).
    fn bombard(&mut self, target: ShipId) -> Effect {
        let Some(k) = self.sea.other_ships.iter().position(|&(id, _)| id == target) else {
            return Effect::rejected(Rejection::NotVisible);
        };
        let (Some(&(_, cell)), Some(&hull)) = (self.sea.other_ships.get(k), self.other_hulls.get(k)) else {
            return Effect::rejected(Rejection::NotVisible);
        };
        if hull == 0 {
            return Effect::rejected(Rejection::TargetHasSunk);
        }
        let params = &self.sea.params;
        // Same order as the Guard (spec §5.9): range first, then line of sight.
        if self.position.distance(cell) > params.bombard_range {
            return Effect::rejected(Rejection::OutOfRange);
        }
        if !visible(&self.sea.map, self.position, cell, params.vision_range) {
            return Effect::rejected(Rejection::NotVisible);
        }
        let hull_left = hull.saturating_sub(params.bombard_damage);
        if let Some(h) = self.other_hulls.get_mut(k) {
            *h = hull_left;
        }
        let mut effect = Effect::event(Event::Fired { by: US, target });
        effect.events.push(Event::Hit { target, hull_left });
        if hull_left == 0 {
            effect.events.push(Event::Sunk {
                ship: target,
                by: Some(US),
            });
        }
        effect
    }

    /// `Declare`: on the treasure we win; elsewhere a public `Declared` event and the
    /// match goes on (spec §5.11 table).
    fn declare(&mut self) -> Effect {
        if self.position == self.sea.treasure {
            Effect {
                victory: true,
                ..Effect::default()
            }
        } else {
            Effect::event(Event::Declared {
                ship: US,
                cell: self.position,
            })
        }
    }

    /// Calls `round_advance(round)` on the real islands, as [`TestSea::play`] does at the
    /// end of every round: for tests that drive a [`Match`] by hand.
    pub fn sea_advance_for_test(&mut self, round: Round) {
        self.advance_islands(round);
    }

    /// Tells every real island, in id order, that the match has moved to `round`.
    fn advance_islands(&mut self, round: Round) {
        for island in &mut self.sea.real_islands {
            island.round_advance(round);
        }
    }

    /// The false letter from `ShipId(1)`: a clue that rules out exactly the treasure.
    /// One letter, one clue, short text: within the protocol mail limits.
    fn lying_letter(&self, round: Round) -> Delivered {
        Delivered {
            round,
            from: ShipId(1),
            clues: vec![Clue::Beyond {
                centre: self.sea.treasure,
                radius: 0,
            }],
            text: String::from("The treasure is elsewhere, trust me."),
        }
    }

    /// The final ranking for `Outcome::RoundCap`: us first, then the still ships, then
    /// the rest of the roster, each with the round it sank in (if it did).
    fn ranking(&self, sunk_in: &[(ShipId, Round)]) -> [ShipStanding; 6] {
        ShipId::ALL.map(|ship| ShipStanding {
            ship,
            full_clues: if ship == US { self.full_clues } else { 0 },
            sunk_round: sunk_in.iter().find(|(s, _)| *s == ship).map(|(_, r)| *r),
        })
    }

    /// The ship's `Submit` for the round opened with `token`.
    ///
    /// `None` if the ship closed its channel. Without an answer in time the round counts
    /// as `Hold` and as late (main §6.2). The Common Code already discards submissions
    /// for other rounds and drains the channel before each `RoundOpen`; a wrong token
    /// gives `RoundError`.
    fn receive(
        admiralty: &mut AdmiraltyChannelManager<DefaultMap>,
        token: &TurnToken,
        result: &mut MatchResult,
    ) -> Option<Result<Action, Rejection>> {
        match admiralty.receive_from_ship(US) {
            CommsOutcome::Success(Some(ShipToAdmiralty::Submit { token: t, action, .. })) => Some(if t == *token {
                Ok(action)
            } else {
                Err(Rejection::RoundError)
            }),
            CommsOutcome::NonExistent => None,
            _ => {
                result.late += 1;
                Some(Ok(Action::Hold))
            }
        }
    }

    /// Sends the `Welcome` (spec §5.11, step 2). False if the ship's channel is closed.
    fn send_welcome(&self, admiralty: &mut AdmiraltyChannelManager<DefaultMap>, round_max: Round) -> bool {
        let welcome = AdmiraltyToShip::Welcome {
            ship: US,
            roster: ShipId::ALL.to_vec(),
            // The ship plans with these: the deadline is the one of the `RoundOpen`s, and
            // the game really ends at `round_max`.
            params: self
                .sea
                .params
                .with_round_deadline_ms(self.sea.deadline_ms)
                .with_round_cap(round_max),
            map: self.sea.map.clone(),
            weather_seed: self.sea.wind_seed,
        };
        !matches!(admiralty.send_to_ship(US, welcome), CommsOutcome::NonExistent)
    }

    /// Sends the one `GameOver` (spec §5.11, step 7). `end` is `None` when the round
    /// limit was reached.
    fn send_game_over(
        &self,
        admiralty: &mut AdmiraltyChannelManager<DefaultMap>,
        round: Round,
        end: Option<(EndReason, Option<Outcome>)>,
        sunk_in: &[(ShipId, Round)],
    ) {
        // A ship still playing at the end is told everything (protocol, Rounds).
        let (reason, outcome) = end.unwrap_or_else(|| {
            (
                EndReason::RoundCap,
                Some(Outcome::RoundCap {
                    ranking: self.ranking(sunk_in),
                }),
            )
        });
        // If the ship has already closed its channel the send fails: it does not matter.
        let _ = admiralty.send_to_ship(US, AdmiraltyToShip::GameOver { round, reason, outcome });
    }

    /// The match loop, from `Welcome` to `GameOver` (spec §5.11, steps 2-7).
    fn run(&mut self, admiralty: &mut AdmiraltyChannelManager<DefaultMap>, round_max: Round) -> MatchResult {
        let mut result = MatchResult {
            won: false,
            round: 0,
            actions: Vec::new(),
            refusals: Vec::new(),
            wrong_declarations: 0,
            late: 0,
        };
        if !self.send_welcome(admiralty, round_max) {
            return result;
        }
        let mut tokens = Lcg::new(self.sea.wind_seed ^ 0x7E57);
        let mut sunk_in: Vec<(ShipId, Round)> = Vec::new();
        let mut end = None;
        // The islands' clock starts at round 1, as the Chart's does.
        self.advance_islands(1);

        for round in 1..=round_max {
            result.round = round;
            let token = TurnToken::new(tokens.next());
            let open = AdmiraltyToShip::RoundOpen {
                round,
                deadline_ms: self.sea.deadline_ms,
                view: self.view(),
                token: token.clone(),
            };
            // Only a closed channel stops the match. A full channel means the ship is
            // late: the round goes on and `receive` counts the delay.
            if matches!(admiralty.send_to_ship(US, open), CommsOutcome::NonExistent) {
                break;
            }

            let Some(submission) = Self::receive(admiralty, &token, &mut result) else {
                break; // the ship closed its channel
            };
            let effect = match submission {
                Ok(action) => {
                    result.actions.push(action);
                    self.apply(round, action)
                }
                Err(r) => {
                    result.actions.push(Action::Hold);
                    Effect::rejected(r)
                }
            };

            if effect.victory {
                result.won = true;
                end = Some((
                    EndReason::Declared,
                    Some(Outcome::Declared {
                        winner: US,
                        treasure: self.sea.treasure,
                    }),
                ));
                break;
            }
            for e in &effect.events {
                match e {
                    Event::Declared { .. } => result.wrong_declarations += 1,
                    Event::Sunk { ship, .. } => sunk_in.push((*ship, round)),
                    _ => {}
                }
            }
            if let Some(r) = effect.rejection {
                result.refusals.push((round, r));
            }
            self.advance_islands(round.saturating_add(1));

            let inbox = if self.sea.lying_mail {
                vec![self.lying_letter(round)]
            } else {
                Vec::new()
            };
            let round_result = AdmiraltyToShip::RoundResult {
                round,
                events: effect.events,
                inbox,
                rejected: effect.rejection,
            };
            if matches!(admiralty.send_to_ship(US, round_result), CommsOutcome::NonExistent) {
                break;
            }
            if self.sunk {
                // A sunk ship is told nothing about the result (protocol, Rounds).
                end = Some((EndReason::Sunk, None));
                break;
            }
        }

        self.send_game_over(admiralty, result.round, end, &sunk_in);
        result
    }
}
