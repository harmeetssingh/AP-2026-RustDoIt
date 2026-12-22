//! More tests of PU, from the simplest situations to the hardest:
//! 1. first steps (a new Island, one Ship);
//! 2. berths and pauses;
//! 3. waits and mood;
//! 4. the Clue, level by level, for every kind of Clue;
//! 5. repairs and history;
//! 6. odd calls (out of order, extreme values) that must never panic;
//! 7. whole games and property tests against a model of the rules.

use std::collections::{BTreeMap, BTreeSet};

use common::clues::{Axis, Bound};
use common::geometry::Cell;
use common::islandtrait::island::{Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse};
use common::islandtrait::types::{Clue, Params, Round, ShipId};
use proptest::prelude::*;
use rustdoit_gill_islands::pu::{
    BERTHS, HISTORY_VISITS, MAX_PAUSE, MIN_PAUSE, Mood, NAME, Pu, REPAIR_POINTS, REPAIR_VISITS, ROUNDS_PER_LEVEL,
    START_LEVEL,
};

const RADIUS: u32 = 12;
/// `max(1, RADIUS / 6)`.
const STEP: u32 = 2;
/// Longest wait of any mood.
const MAX_WAIT: u32 = 3;

const A: ShipId = ShipId(0);
const B: ShipId = ShipId(1);
const C: ShipId = ShipId(2);

fn within() -> Clue {
    Clue::Within {
        centre: Cell { q: 2, r: -1 },
        radius: 3,
    }
}

fn pu_full(clue: Clue, seed: u64, radius: u32) -> Pu {
    Pu::new(IslandInit {
        clue,
        seed,
        params: Params::default().with_archipelago_radius(radius),
    })
}

fn pu_with(clue: Clue, seed: u64) -> Pu {
    pu_full(clue, seed, RADIUS)
}

fn pu(seed: u64) -> Pu {
    pu_with(within(), seed)
}

/// Same variant, and holds on every cell of the disc where the original holds.
fn valid_weakening(original: Clue, given: Clue, radius: u32) -> bool {
    std::mem::discriminant(&original) == std::mem::discriminant(&given)
        && Cell { q: 0, r: 0 }
            .disc(radius)
            .all(|c| !original.holds(c) || given.holds(c))
}

/// The game clock: every tick calls `round_advance` with the next round.
struct Clock(Round);

impl Clock {
    fn new() -> Self {
        Clock(1)
    }
    fn tick(&mut self, p: &mut Pu) {
        self.0 += 1;
        p.round_advance(self.0);
    }
    fn ticks(&mut self, p: &mut Pu, n: u32) {
        for _ in 0..n {
            self.tick(p);
        }
    }
    /// Ticks until `ship` may moor, then moors it.
    fn moor(&mut self, p: &mut Pu, ship: ShipId) {
        while p.can_moor(ship) != MoorResponse::Accepted {
            self.tick(p);
        }
        p.moor(ship);
        assert!(p.is_moored(ship));
    }
}

/// Asks, waits as told, asks again; returns the final answer and the level
/// read just before the Clue was handed over.
fn ask_until_answer(p: &mut Pu, clock: &mut Clock, ship: ShipId) -> (IslandResponse, u32) {
    loop {
        let level = p.level(ship);
        match p.ask_clue(ship) {
            IslandResponse::Wait(n) => clock.ticks(p, n),
            other => return (other, level),
        }
    }
}

/// One full visit: moor, get the answer, leave.
fn visit(p: &mut Pu, clock: &mut Clock, ship: ShipId) -> (IslandResponse, u32) {
    clock.moor(p, ship);
    let out = ask_until_answer(p, clock, ship);
    p.leave_berth(ship);
    out
}

/// A seed whose first mood is `mood`.
fn seed_with_mood(mood: Mood) -> u64 {
    (0..1000).find(|&s| pu(s).mood() == mood).unwrap()
}

// ===========================================================================
// 1. First steps
// ===========================================================================

#[test]
fn the_name_says_who_she_is() {
    assert!(NAME.contains("PU"));
    assert!(NAME.contains("Rust Do It"));
}

#[test]
fn the_constants_are_the_agreed_ones() {
    assert_eq!(BERTHS, 2);
    assert_eq!(START_LEVEL, 3);
    assert_eq!(ROUNDS_PER_LEVEL, 5);
    assert_eq!((MIN_PAUSE, MAX_PAUSE), (2, 4));
    assert_eq!((REPAIR_VISITS, REPAIR_POINTS), (3, 1));
    assert_eq!(HISTORY_VISITS, 5);
}

#[test]
fn mood_wait_ranges_are_as_documented() {
    assert_eq!(Mood::Good.wait_range(), (1, 1));
    assert_eq!(Mood::Normal.wait_range(), (1, 2));
    assert_eq!(Mood::Grumpy.wait_range(), (2, 3));
    for m in [Mood::Good, Mood::Normal, Mood::Grumpy] {
        let (lo, hi) = m.wait_range();
        assert!(lo >= 1 && lo <= hi && hi <= MAX_WAIT, "{m:?}");
    }
}

#[test]
fn a_new_island_is_empty() {
    let p = pu(0);
    for s in 0..6 {
        let s = ShipId(s);
        assert!(!p.is_moored(s));
        assert_eq!(p.visits(s), 0);
        assert_eq!(p.remaining_wait(s), None);
        assert!(p.has_more_to_offer(s));
        assert_eq!(p.can_moor(s), MoorResponse::Accepted);
    }
}

#[test]
fn an_unknown_ship_is_at_the_start_level() {
    assert_eq!(pu(0).level(ShipId(4)), START_LEVEL);
}

#[test]
fn mooring_registers_one_visit() {
    let mut p = pu(1);
    p.moor(A);
    assert!(p.is_moored(A));
    assert_eq!(p.visits(A), 1);
}

#[test]
fn mooring_twice_without_leaving_is_still_one_visit() {
    let mut p = pu(1);
    p.moor(A);
    p.moor(A);
    p.moor(A);
    assert_eq!(p.visits(A), 1);
}

#[test]
fn there_is_no_wait_before_asking() {
    let mut p = pu(2);
    p.moor(A);
    assert_eq!(p.remaining_wait(A), None);
}

#[test]
fn the_first_answer_is_always_a_wait() {
    for seed in 0..200 {
        let mut p = pu(seed);
        p.moor(A);
        assert!(
            matches!(p.ask_clue(A), IslandResponse::Wait(n) if (1..=MAX_WAIT).contains(&n)),
            "seed {seed}"
        );
    }
}

#[test]
fn asking_again_before_the_end_of_the_wait_repeats_the_same_wait() {
    let mut p = pu(seed_with_mood(Mood::Grumpy));
    p.moor(A);
    let IslandResponse::Wait(n) = p.ask_clue(A) else {
        panic!()
    };
    for _ in 0..5 {
        assert_eq!(p.ask_clue(A), IslandResponse::Wait(n));
    }
}

#[test]
fn a_clone_behaves_exactly_like_the_original() {
    let mut a = pu(77);
    let mut clock = Clock::new();
    a.moor(A);
    let _ = a.ask_clue(A);
    let mut b = a.clone();
    for r in 2..40 {
        a.round_advance(r);
        b.round_advance(r);
        assert_eq!(a.ask_clue(A), b.ask_clue(A));
        assert_eq!(a.mood(), b.mood());
    }
    clock.tick(&mut a);
}

// ===========================================================================
// 2. Berths and pauses
// ===========================================================================

#[test]
fn leaving_frees_the_berth_for_someone_else() {
    let mut p = pu(3);
    p.moor(A);
    p.moor(B);
    assert_eq!(p.can_moor(C), MoorResponse::NoBerth);
    p.leave_berth(A);
    assert_eq!(p.can_moor(C), MoorResponse::Accepted);
    p.moor(C);
    assert!(p.is_moored(C));
}

#[test]
fn a_ship_in_its_pause_is_refused_even_when_berths_are_full() {
    let mut p = pu(3);
    p.moor(A);
    p.leave_berth(A);
    p.moor(B);
    p.moor(C);
    assert_eq!(p.can_moor(A), MoorResponse::Refused, "the pause comes first");
}

#[test]
fn the_pause_concerns_only_the_ship_that_left() {
    let mut p = pu(4);
    p.moor(A);
    p.leave_berth(A);
    assert_eq!(p.can_moor(A), MoorResponse::Refused);
    assert_eq!(p.can_moor(B), MoorResponse::Accepted);
    assert_eq!(p.can_moor(C), MoorResponse::Accepted);
}

#[test]
fn leaving_without_being_moored_starts_no_pause() {
    let mut p = pu(5);
    p.leave_berth(A);
    assert_eq!(p.can_moor(A), MoorResponse::Accepted);
    assert_eq!(p.visits(A), 0);
}

#[test]
fn the_pause_is_counted_from_the_round_of_departure() {
    for seed in 0..30 {
        let mut p = pu(seed);
        let mut clock = Clock::new();
        clock.ticks(&mut p, 10);
        p.moor(A);
        clock.ticks(&mut p, 7);
        p.leave_berth(A);
        let left_at = clock.0;
        clock.moor(&mut p, A);
        let pause = clock.0 - left_at;
        assert!((MIN_PAUSE..=MAX_PAUSE).contains(&pause), "seed {seed}: {pause}");
    }
}

#[test]
fn every_departure_draws_a_new_pause() {
    let mut p = pu(6);
    let mut clock = Clock::new();
    let mut pauses = BTreeSet::new();
    for _ in 0..40 {
        clock.moor(&mut p, A);
        p.leave_berth(A);
        let left = clock.0;
        clock.moor(&mut p, A);
        pauses.insert(clock.0 - left);
        p.leave_berth(A);
    }
    assert_eq!(pauses, (MIN_PAUSE..=MAX_PAUSE).collect(), "every pause length shows up");
}

#[test]
fn a_refused_moor_is_not_registered() {
    let mut p = pu(7);
    p.moor(A);
    p.leave_berth(A);
    p.moor(A); // the Chart broke the precondition
    assert!(!p.is_moored(A));
    assert_eq!(p.visits(A), 1);
}

#[test]
fn six_ships_take_turns_on_two_berths() {
    let mut p = pu(8);
    let mut clock = Clock::new();
    for round in 0..30u8 {
        let ship = ShipId(round % 6);
        if p.can_moor(ship) == MoorResponse::Accepted && !p.is_moored(ship) {
            p.moor(ship);
        }
        let moored: Vec<ShipId> = (0..6).map(ShipId).filter(|s| p.is_moored(*s)).collect();
        assert!(moored.len() <= BERTHS);
        if moored.len() == BERTHS {
            p.leave_berth(moored[0]);
        }
        clock.tick(&mut p);
    }
}

#[test]
fn ship_ids_outside_zero_to_five_work_too() {
    let mut p = pu(9);
    let s = ShipId(250);
    p.moor(s);
    assert!(p.is_moored(s));
    assert!(matches!(p.ask_clue(s), IslandResponse::Wait(_)));
}

// ===========================================================================
// 3. Waits and mood
// ===========================================================================

#[test]
fn a_good_mood_means_a_one_round_wait() {
    let mut p = pu(seed_with_mood(Mood::Good));
    p.moor(A);
    assert_eq!(p.ask_clue(A), IslandResponse::Wait(1));
}

#[test]
fn a_grumpy_mood_means_at_least_two_rounds() {
    let mut p = pu(seed_with_mood(Mood::Grumpy));
    p.moor(A);
    assert!(matches!(p.ask_clue(A), IslandResponse::Wait(n) if n >= 2));
}

#[test]
fn every_wait_length_shows_up_across_seeds() {
    let waits: BTreeSet<u32> = (0..300)
        .filter_map(|s| {
            let mut p = pu(s);
            p.moor(A);
            match p.ask_clue(A) {
                IslandResponse::Wait(n) => Some(n),
                _ => None,
            }
        })
        .collect();
    assert_eq!(waits, BTreeSet::from([1, 2, 3]));
}

#[test]
fn moods_are_roughly_balanced_over_a_long_game() {
    let mut p = pu(10);
    let mut count: BTreeMap<String, u32> = BTreeMap::new();
    for r in 2..3002 {
        *count.entry(format!("{:?}", p.mood())).or_default() += 1;
        p.round_advance(r);
    }
    assert_eq!(count.len(), 3);
    for (m, n) in count {
        assert!(n > 700, "{m} only {n} times out of 3000");
    }
}

#[test]
fn the_same_seed_gives_the_same_moods_and_another_seed_does_not() {
    let moods = |seed| {
        let mut p = pu(seed);
        (2..60)
            .map(|r| {
                p.round_advance(r);
                p.mood()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(moods(42), moods(42));
    assert_ne!(moods(42), moods(43));
}

#[test]
fn two_ships_wait_independently() {
    let mut p = pu(11);
    let mut clock = Clock::new();
    p.moor(A);
    let IslandResponse::Wait(na) = p.ask_clue(A) else {
        panic!()
    };
    clock.tick(&mut p);
    p.moor(B);
    let IslandResponse::Wait(nb) = p.ask_clue(B) else {
        panic!()
    };
    assert_eq!(p.remaining_wait(A), Some(na - 1));
    assert_eq!(p.remaining_wait(B), Some(nb));
    clock.ticks(&mut p, MAX_WAIT);
    assert_eq!(p.remaining_wait(A), Some(0));
    assert_eq!(p.remaining_wait(B), Some(0));
}

#[test]
fn another_ship_leaving_does_not_touch_my_wait() {
    let mut p = pu(12);
    p.moor(A);
    p.moor(B);
    let IslandResponse::Wait(n) = p.ask_clue(A) else {
        panic!()
    };
    let _ = p.ask_clue(B);
    p.leave_berth(B);
    assert_eq!(p.remaining_wait(A), Some(n));
}

#[test]
fn the_wait_never_goes_below_zero() {
    let mut p = pu(13);
    let mut clock = Clock::new();
    p.moor(A);
    let _ = p.ask_clue(A);
    clock.ticks(&mut p, 50);
    assert_eq!(p.remaining_wait(A), Some(0));
}

#[test]
fn remaining_wait_is_none_after_leaving_and_after_the_clue() {
    let mut p = pu(14);
    let mut clock = Clock::new();
    p.moor(A);
    let _ = ask_until_answer(&mut p, &mut clock, A);
    assert_eq!(p.remaining_wait(A), None, "no wait after the Clue");
    p.leave_berth(A);
    clock.moor(&mut p, A);
    let _ = p.ask_clue(A);
    p.leave_berth(A);
    assert_eq!(p.remaining_wait(A), None, "no wait once gone");
}

#[test]
fn one_round_advance_is_one_round_of_waiting_even_if_rounds_jump() {
    let mut p = pu(seed_with_mood(Mood::Grumpy));
    p.moor(A);
    let IslandResponse::Wait(n) = p.ask_clue(A) else {
        panic!()
    };
    p.round_advance(100);
    assert_eq!(p.remaining_wait(A), Some(n - 1));
}

// ===========================================================================
// 4. The Clue, level by level
// ===========================================================================

#[test]
fn the_level_drops_every_five_rounds_from_the_first_visit() {
    let mut p = pu(15);
    let mut clock = Clock::new();
    p.moor(A);
    for elapsed in 0..=25 {
        let expected = START_LEVEL.saturating_sub(elapsed / ROUNDS_PER_LEVEL);
        assert_eq!(p.level(A), expected, "after {elapsed} rounds");
        clock.tick(&mut p);
    }
}

#[test]
fn time_counts_from_the_first_visit_not_the_latest() {
    let mut p = pu(16);
    let mut clock = Clock::new();
    p.moor(A);
    p.leave_berth(A);
    clock.ticks(&mut p, 2 * ROUNDS_PER_LEVEL);
    clock.moor(&mut p, A);
    assert_eq!(p.level(A), START_LEVEL - 2);
}

#[test]
fn time_is_per_ship_a_late_ship_starts_vague() {
    let mut p = pu(17);
    let mut clock = Clock::new();
    p.moor(A);
    clock.ticks(&mut p, 100);
    p.moor(B);
    assert_eq!(p.level(A), 0);
    assert_eq!(p.level(B), START_LEVEL);
}

#[test]
fn within_is_weakened_by_exactly_level_times_step() {
    for seed in 0..10 {
        let mut p = pu(seed);
        let mut clock = Clock::new();
        loop {
            let (answer, level) = visit(&mut p, &mut clock, A);
            match answer {
                IslandResponse::Respond(Clue::Within { centre, radius }) => {
                    assert_eq!(centre, Cell { q: 2, r: -1 }, "same centre");
                    assert_eq!(radius, 3 + level * STEP, "level {level}");
                }
                IslandResponse::NothingMore => break,
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn beyond_shrinks_its_radius_and_saturates_at_zero() {
    let original = Clue::Beyond {
        centre: Cell { q: 0, r: 0 },
        radius: 5,
    };
    let mut p = pu_with(original, 1);
    let mut clock = Clock::new();
    loop {
        let (answer, level) = visit(&mut p, &mut clock, A);
        match answer {
            IslandResponse::Respond(Clue::Beyond { radius, .. }) => {
                assert_eq!(radius, 5u32.saturating_sub(level * STEP), "level {level}");
            }
            IslandResponse::NothingMore => break,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn half_plane_relaxes_its_bound_on_the_same_axis() {
    for (axis, bound) in [
        (Axis::Q, Bound::AtLeast(2)),
        (Axis::R, Bound::AtMost(-3)),
        (Axis::S, Bound::AtLeast(0)),
    ] {
        let original = Clue::HalfPlane { axis, bound };
        let mut p = pu_with(original, 2);
        let mut clock = Clock::new();
        loop {
            let (answer, level) = visit(&mut p, &mut clock, A);
            match answer {
                IslandResponse::Respond(Clue::HalfPlane { axis: a, bound: b }) => {
                    assert_eq!(a, axis);
                    let shift = i32::try_from(level * STEP).unwrap();
                    let expected = match bound {
                        Bound::AtLeast(n) => Bound::AtLeast(n - shift),
                        Bound::AtMost(n) => Bound::AtMost(n + shift),
                    };
                    assert_eq!(b, expected, "level {level}");
                }
                IslandResponse::NothingMore => break,
                other => panic!("{other:?}"),
            }
        }
    }
}

#[test]
fn nearer_moves_b_away_by_a_factor_of_level_plus_one() {
    let original = Clue::Nearer {
        a: Cell { q: 1, r: 0 },
        b: Cell { q: 2, r: 0 },
    };
    let mut p = pu_with(original, 3);
    let mut clock = Clock::new();
    loop {
        let (answer, level) = visit(&mut p, &mut clock, A);
        match answer {
            IslandResponse::Respond(Clue::Nearer { a, b }) => {
                assert_eq!(a, Cell { q: 1, r: 0 });
                let factor = if level == 0 { 1 } else { level + 1 };
                assert_eq!(
                    b,
                    Cell {
                        q: 1 + i32::try_from(factor).unwrap(),
                        r: 0
                    },
                    "level {level}"
                );
            }
            IslandResponse::NothingMore => break,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_nearer_on_the_edge_that_cannot_be_weakened_is_given_whole() {
    let original = Clue::Nearer {
        a: Cell { q: 9, r: 0 },
        b: Cell { q: 12, r: 0 },
    };
    let mut p = pu_with(original, 4);
    let mut clock = Clock::new();
    let (answer, level) = visit(&mut p, &mut clock, A);
    assert_eq!(level, START_LEVEL);
    assert_eq!(
        answer,
        IslandResponse::Respond(original),
        "every weakening leaves the map"
    );
    assert!(!p.has_more_to_offer(A));
}

#[test]
fn each_visit_brings_a_clue_at_least_as_sharp_as_the_last() {
    for seed in 0..20 {
        let mut p = pu(seed);
        let mut clock = Clock::new();
        let mut last: Option<Clue> = None;
        loop {
            match visit(&mut p, &mut clock, A).0 {
                IslandResponse::Respond(c) => {
                    if let Some(prev) = last {
                        assert!(c == prev || prev.is_weaker_than(c).unwrap(), "{prev:?} then {c:?}");
                    }
                    last = Some(c);
                }
                IslandResponse::NothingMore => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(last, Some(within()));
    }
}

#[test]
fn a_weakened_clue_still_has_more_to_offer() {
    let mut p = pu(18);
    let mut clock = Clock::new();
    let (answer, _) = visit(&mut p, &mut clock, A);
    assert_ne!(answer, IslandResponse::Respond(within()));
    assert!(p.has_more_to_offer(A));
}

#[test]
fn after_the_original_nothing_more_even_in_the_same_visit() {
    let mut p = pu(19);
    let mut clock = Clock::new();
    p.moor(A);
    p.leave_berth(A);
    clock.ticks(&mut p, START_LEVEL * ROUNDS_PER_LEVEL);
    clock.moor(&mut p, A);
    assert_eq!(
        ask_until_answer(&mut p, &mut clock, A).0,
        IslandResponse::Respond(within())
    );
    assert_eq!(
        p.ask_clue(A),
        IslandResponse::NothingMore,
        "not Refused: there is nothing left"
    );
    assert_eq!(p.remaining_wait(A), None);
}

#[test]
fn nothing_more_stays_forever() {
    let mut p = pu(20);
    let mut clock = Clock::new();
    p.moor(A);
    p.leave_berth(A);
    clock.ticks(&mut p, 20);
    let _ = visit(&mut p, &mut clock, A);
    for _ in 0..5 {
        assert_eq!(visit(&mut p, &mut clock, A).0, IslandResponse::NothingMore);
        assert!(!p.has_more_to_offer(A));
    }
}

#[test]
fn a_clue_is_refused_in_the_same_visit_after_a_weakened_one() {
    let mut p = pu(21);
    let mut clock = Clock::new();
    p.moor(A);
    let _ = ask_until_answer(&mut p, &mut clock, A);
    clock.ticks(&mut p, 30);
    assert_eq!(p.ask_clue(A), IslandResponse::Refused, "even 30 rounds later");
}

#[test]
fn two_ships_have_their_own_progress() {
    let mut p = pu(22);
    let mut clock = Clock::new();
    p.moor(A);
    p.leave_berth(A);
    clock.ticks(&mut p, 20);
    assert_eq!(visit(&mut p, &mut clock, A).0, IslandResponse::Respond(within()));
    let (b, level) = visit(&mut p, &mut clock, B);
    assert_eq!(level, START_LEVEL);
    assert_ne!(b, IslandResponse::Respond(within()), "B starts from the beginning");
}

#[test]
fn tiny_and_huge_archipelagos_work() {
    for radius in [0, 1, 2, 5, 6, 40] {
        let clue = Clue::Within {
            centre: Cell { q: 0, r: 0 },
            radius: 0,
        };
        let mut p = pu_full(clue, 5, radius);
        let mut clock = Clock::new();
        let mut got_full = false;
        for _ in 0..20 {
            match visit(&mut p, &mut clock, A).0 {
                IslandResponse::Respond(c) => {
                    assert!(valid_weakening(clue, c, radius));
                    got_full |= c == clue;
                }
                IslandResponse::NothingMore => break,
                other => panic!("{other:?}"),
            }
        }
        assert!(got_full, "radius {radius}");
    }
}

// ===========================================================================
// 5. Repairs and history
// ===========================================================================

#[test]
fn repairs_start_exactly_at_the_third_visit_and_go_on() {
    let mut p = pu(23);
    let mut clock = Clock::new();
    for v in 1..=10 {
        clock.moor(&mut p, A);
        let want = if v >= REPAIR_VISITS {
            OptionalServiceResponse::Accepted(REPAIR_POINTS)
        } else {
            OptionalServiceResponse::Refused
        };
        assert_eq!(p.repair_hull(A), want, "visit {v}");
        p.leave_berth(A);
    }
}

#[test]
fn one_repair_per_visit_even_if_the_chart_asks_every_round() {
    let mut p = pu(23);
    let mut clock = Clock::new();
    for _ in 0..REPAIR_VISITS - 1 {
        let _ = visit(&mut p, &mut clock, A);
    }
    clock.moor(&mut p, A);
    assert_eq!(p.repair_hull(A), OptionalServiceResponse::Accepted(REPAIR_POINTS));
    for _ in 0..10 {
        clock.tick(&mut p);
        assert_eq!(p.repair_hull(A), OptionalServiceResponse::Refused, "same visit");
    }
    p.leave_berth(A);
    clock.moor(&mut p, A);
    assert_eq!(
        p.repair_hull(A),
        OptionalServiceResponse::Accepted(REPAIR_POINTS),
        "a new visit, a new repair"
    );
}

#[test]
fn no_repair_when_not_moored_even_for_a_faithful_ship() {
    let mut p = pu(24);
    let mut clock = Clock::new();
    for _ in 0..REPAIR_VISITS {
        clock.moor(&mut p, A);
        p.leave_berth(A);
    }
    assert_eq!(p.repair_hull(A), OptionalServiceResponse::Refused);
}

#[test]
fn history_starts_exactly_at_the_fifth_visit() {
    let mut p = pu(25);
    let mut clock = Clock::new();
    for v in 1..=7 {
        clock.moor(&mut p, A);
        let answer = p.ask_history(A);
        if v >= HISTORY_VISITS {
            assert!(matches!(answer, OptionalServiceResponse::Accepted(_)), "visit {v}");
        } else {
            assert_eq!(answer, OptionalServiceResponse::Refused, "visit {v}");
        }
        p.leave_berth(A);
    }
}

#[test]
fn history_without_rivals_is_an_empty_map() {
    let mut p = pu(26);
    let mut clock = Clock::new();
    for _ in 0..HISTORY_VISITS {
        clock.moor(&mut p, A);
        p.leave_berth(A);
    }
    clock.moor(&mut p, A);
    assert_eq!(p.ask_history(A), OptionalServiceResponse::Accepted(BTreeMap::new()));
}

#[test]
fn history_lists_moored_and_departed_rivals_but_not_strangers() {
    let mut p = pu(27);
    let mut clock = Clock::new();
    for _ in 0..HISTORY_VISITS {
        clock.moor(&mut p, A);
        p.leave_berth(A);
    }
    clock.moor(&mut p, B);
    let b_round = clock.0;
    p.leave_berth(B);
    clock.moor(&mut p, C);
    let c_round = clock.0;
    clock.moor(&mut p, A);
    let OptionalServiceResponse::Accepted(h) = p.ask_history(A) else {
        panic!()
    };
    assert_eq!(h.get(&B), Some(&vec![b_round]), "departed rival");
    assert_eq!(h.get(&C), Some(&vec![c_round]), "rival still moored");
    assert!(!h.contains_key(&ShipId(5)), "never moored here");
    assert!(!h.contains_key(&A));
}

#[test]
fn a_refused_attempt_is_not_a_visit_in_the_history() {
    let mut p = pu(28);
    let mut clock = Clock::new();
    p.moor(B);
    p.leave_berth(B);
    p.moor(B); // refused: still in its pause
    for _ in 0..HISTORY_VISITS {
        clock.moor(&mut p, A);
        p.leave_berth(A);
    }
    clock.moor(&mut p, A);
    let OptionalServiceResponse::Accepted(h) = p.ask_history(A) else {
        panic!()
    };
    assert_eq!(h.get(&B), Some(&vec![1]));
}

#[test]
fn services_do_not_use_the_random_numbers() {
    let mut a = pu(29);
    let mut b = pu(29);
    let mut ca = Clock::new();
    let mut cb = Clock::new();
    for _ in 0..HISTORY_VISITS {
        ca.moor(&mut a, A);
        a.leave_berth(A);
        cb.moor(&mut b, A);
        b.leave_berth(A);
    }
    ca.moor(&mut a, A);
    cb.moor(&mut b, A);
    for _ in 0..10 {
        let _ = a.repair_hull(A);
        let _ = a.ask_history(A);
        let _ = a.has_more_to_offer(A);
        let _ = a.remaining_wait(A);
    }
    assert_eq!(a.ask_clue(A), b.ask_clue(A));
    for _ in 0..20 {
        ca.tick(&mut a);
        cb.tick(&mut b);
        assert_eq!(a.mood(), b.mood());
    }
}

// ===========================================================================
// 6. Odd calls
// ===========================================================================

#[test]
fn calls_on_a_ship_that_never_came_do_not_panic() {
    let mut p = pu(30);
    let s = ShipId(u8::MAX);
    assert_eq!(p.ask_clue(s), IslandResponse::Refused);
    assert_eq!(p.remaining_wait(s), None);
    assert_eq!(p.repair_hull(s), OptionalServiceResponse::Refused);
    assert_eq!(p.ask_history(s), OptionalServiceResponse::Refused);
    p.leave_berth(s);
    assert!(!p.is_moored(s));
}

#[test]
fn extreme_rounds_do_not_panic() {
    let mut p = pu(31);
    p.moor(A);
    let _ = p.ask_clue(A);
    p.round_advance(u32::MAX);
    assert_eq!(p.level(A), 0);
    p.leave_berth(A);
    // The pause saturates at the last round instead of overflowing, so at
    // round u32::MAX the ship may already come back: no panic, no wrap-around.
    assert_eq!(
        p.can_moor(A),
        MoorResponse::Accepted,
        "the pause saturates, no overflow"
    );
    p.round_advance(0); // a broken Chart going backwards
    let _ = p.can_moor(A);
    let _ = p.level(A);
}

#[test]
fn extreme_seeds_and_clues_do_not_panic() {
    for seed in [0, 1, u64::MAX, u64::MAX / 2] {
        for clue in [
            Clue::Within {
                centre: Cell { q: 0, r: 0 },
                radius: u32::MAX,
            },
            Clue::Beyond {
                centre: Cell { q: 0, r: 0 },
                radius: 0,
            },
            Clue::HalfPlane {
                axis: Axis::Q,
                bound: Bound::AtLeast(i32::MIN),
            },
            Clue::HalfPlane {
                axis: Axis::S,
                bound: Bound::AtMost(i32::MAX),
            },
            Clue::Nearer {
                a: Cell { q: 0, r: 0 },
                b: Cell { q: 0, r: 0 },
            },
        ] {
            let mut p = pu_with(clue, seed);
            let mut clock = Clock::new();
            for _ in 0..6 {
                let _ = visit(&mut p, &mut clock, A);
            }
        }
    }
}

#[test]
fn asking_after_leaving_is_refused() {
    let mut p = pu(32);
    p.moor(A);
    let _ = p.ask_clue(A);
    p.leave_berth(A);
    assert_eq!(p.ask_clue(A), IslandResponse::Refused);
}

#[test]
fn leaving_twice_draws_only_one_pause() {
    let mut a = pu(33);
    let mut b = pu(33);
    a.moor(A);
    b.moor(A);
    a.leave_berth(A);
    a.leave_berth(A);
    b.leave_berth(A);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

// ===========================================================================
// 7. Whole games and property tests
// ===========================================================================

/// Any Clue whose cells are inside the archipelago.
fn arb_clue() -> impl Strategy<Value = Clue> {
    let r = i32::try_from(RADIUS).unwrap();
    let cell = (-r..=r, -r..=r)
        .prop_map(|(q, r)| Cell { q, r })
        .prop_filter("inside", |c| c.distance(Cell { q: 0, r: 0 }) <= RADIUS);
    let axis = prop_oneof![Just(Axis::Q), Just(Axis::R), Just(Axis::S)];
    let bound = prop_oneof![(-r..=r).prop_map(Bound::AtLeast), (-r..=r).prop_map(Bound::AtMost)];
    prop_oneof![
        (cell.clone(), 0..RADIUS).prop_map(|(centre, radius)| Clue::Within { centre, radius }),
        (cell.clone(), 0..RADIUS).prop_map(|(centre, radius)| Clue::Beyond { centre, radius }),
        (axis, bound).prop_map(|(axis, bound)| Clue::HalfPlane { axis, bound }),
        (cell.clone(), cell)
            .prop_filter("distinct", |(a, b)| a != b)
            .prop_map(|(a, b)| Clue::Nearer { a, b }),
    ]
}

#[derive(Debug, Clone, Copy)]
enum Op {
    CanMoor(u8),
    Moor(u8),
    Leave(u8),
    Ask(u8),
    Advance,
    Repair(u8),
    History(u8),
}

fn arb_op() -> impl Strategy<Value = Op> {
    let s = 0u8..6;
    prop_oneof![
        1 => s.clone().prop_map(Op::CanMoor),
        2 => s.clone().prop_map(Op::Moor),
        1 => s.clone().prop_map(Op::Leave),
        3 => s.clone().prop_map(Op::Ask),
        3 => Just(Op::Advance),
        1 => s.clone().prop_map(Op::Repair),
        1 => s.prop_map(Op::History),
    ]
}

/// What the test knows for sure about each Ship, built only from PU's answers.
#[derive(Default)]
struct Model {
    visits: BTreeMap<ShipId, Vec<Round>>,
    wait: BTreeMap<ShipId, u32>,
    full: BTreeSet<ShipId>,
    /// Ships already repaired in their current visit.
    repaired: BTreeSet<ShipId>,
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// A Ship that keeps coming back and waits gets the original, for any
    /// Clue and seed, within the documented bound.
    #[test]
    fn the_original_always_arrives(clue in arb_clue(), seed: u64) {
        let mut p = pu_with(clue, seed);
        let mut clock = Clock::new();
        let mut got = false;
        for _ in 0..30 {
            match visit(&mut p, &mut clock, A).0 {
                IslandResponse::Respond(c) => {
                    prop_assert!(valid_weakening(clue, c, RADIUS), "{:?} -> {:?}", clue, c);
                    if c == clue { got = true; }
                }
                IslandResponse::NothingMore => break,
                other => prop_assert!(false, "unexpected {:?}", other),
            }
        }
        prop_assert!(got);
        // Level 0 after 15 rounds, plus at most one visit (pause + wait) after that.
        prop_assert!(clock.0 <= 1 + START_LEVEL * ROUNDS_PER_LEVEL + 2 * (MAX_PAUSE + MAX_WAIT));
    }

    /// Random calls, checked against a model: waits count down by one per
    /// round, history is exactly the true visits, repairs and history follow
    /// the visit thresholds, `has_more_to_offer` is false exactly after the original.
    #[test]
    fn answers_match_the_model(clue in arb_clue(), seed: u64, ops in prop::collection::vec(arb_op(), 0..250)) {
        let mut p = pu_with(clue, seed);
        let mut m = Model::default();
        let mut round: Round = 1;
        for op in ops {
            match op {
                Op::CanMoor(s) => { let _ = p.can_moor(ShipId(s)); }
                Op::Moor(s) => {
                    let s = ShipId(s);
                    let was = p.is_moored(s);
                    let ok = p.can_moor(s) == MoorResponse::Accepted;
                    p.moor(s);
                    prop_assert_eq!(p.is_moored(s), was || ok);
                    if !was && ok {
                        m.visits.entry(s).or_default().push(round);
                        m.wait.remove(&s);
                        m.repaired.remove(&s);
                    }
                }
                Op::Leave(s) => {
                    p.leave_berth(ShipId(s));
                    m.wait.remove(&ShipId(s));
                    prop_assert!(!p.is_moored(ShipId(s)));
                }
                Op::Ask(s) => {
                    let s = ShipId(s);
                    let answer = p.ask_clue(s);
                    if !p.is_moored(s) { prop_assert_eq!(&answer, &IslandResponse::Refused); }
                    if m.full.contains(&s) && p.is_moored(s) { prop_assert_eq!(&answer, &IslandResponse::NothingMore); }
                    match answer {
                        IslandResponse::Wait(n) => {
                            if let Some(&w) = m.wait.get(&s) { prop_assert_eq!(n, w, "an announced wait never changes"); }
                            m.wait.insert(s, n);
                        }
                        IslandResponse::Respond(c) => {
                            prop_assert_eq!(m.wait.remove(&s), Some(0), "a Clue only after the whole wait");
                            prop_assert!(valid_weakening(clue, c, RADIUS));
                            if c == clue { m.full.insert(s); }
                        }
                        _ => {}
                    }
                }
                Op::Advance => {
                    round += 1;
                    p.round_advance(round);
                    for w in m.wait.values_mut() { *w = w.saturating_sub(1); }
                }
                Op::Repair(s) => {
                    let s = ShipId(s);
                    let faithful = p.is_moored(s) && m.visits.get(&s).map_or(0, Vec::len) >= REPAIR_VISITS;
                    let want = if faithful && m.repaired.insert(s) {
                        OptionalServiceResponse::Accepted(REPAIR_POINTS)
                    } else {
                        OptionalServiceResponse::Refused
                    };
                    prop_assert_eq!(p.repair_hull(s), want, "once per visit");
                }
                Op::History(s) => {
                    let s = ShipId(s);
                    let answer = p.ask_history(s);
                    if m.visits.get(&s).map_or(0, Vec::len) >= HISTORY_VISITS {
                        let mut truth = m.visits.clone();
                        truth.remove(&s);
                        prop_assert_eq!(answer, OptionalServiceResponse::Accepted(truth));
                    } else {
                        prop_assert_eq!(answer, OptionalServiceResponse::Refused);
                    }
                }
            }
            for s in 0..6 {
                let s = ShipId(s);
                prop_assert_eq!(p.has_more_to_offer(s), !m.full.contains(&s));
                if p.is_moored(s) { prop_assert_eq!(p.remaining_wait(s), m.wait.get(&s).copied()); }
                prop_assert_eq!(p.visits(s), m.visits.get(&s).map_or(0, Vec::len));
            }
            prop_assert!((0..6).filter(|&s| p.is_moored(ShipId(s))).count() <= BERTHS);
        }
    }

    /// Extra `can_moor`, `is_moored`, `remaining_wait` and `has_more_to_offer`
    /// calls change nothing: the answers to everything else stay the same.
    #[test]
    fn read_only_calls_change_nothing(seed: u64, ops in prop::collection::vec(arb_op(), 0..150)) {
        let play = |extra: bool| {
            let mut p = pu(seed);
            let mut round = 1;
            let mut out = Vec::new();
            for op in &ops {
                if extra {
                    for s in 0..6 {
                        let _ = p.can_moor(ShipId(s));
                        let _ = p.is_moored(ShipId(s));
                        let _ = p.remaining_wait(ShipId(s));
                        let _ = p.has_more_to_offer(ShipId(s));
                    }
                }
                out.push(match *op {
                    Op::CanMoor(_) => String::new(),
                    Op::Moor(s) => { p.moor(ShipId(s)); format!("{}", p.is_moored(ShipId(s))) }
                    Op::Leave(s) => { p.leave_berth(ShipId(s)); String::new() }
                    Op::Ask(s) => format!("{:?}", p.ask_clue(ShipId(s))),
                    Op::Advance => { round += 1; p.round_advance(round); format!("{:?}", p.mood()) }
                    Op::Repair(s) => format!("{:?}", p.repair_hull(ShipId(s))),
                    Op::History(s) => format!("{:?}", p.ask_history(ShipId(s))),
                });
            }
            out
        };
        prop_assert_eq!(play(false), play(true));
    }
}

/// A whole game: six Ships with different habits over 200 rounds.
/// Patient Ships get the original; nobody ever breaks the rules.
#[test]
fn a_whole_game_with_six_different_ships() {
    for seed in 0..20 {
        let mut p = pu(seed);
        let mut round: Round = 1;
        let mut got: BTreeSet<ShipId> = BTreeSet::new();
        for _ in 0..200 {
            for s in 0..6u8 {
                let ship = ShipId(s);
                // Ships 0-1: patient; 2-3: impatient (leave after any answer);
                // 4: tries to moor every round; 5: never asks.
                if !p.is_moored(ship) {
                    if p.can_moor(ship) == MoorResponse::Accepted {
                        p.moor(ship);
                    }
                    continue;
                }
                if s == 5 {
                    if round.is_multiple_of(7) {
                        p.leave_berth(ship);
                    }
                    continue;
                }
                match p.ask_clue(ship) {
                    IslandResponse::Respond(c) => {
                        assert!(valid_weakening(within(), c, RADIUS));
                        if c == within() {
                            got.insert(ship);
                        }
                        p.leave_berth(ship);
                    }
                    IslandResponse::Wait(_) if (2..=3).contains(&s) => p.leave_berth(ship),
                    IslandResponse::Wait(_) => {}
                    IslandResponse::Refused | IslandResponse::NothingMore => p.leave_berth(ship),
                    other => panic!("{other:?}"),
                }
            }
            assert!((0..6).filter(|&s| p.is_moored(ShipId(s))).count() <= BERTHS);
            round += 1;
            p.round_advance(round);
        }
        assert!(
            got.contains(&A) || got.contains(&B),
            "seed {seed}: a patient Ship got the original"
        );
        assert!(
            !got.contains(&ShipId(2)) && !got.contains(&ShipId(3)),
            "impatient Ships never wait"
        );
    }
}
