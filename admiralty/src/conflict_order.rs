//! The order in which Ships act in a round.
//!
//! Once per game, the seed picks one of the 6! permutations of the Ship ids.
//! Each round rotates it by one, so every Ship is first once every six rounds.
//! Only integer arithmetic: every group gets the same order from the same seed.

use common::shared::{Round, Seed};

/// ASCII "CONFLICT" as a big-endian `u64`.
pub const CONFLICT_TAG: u64 = u64::from_be_bytes(*b"CONFLICT");

/// `(5 - i)!` for `i` in `0..6`.
const FACT: [u64; 6] = [120, 24, 6, 2, 1, 1];

/*SplitMix64 finaliser: public constants, so any language gives the same result
with no crate and no version drift. `wrapping_*` because overflow is intended.*/
/// Mixes a 64-bit value.
#[must_use]
pub const fn splitmix64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/*The rank (0..720) is unranked in lexicographic order (Lehmer code): at step `i`,
`digit = rank / (5 - i)!` says which of the remaining ids comes next, and
`rotate_right(1)` on `i..=i + digit` moves it to position `i`, keeping the rest in order.
`digit <= 5 - i`, so the window is always in bounds and `get_mut` never fails.*/
/// The base order of the six Ship ids, once per game, from the game seed.
///
/// Always a permutation of `0..6`; every one of the 720 can come out. Never panics.
#[must_use]
pub fn base_order(game_seed: Seed) -> [u8; 6] {
    let mut rank = splitmix64(game_seed ^ CONFLICT_TAG) % 720;
    let mut order = [0u8, 1, 2, 3, 4, 5];
    for (i, &f) in FACT.iter().enumerate() {
        let digit = usize::try_from(rank / f).unwrap_or(0);
        rank %= f;
        if let Some(window) = order.get_mut(i..=i + digit) {
            window.rotate_right(1);
        }
    }
    order
}

/*Rotate the full list of six left by `(round - 1) % 6`, then skip sunk Ships.
Rotating before filtering keeps each Ship's slot fixed when others sink.
Round 0 is treated as round 1. Lazy: no allocation.*/
/// The order for `round`, keeping only Ships for which `afloat` is true.
///
/// Round 1 is `base` itself, round 2 is `base` rotated left by one, and so on
/// (Protocol, "Conflict order": `[3, 5, 0, 2, 1, 4]` → `[5, 0, 2, 1, 4, 3]`).
/// Never panics: every index is taken modulo 6.
pub fn round_order<F: Fn(u8) -> bool>(base: [u8; 6], round: Round, afloat: F) -> impl Iterator<Item = u8> {
    let offset = (round.saturating_sub(1) % 6) as usize;
    (0..6).map(move |i| base[(offset + i) % 6]).filter(move |&s| afloat(s))
}
