//! The guard: last check before sending.
//!
//! Every action the Admiralty rejects is a lost round, so the Guard repeats the checks
//! with what the ship knows.

use common::geometry::{Cell, Map, visible};
use common::messages::messages::info_types::{Action, Letter, MAX_CHARACTERS, MAX_CLUES, MAX_LETTERS};
use common::shared::ShipId;

use crate::memory::Memory;
use crate::memory::sea_map::direction;

/// Why the Guard discarded an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Discard {
    /// We sank, or the `SeaMap` does not know our cell: only `Hold` may be sent.
    Sunk,
    /// `Move` to a cell that is not a neighbour.
    NotNeighbour,
    /// `Move` off the map.
    OffMap,
    /// `Move` onto land.
    Land,
    /// `Move` onto a rock while rocks are forbidden, or with a hull that would not survive it.
    Rock,
    /// `Move` against the wind.
    AgainstWind,
    /// `Move` onto a cell held by a visible ship.
    Occupied,
    /// `Moor` while already moored.
    AlreadyMoored,
    /// `Moor` at an island that is not next to us.
    IslandNotBeside,
    /// `AskClue` while not moored.
    Unmoored,
    /// `Bombard` at ourselves, at a ship not in the roster, or at a ship that sank.
    InvalidTarget,
    /// `Bombard` beyond `bombard_range`.
    OutOfReach,
    /// `Bombard` at a ship we cannot see.
    Unseen,
    /// `Declare` on a cell that is not in T.
    NotCandidate,
    /// Alliances: the ship does not use them.
    Diplomacy,
    /// A variant of `Action` we do not know (`Action` is `#[non_exhaustive]`).
    Unknown,
}

/// Checks an action against the rules of main and what we know.
///
/// The checks run in the order of the spec §5.9 table and the first one that fails is
/// returned: the order is part of the contract, the tests check it. `Hold` always passes,
/// even once sunk. Never panics.
///
/// # Errors
///
/// Returns why the action must not be sent.
pub fn check<T: Map>(mem: &Memory<T>, action: Action) -> Result<(), Discard> {
    if action == Action::Hold {
        return Ok(());
    }
    if mem.state.sunk {
        return Err(Discard::Sunk);
    }
    // Every check below reads our cell. If the SeaMap does not know it, the Memory is
    // inconsistent and no action can be trusted: we hold, as if sunk.
    let here = mem.here().ok_or(Discard::Sunk)?;
    match action {
        Action::Move { to } => check_move(mem, to),
        Action::Moor { island } => {
            if mem.state.moored {
                return Err(Discard::AlreadyMoored);
            }
            if mem.sea_map.islands_beside(here).contains(&island) {
                Ok(())
            } else {
                Err(Discard::IslandNotBeside)
            }
        }
        Action::AskClue => {
            if mem.state.moored {
                Ok(())
            } else {
                Err(Discard::Unmoored)
            }
        }
        Action::Bombard { target } => check_bombard(mem, target),
        Action::Declare => {
            if mem.beliefs.contains(here) {
                Ok(())
            } else {
                Err(Discard::NotCandidate)
            }
        }
        Action::ProposeAlliance { .. } | Action::AcceptAlliance { .. } | Action::BreakAlliance => {
            Err(Discard::Diplomacy)
        }
        Action::Hold => Ok(()),
        // A new variant is never sent.
        _ => Err(Discard::Unknown),
    }
}

/// The checks of `Move{to}`, in the order of the spec.
fn check_move<T: Map>(mem: &Memory<T>, to: Cell) -> Result<(), Discard> {
    let sea_map = &mem.sea_map;
    let state = &mem.state;
    if !sea_map.map().contains(to) {
        return Err(Discard::OffMap);
    }
    // The SeaMap indexes only water: no index means land.
    let i = sea_map.index(to).ok_or(Discard::Land)?;
    let d = direction(state.position, to).ok_or(Discard::NotNeighbour)?;
    // A rock may be crossed only if the tuning allows it and the hull stays above zero:
    // the damage is always `rock_damage()`.
    let hull_too_low = state.hull <= sea_map.params().rock_damage();
    if sea_map.is_rock(i) && (mem.tuning.rocks_forbidden || hull_too_low) {
        return Err(Discard::Rock);
    }
    if !sea_map.is_open(state.round, d) {
        return Err(Discard::AgainstWind);
    }
    if state.visible.iter().any(|&(_, c)| c == to) {
        return Err(Discard::Occupied);
    }
    Ok(())
}

/// The checks of `Bombard{target}`, in the order of the spec.
fn check_bombard<T: Map>(mem: &Memory<T>, target: ShipId) -> Result<(), Discard> {
    let sea_map = &mem.sea_map;
    let state = &mem.state;
    if target == sea_map.me() || !sea_map.roster().contains(&target) || state.sunk_ships.contains(&target) {
        return Err(Discard::InvalidTarget);
    }
    let Some(&(_, cell)) = state.visible.iter().find(|(id, _)| *id == target) else {
        return Err(Discard::Unseen);
    };
    let params = sea_map.params();
    if state.position.distance(cell) > params.bombard_range {
        return Err(Discard::OutOfReach);
    }
    // In view is not enough: an island or a cliff in between blocks the shot.
    if !visible(sea_map.map(), state.position, cell, params.vision_range) {
        return Err(Discard::Unseen);
    }
    Ok(())
}

/// Trims the mail to the protocol limits and drops invalid recipients.
///
/// 1. Drops letters to ourselves, to a ship not in the roster, or to a ship that sank.
/// 2. Keeps at most [`MAX_LETTERS`] letters, in the order received.
/// 3. In every letter keeps at most [`MAX_CLUES`] clues.
/// 4. Cuts the text to [`MAX_CHARACTERS`] characters (`char`s, as the Common Code counts
///    them in `ShipToAdmiralty`), so an accented or emoji text keeps all 256.
///
/// Going over a limit loses the whole submission, action included: that
/// is why we cut first. Never panics.
#[must_use]
pub fn check_mail<T: Map>(mem: &Memory<T>, mail: Vec<Letter>) -> Vec<Letter> {
    let sea_map = &mem.sea_map;
    mail.into_iter()
        .filter(|l| l.to != sea_map.me() && sea_map.roster().contains(&l.to) && !mem.state.sunk_ships.contains(&l.to))
        .take(MAX_LETTERS)
        .map(|mut l| {
            l.clues.truncate(MAX_CLUES);
            cut_text(&mut l.text, MAX_CHARACTERS);
            l
        })
        .collect()
}

/// Cuts `text` to at most `max` characters. `char_indices` gives only boundaries, so
/// `truncate` never splits a character and never panics.
fn cut_text(text: &mut String, max: usize) {
    if let Some((end, _)) = text.char_indices().nth(max) {
        text.truncate(end);
    }
}

#[cfg(test)]
mod tests {
    //!tests, with a Memory built by hand on a map of radius 4.

    use common::clues::Clue;
    use common::geometry::{Cell, DefaultMap, Direction, Terrain};
    use common::messages::messages::info_types::{Action, Letter};
    use common::shared::{IslandId, Params, ShipId};
    use proptest::prelude::*;

    use super::{Discard, check, check_mail};
    use crate::memory::sea_map::DIRECTIONS;
    use crate::memory::{Memory, ShipWelcome};
    use crate::tuning::Tuning;

    const ISLAND: Cell = Cell { q: 0, r: 0 };
    const ROCK: Cell = Cell { q: 2, r: 0 };

    /// Radius 4: an island in the centre, a rock at (2, 0), the rest clear water. We are
    /// ship 0, so we start on the east corner (4, 0).
    fn memory() -> Memory<DefaultMap> {
        let cells = ISLAND.disc(4).map(|c| {
            let t = if c == ISLAND {
                Terrain::Island(IslandId(0))
            } else if c == ROCK {
                Terrain::Rock
            } else {
                Terrain::Clear
            };
            (c, t)
        });
        let map = DefaultMap::try_new(4, cells).expect("valid map");
        let welcome = ShipWelcome {
            me: ShipId(0),
            roster: ShipId::ALL.to_vec(),
            params: Params::default().with_archipelago_radius(4).with_island_count(1),
            map,
            wind_seed: 7,
        };
        Memory::new(welcome, Tuning::default())
    }

    /// A round in which direction `d` is open (`open = true`) or closed.
    fn round_with(mem: &Memory<DefaultMap>, d: Direction, open: bool) -> u32 {
        (1..=600)
            .find(|&r| mem.sea_map.is_open(r, d) == open)
            .expect("within 600 rounds the wind changes")
    }

    /// Puts the ship on `from` in a round in which the move to `to` is open.
    fn ready_to_move(mem: &mut Memory<DefaultMap>, from: Cell, to: Cell) {
        let d = DIRECTIONS
            .into_iter()
            .find(|d| from.neighbour(*d) == to)
            .expect("neighbours");
        mem.state.position = from;
        mem.state.round = round_with(mem, d, true);
    }

    fn letter(to: u8, clues: usize, text: &str) -> Letter {
        Letter {
            to: ShipId(to),
            clues: vec![
                Clue::Within {
                    centre: ISLAND,
                    radius: 1
                };
                clues
            ],
            text: text.to_owned(),
        }
    }

    // --- Hold and sunk -------------------------------------------------------

    #[test]
    fn hold_passes_even_when_sunk() {
        let mut mem = memory();
        assert_eq!(check(&mem, Action::Hold), Ok(()));
        mem.state.sunk = true;
        assert_eq!(check(&mem, Action::Hold), Ok(()));
    }

    #[test]
    fn when_sunk_everything_but_hold_is_discarded() {
        let mut mem = memory();
        mem.state.sunk = true;
        mem.state.moored = true;
        for action in [
            Action::Move {
                to: Cell { q: 3, r: 0 },
            },
            Action::Moor { island: IslandId(0) },
            Action::AskClue,
            Action::Bombard { target: ShipId(1) },
            Action::Declare,
            Action::BreakAlliance,
        ] {
            assert_eq!(check(&mem, action), Err(Discard::Sunk), "{action:?}");
        }
    }

    #[test]
    fn unknown_position_is_treated_as_sunk() {
        // A position off the SeaMap: the Memory is inconsistent (spec §5.9).
        let mut mem = memory();
        mem.state.position = Cell { q: 50, r: 0 };
        assert_eq!(check(&mem, Action::Declare), Err(Discard::Sunk));
        assert_eq!(check(&mem, Action::Moor { island: IslandId(0) }), Err(Discard::Sunk));
        // Also a Move to a real neighbour of the wrong cell, and a shot: never trusted.
        mem.state.position = Cell { q: 5, r: 0 };
        mem.state.visible = vec![(ShipId(1), Cell { q: 3, r: 0 })];
        assert_eq!(
            check(
                &mem,
                Action::Move {
                    to: Cell { q: 4, r: 0 }
                }
            ),
            Err(Discard::Sunk)
        );
        assert_eq!(check(&mem, Action::Bombard { target: ShipId(1) }), Err(Discard::Sunk));
        assert_eq!(check(&mem, Action::Hold), Ok(()));
    }

    // --- Move ----------------------------------------------------------------

    #[test]
    fn move_off_the_map() {
        let mem = memory(); // start (4, 0), on the edge
        assert_eq!(
            check(
                &mem,
                Action::Move {
                    to: Cell { q: 5, r: 0 }
                }
            ),
            Err(Discard::OffMap)
        );
    }

    #[test]
    fn move_onto_land() {
        let mut mem = memory();
        mem.state.position = Cell { q: 1, r: 0 };
        assert_eq!(check(&mem, Action::Move { to: ISLAND }), Err(Discard::Land));
    }

    #[test]
    fn legal_move_passes() {
        let mut mem = memory();
        let (from, to) = (Cell { q: 4, r: 0 }, Cell { q: 3, r: 0 });
        ready_to_move(&mut mem, from, to);
        assert_eq!(check(&mem, Action::Move { to }), Ok(()));
    }

    #[test]
    fn move_not_a_neighbour() {
        let mem = memory(); // start (4, 0)
        assert_eq!(
            check(
                &mem,
                Action::Move {
                    to: Cell { q: 2, r: 1 }
                }
            ),
            Err(Discard::NotNeighbour)
        );
    }

    #[test]
    fn move_onto_a_rock() {
        let mut mem = memory();
        ready_to_move(&mut mem, Cell { q: 3, r: 0 }, ROCK);
        // Rocks forbidden (today's tuning): never.
        assert_eq!(check(&mem, Action::Move { to: ROCK }), Err(Discard::Rock));
        // Rocks allowed: only if the hull stays above zero (3 > damage 2).
        mem.tuning.rocks_forbidden = false;
        assert_eq!(check(&mem, Action::Move { to: ROCK }), Ok(()));
        mem.state.hull = 2;
        assert_eq!(check(&mem, Action::Move { to: ROCK }), Err(Discard::Rock));
    }

    #[test]
    fn move_against_the_wind() {
        let mut mem = memory();
        let to = Cell { q: 3, r: 0 };
        mem.state.position = Cell { q: 4, r: 0 };
        mem.state.round = round_with(&mem, Direction::West, false);
        assert_eq!(check(&mem, Action::Move { to }), Err(Discard::AgainstWind));
        mem.state.round = round_with(&mem, Direction::West, true);
        assert_eq!(check(&mem, Action::Move { to }), Ok(()));
    }

    #[test]
    fn order_rock_before_against_the_wind() {
        // A Move that is both against the wind and onto a rock gives Rock.
        let mut mem = memory();
        mem.state.position = Cell { q: 3, r: 0 };
        mem.state.round = round_with(&mem, Direction::West, false);
        assert_eq!(check(&mem, Action::Move { to: ROCK }), Err(Discard::Rock));
    }

    #[test]
    fn move_onto_an_occupied_cell() {
        let mut mem = memory();
        let (from, to) = (Cell { q: 4, r: 0 }, Cell { q: 3, r: 0 });
        ready_to_move(&mut mem, from, to);
        mem.state.visible = vec![(ShipId(2), to)];
        assert_eq!(check(&mem, Action::Move { to }), Err(Discard::Occupied));
        mem.state.visible = vec![(ShipId(2), Cell { q: 4, r: -1 })];
        assert_eq!(check(&mem, Action::Move { to }), Ok(()));
    }

    // --- Moor and AskClue ----------------------------------------------------

    #[test]
    fn moor_while_already_moored() {
        let mut mem = memory();
        mem.state.position = Cell { q: 1, r: 0 };
        mem.state.moored = true;
        assert_eq!(
            check(&mem, Action::Moor { island: IslandId(0) }),
            Err(Discard::AlreadyMoored)
        );
    }

    #[test]
    fn moor_only_next_to_the_island() {
        let mut mem = memory();
        mem.state.position = Cell { q: 3, r: 0 };
        assert_eq!(
            check(&mem, Action::Moor { island: IslandId(0) }),
            Err(Discard::IslandNotBeside)
        );
        mem.state.position = Cell { q: 1, r: 0 };
        assert_eq!(check(&mem, Action::Moor { island: IslandId(0) }), Ok(()));
        assert_eq!(
            check(&mem, Action::Moor { island: IslandId(7) }),
            Err(Discard::IslandNotBeside)
        );
    }

    #[test]
    fn ask_clue_only_when_moored() {
        let mut mem = memory();
        assert_eq!(check(&mem, Action::AskClue), Err(Discard::Unmoored));
        mem.state.moored = true;
        assert_eq!(check(&mem, Action::AskClue), Ok(()));
    }

    // --- Bombard -------------------------------------------------------------

    #[test]
    fn bombard_invalid_target() {
        let mut mem = memory();
        mem.state.sunk_ships.insert(ShipId(3));
        for target in [ShipId(0), ShipId(9), ShipId(3)] {
            assert_eq!(
                check(&mem, Action::Bombard { target }),
                Err(Discard::InvalidTarget),
                "{target:?}"
            );
        }
    }

    #[test]
    fn bombard_unseen_out_of_reach_and_good() {
        let mut mem = memory();
        mem.state.position = Cell { q: 3, r: 0 };
        let bombard = Action::Bombard { target: ShipId(1) };
        assert_eq!(check(&mem, bombard), Err(Discard::Unseen));
        mem.state.visible = vec![(ShipId(1), Cell { q: -1, r: 0 })]; // distance 4 > 2
        assert_eq!(check(&mem, bombard), Err(Discard::OutOfReach));
        mem.state.visible = vec![(ShipId(1), Cell { q: 3, r: -2 })]; // distance 2
        assert_eq!(check(&mem, bombard), Ok(()));
    }

    #[test]
    fn bombard_behind_the_island() {
        // From (1, 0) to (-1, 0): distance 2, but the island at (0, 0) is in between.
        let mut mem = memory();
        mem.state.position = Cell { q: 1, r: 0 };
        mem.state.visible = vec![(ShipId(1), Cell { q: -1, r: 0 })];
        assert_eq!(check(&mem, Action::Bombard { target: ShipId(1) }), Err(Discard::Unseen));
    }

    // --- Declare, alliances --------------------------------------------------

    #[test]
    fn declare_only_on_a_candidate() {
        let mut mem = memory();
        // The starting corner is never admissible (main §2.3 p. 7).
        assert_eq!(check(&mem, Action::Declare), Err(Discard::NotCandidate));
        let candidate = mem
            .beliefs
            .candidates()
            .first()
            .and_then(|&i| mem.sea_map.cell(i))
            .expect("T is not empty");
        mem.state.position = candidate;
        assert_eq!(check(&mem, Action::Declare), Ok(()));
    }

    #[test]
    fn alliances_are_discarded() {
        let mem = memory();
        for action in [
            Action::ProposeAlliance { to: ShipId(1) },
            Action::AcceptAlliance { proposer: ShipId(1) },
            Action::BreakAlliance,
        ] {
            assert_eq!(check(&mem, action), Err(Discard::Diplomacy), "{action:?}");
        }
    }

    // --- Mail ----------------------------------------------------------------

    #[test]
    fn mail_cut_to_the_limits() {
        let mem = memory();
        // 300 accented characters (600 bytes): the limit counts characters, not bytes.
        let text: String = "è".repeat(300);
        let mail: Vec<Letter> = (1..=5).map(|to| letter(to, 6, &text)).collect();
        let cut = check_mail(&mem, mail);
        assert_eq!(cut.len(), 3);
        assert_eq!(
            cut.iter().map(|l| l.to).collect::<Vec<_>>(),
            vec![ShipId(1), ShipId(2), ShipId(3)],
            "in the order received"
        );
        for l in &cut {
            assert_eq!(l.clues.len(), 4);
            assert_eq!(l.text.chars().count(), 256, "cut to exactly 256 characters");
            assert!(l.text.chars().all(|c| c == 'è'), "no character split");
        }
    }

    #[test]
    fn mail_without_invalid_recipients() {
        let mut mem = memory();
        mem.state.sunk_ships.insert(ShipId(2));
        let mail = vec![
            letter(0, 1, "to us"),
            letter(9, 1, "not in the roster"),
            letter(2, 1, "sunk"),
            letter(4, 1, "ok"),
        ];
        let cut = check_mail(&mem, mail);
        assert_eq!(cut.iter().map(|l| l.to).collect::<Vec<_>>(), vec![ShipId(4)]);
    }

    #[test]
    fn short_mail_is_unchanged() {
        let mem = memory();
        let mail = vec![letter(1, 2, "ahoy")];
        assert_eq!(check_mail(&mem, mail.clone()), mail);
    }

    // --- Across the board ----------------------------------------------------

    fn any_action() -> impl Strategy<Value = Action> {
        let cell = (-10_i32..=10, -10_i32..=10).prop_map(|(q, r)| Cell { q, r });
        prop_oneof![
            cell.prop_map(|to| Action::Move { to }),
            any::<u8>().prop_map(|i| Action::Moor { island: IslandId(i) }),
            Just(Action::AskClue),
            any::<u8>().prop_map(|s| Action::Bombard { target: ShipId(s) }),
            any::<u8>().prop_map(|s| Action::ProposeAlliance { to: ShipId(s) }),
            any::<u8>().prop_map(|s| Action::AcceptAlliance { proposer: ShipId(s) }),
            Just(Action::BreakAlliance),
            Just(Action::Declare),
            Just(Action::Hold),
        ]
    }

    proptest! {
        /// For any action and any state, `check` never panics.
        #[test]
        fn check_never_panics(
            action in any_action(),
            q in -10_i32..=10,
            r in -10_i32..=10,
            round in any::<u32>(),
            hull in 0_u32..5,
            moored in any::<bool>(),
            sunk in any::<bool>(),
        ) {
            let mut mem = memory();
            mem.state.position = Cell { q, r };
            mem.state.round = round;
            mem.state.hull = hull;
            mem.state.moored = moored;
            mem.state.sunk = sunk;
            mem.state.visible = vec![(ShipId(1), Cell { q: 1, r: 1 })];
            let _ = check(&mem, action);
        }

        /// For any mail, `check_mail` stays within the limits and never panics.
        #[test]
        fn mail_always_within_limits(
            letters in prop::collection::vec((any::<u8>(), 0_usize..8, ".{0,400}"), 0..8),
        ) {
            let mem = memory();
            let mail: Vec<Letter> = letters.iter().map(|(to, n, t)| letter(*to, *n, t)).collect();
            let cut = check_mail(&mem, mail);
            prop_assert!(cut.len() <= 3);
            for l in &cut {
                prop_assert!(l.clues.len() <= 4);
                prop_assert!(l.text.chars().count() <= 256);
                prop_assert!(l.to != ShipId(0) && l.to.0 < 6);
            }
        }
    }
}
