//! Tests for `conflict_order.rs`: the order in which Ships act in a round
//! - `splitmix64` must give the reference values, so every group gets the
//!   same numbers from the same seed;
//! - `base_order` must be a permutation, deterministic, and equal to an
//!   independent reference (all 720 permutations listed the slow way);
//! - `round_order` must rotate left by one each round, then skip sunk Ships.

use std::collections::BTreeSet;

use admiralty::conflict_order::{CONFLICT_TAG, base_order, round_order, splitmix64};

// Every permutation of 0..6 in lexicographic order, built the slow and obvious way
// (next-permutation algorithm). Used as an independent reference for `base_order`.
fn all_permutations() -> Vec<[u8; 6]> {
    let mut p = [0u8, 1, 2, 3, 4, 5];
    let mut out = vec![p];
    loop {
        let Some(i) = (0..5).rev().find(|&i| p[i] < p[i + 1]) else {
            return out;
        };
        let j = (i + 1..6).rev().find(|&j| p[j] > p[i]).unwrap();
        p.swap(i, j);
        p[i + 1..].reverse();
        out.push(p);
    }
}

/// The full order of `round`, with every Ship afloat.
fn order(base: [u8; 6], round: u32) -> Vec<u8> {
    round_order(base, round, |_| true).collect()
}

// ---------------------------------------------------------------------------
// splitmix64 and the tag
// ---------------------------------------------------------------------------

#[test]
fn tag_is_conflict_in_ascii() {
    assert_eq!(CONFLICT_TAG, 0x434F_4E46_4C49_4354);
    assert_eq!(CONFLICT_TAG.to_be_bytes(), *b"CONFLICT");
}

#[test]
fn splitmix_reference_values() {
    // First outputs of the reference SplitMix64 generator seeded with 0
    // (state advanced by the golden gamma before each mix).
    assert_eq!(splitmix64(0), 0xE220_A839_7B1D_CDAF);
    assert_eq!(splitmix64(0x9E37_79B9_7F4A_7C15), 0x6E78_9E6A_A1B9_65F4);
}

// `splitmix64` is a `const fn`: this would not compile if it stopped being one.
#[test]
fn splitmix_is_usable_in_const() {
    const X: u64 = splitmix64(0);
    assert_eq!(X, splitmix64(0));
}

// Tests run in debug mode, where an arithmetic overflow panics: this proves
// that the `wrapping_*` operations are used everywhere.
#[test]
fn splitmix_does_not_overflow_at_extremes() {
    for x in [u64::MAX, u64::MAX - 1, 1 << 63] {
        let _ = splitmix64(x);
    }
}

// ---------------------------------------------------------------------------
// base_order
// ---------------------------------------------------------------------------

#[test]
fn base_order_vectors() {
    // Shared with the other groups (WG #63): same seed, same order.
    assert_eq!(base_order(0), [5, 0, 3, 1, 2, 4]);
    assert_eq!(base_order(42), [2, 3, 1, 4, 5, 0]);
    assert_eq!(base_order(u64::MAX), [3, 2, 1, 0, 5, 4]);
}

// The rank is `splitmix64(seed ^ TAG) % 720`, and rank `k` must be the
// `k`-th permutation in lexicographic order.
#[test]
fn base_order_matches_lexicographic_reference() {
    let perms = all_permutations();
    assert_eq!(perms.len(), 720);
    for seed in 0..2_000u64 {
        let rank = usize::try_from(splitmix64(seed ^ CONFLICT_TAG) % 720).unwrap();
        assert_eq!(base_order(seed), perms[rank], "seed {seed}");
    }
}

#[test]
fn base_order_is_always_a_permutation() {
    for seed in (0..10_000u64).chain([u64::MAX, u64::MAX / 2, CONFLICT_TAG]) {
        let mut sorted = base_order(seed);
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2, 3, 4, 5], "seed {seed}");
    }
}

// No permutation is impossible: 100 000 seeds are enough to hit all 720.
#[test]
fn all_720_orders_are_reachable() {
    let seen: BTreeSet<[u8; 6]> = (0..100_000u64).map(base_order).collect();
    assert_eq!(seen.len(), 720);
}

#[test]
fn base_order_is_deterministic() {
    for seed in [0, 1, 7, 42, u64::MAX] {
        assert_eq!(base_order(seed), base_order(seed));
    }
}

#[test]
fn seed_equal_to_tag_gives_rank_of_zero_input() {
    // seed ^ TAG == 0, so the rank is splitmix64(0) % 720.
    let rank = usize::try_from(splitmix64(0) % 720).unwrap();
    assert_eq!(base_order(CONFLICT_TAG), all_permutations()[rank]);
}

// ---------------------------------------------------------------------------
// round_order
// ---------------------------------------------------------------------------

#[test]
fn round_one_is_the_base_order() {
    let b = base_order(42);
    assert_eq!(order(b, 1), b);
}

// base_order(42) = [2, 3, 1, 4, 5, 0]: round 2 rotates it by one, round 7 by
// six (back to the start), round 3 by two, then Ship 2 is left out.
#[test]
fn round_order_vectors() {
    let b = base_order(42);
    assert_eq!(order(b, 2), [3, 1, 4, 5, 0, 2]);
    assert_eq!(order(b, 7), [2, 3, 1, 4, 5, 0]);
    assert_eq!(round_order(b, 3, |s| s != 2).collect::<Vec<_>>(), [1, 4, 5, 0, 3]);
}

#[test]
fn protocol_example_rotates_as_written() {
    // The example of the Protocol ("Conflict order"), with its own base.
    let base = [3, 5, 0, 2, 1, 4];
    assert_eq!(order(base, 1), [3, 5, 0, 2, 1, 4]);
    assert_eq!(order(base, 2), [5, 0, 2, 1, 4, 3]);
    assert_eq!(order(base, 3), [0, 2, 1, 4, 3, 5]);
}

#[test]
fn each_round_rotates_left_by_one() {
    let b = base_order(9);
    for round in 1..30 {
        let mut expected = order(b, round);
        expected.rotate_left(1);
        assert_eq!(order(b, round + 1), expected, "round {round}");
    }
}

#[test]
fn period_is_six_rounds() {
    let b = base_order(3);
    for round in 1..50 {
        assert_eq!(order(b, round), order(b, round + 6), "round {round}");
    }
}

#[test]
fn each_ship_is_first_once_every_six_rounds() {
    for seed in 0..100u64 {
        let b = base_order(seed);
        for start in [1, 2, 5, 100] {
            let firsts: BTreeSet<u8> = (start..start + 6)
                .filter_map(|r| round_order(b, r, |_| true).next())
                .collect();
            assert_eq!(firsts.len(), 6, "seed {seed}, start {start}");
        }
    }
}

// Rounds start at 1; a round 0 must not underflow (`saturating_sub`).
#[test]
fn round_zero_is_treated_as_round_one() {
    let b = base_order(11);
    assert_eq!(order(b, 0), order(b, 1));
}

#[test]
fn last_rounds_do_not_overflow() {
    let b = base_order(5);
    assert_eq!(order(b, u32::MAX).len(), 6);
    let mut expected = order(b, u32::MAX - 1);
    expected.rotate_left(1);
    assert_eq!(order(b, u32::MAX), expected);
}

#[test]
fn sunk_ships_are_skipped_and_the_rest_keep_their_order() {
    let b = base_order(77);
    let sunk = [1u8, 4];
    for round in 1..13 {
        let full = order(b, round);
        let filtered: Vec<u8> = round_order(b, round, |s| !sunk.contains(&s)).collect();
        let expected: Vec<u8> = full.into_iter().filter(|s| !sunk.contains(s)).collect();
        assert_eq!(filtered, expected, "round {round}");
        assert_eq!(filtered.len(), 4);
    }
}

#[test]
fn rotation_happens_before_filtering() {
    // The rotation is on all six Ships, then the sunk ones are removed, so a
    // sinking never shifts the turn of the others.
    //
    // (The old version of this test used round 2, where rotating first and
    // filtering first give the same list, so it could not tell them apart.
    // Round 3 does: filtering first would give [4, 5, 0, 2, 1].)
    let b = base_order(42);
    assert_eq!(b, [2, 3, 1, 4, 5, 0]);
    let sunk = 3;
    let r3: Vec<u8> = round_order(b, 3, |s| s != sunk).collect();
    // Full round 3: [1, 4, 5, 0, 2, 3]; without Ship 3:
    assert_eq!(r3, [1, 4, 5, 0, 2]);
    // What "filter, then rotate" would give: must differ.
    let mut filtered_first: Vec<u8> = b.into_iter().filter(|&s| s != sunk).collect();
    filtered_first.rotate_left(2);
    assert_eq!(filtered_first, [4, 5, 0, 2, 1]);
    assert_ne!(r3, filtered_first);
}

#[test]
fn the_first_slot_of_a_sunk_ship_passes_to_the_next_in_the_full_list() {
    // In the round where the sunk Ship would have been first, the next Ship
    // of the full (rotated) list goes first; every other round is unchanged.
    let b = base_order(42); // [2, 3, 1, 4, 5, 0]
    let sunk = 3; // first in round 2
    assert_eq!(round_order(b, 2, |s| s != sunk).next(), Some(1));
    assert_eq!(round_order(b, 3, |s| s != sunk).next(), Some(1));
    assert_eq!(round_order(b, 4, |s| s != sunk).next(), Some(4));
}

#[test]
fn nobody_afloat_gives_an_empty_order() {
    assert_eq!(round_order(base_order(1), 4, |_| false).count(), 0);
}

#[test]
fn single_ship_afloat_is_always_alone() {
    let b = base_order(8);
    for round in 1..10 {
        assert_eq!(round_order(b, round, |s| s == 5).collect::<Vec<_>>(), [5]);
    }
}

#[test]
fn the_filter_is_asked_about_every_ship_once() {
    // `afloat` sees the six real ids and nothing else, once per round.
    let b = base_order(31);
    let asked = std::cell::RefCell::new(Vec::new());
    let _: Vec<u8> = round_order(b, 4, |s| {
        asked.borrow_mut().push(s);
        true
    })
    .collect();
    let mut asked = asked.into_inner();
    asked.sort_unstable();
    assert_eq!(asked, [0, 1, 2, 3, 4, 5]);
}

#[test]
fn ids_out_of_range_never_appear() {
    let b = base_order(123);
    for round in 1..7 {
        assert!(round_order(b, round, |_| true).all(|s| s < 6));
    }
}
