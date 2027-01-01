//! The lookout: the only module that writes into memory.
//!
//! Each round it is called twice: [`on_round_open`] with the view the round
//! starts with, then [`on_round_result`] with what happened in it.

use common::geometry::Map;
use common::islandtrait::island::IslandResponse;
use common::messages::messages::info_types::{Action, Delivered};
use common::shared::Round;
use common::views::{Event, Rejection, ShipStatus, ShipView};

use crate::logbook::Logbook;
use crate::memory::Memory;
use crate::memory::beliefs::ClueSource;
use crate::memory::state::{PendingWait, Sighting};

/// Saves the view of `round` into the state.
///
/// - A `round` older than the one already stored is ignored.
/// - Afloat: copies position, hull, moored and ally; when not moored it
///   clears the mooring and the pending wait.
/// - Sunk: sets `sunk`.
/// - `visible` becomes the other ships in view, and each one is saved as a
///   sighting in `round`.
pub fn on_round_open<T: Map>(mem: &mut Memory<T>, round: Round, view: &ShipView) {
    if round < mem.state.round {
        return;
    }
    let me = mem.sea_map.me();
    let state = &mut mem.state;
    state.round = round;
    match &view.ship_status {
        ShipStatus::Afloat {
            position,
            hull,
            moored,
            ally,
            ..
        } => {
            state.position = *position;
            state.hull = *hull;
            state.moored = *moored;
            state.ally = *ally;
            if !moored {
                state.mooring = None;
                state.wait = None;
            }
        }
        ShipStatus::Sunk { .. } => state.sunk = true,
    }
    state.visible = view
        .ship_position
        .iter()
        .filter_map(|(id, cell)| cell.filter(|_| id != me).map(|c| (id, c)))
        .collect();
    for &(id, cell) in &state.visible {
        state.sightings.insert(id, Sighting { cell, round });
    }
}

/// Saves the events, mail and rejection of `round`.
///
/// - Events are applied in order, see `event_received`.
/// - Clues in letters go to the external clues; candidates do not change.
/// - `NoBerth` or `IslandRefused` after a `Moor` counts a refusal for that
///   island, with a retry after `mooring_pause` rounds.
/// - `NotMoored` clears the mooring and the pending wait.
/// - The rejection is stored as `last_rejection`.
pub fn on_round_result<T: Map>(
    mem: &mut Memory<T>,
    round: Round,
    events: &[Event],
    mail: &[Delivered],
    rejection: Option<Rejection>,
) {
    for event in events {
        event_received(mem, round, event);
    }
    for letter in mail {
        for clue in &letter.clues {
            mem.beliefs
                .record_external(ClueSource::Letter(letter.from, letter.round), *clue);
        }
    }
    let state = &mut mem.state;
    match rejection {
        Some(Rejection::NoBerth | Rejection::IslandRefused) => {
            if let Some(Action::Moor { island }) = state.last_action {
                let island = state.islands.entry(island).or_default();
                island.refusals += 1;
                // usually it is only for a short time
                island.retry_from = round.saturating_add(mem.tuning.mooring_pause);
            }
        }
        Some(Rejection::NotMoored) => {
            state.mooring = None;
            state.wait = None;
        }
        Some(Rejection::AgainstTheWind) => {
            // if our we re going against the wind
            Logbook::new(mem.sea_map.me()).warning(round, "Rejected against the wind: our wind is wrong");
        }
        _ => {}
    }
    state.last_rejection = rejection;
}

/// Applies one event of `round`.
///
/// - Island answers: `Respond` adds the clue, `Wait(n)` sets a pending wait
///   until `round + n`, `NothingMore` marks the island full, `Refused` counts
///   a refusal with a retry after `pause_after_refusal` rounds.
/// - `Moored` sets the mooring and counts it.
/// - `Declared` removes the cell from the candidates.
/// - `Fired` at us sets `hit_by`; `Sunk` forgets the ship and sets `sunk` if it is us.
/// - `Hit` and `StruckRock` of a rival save its hull, for the gunner.
/// - `Inherited` loot goes to the external clues.
/// - Other events are ignored.
fn event_received<T: Map>(mem: &mut Memory<T>, round: Round, event: &Event) {
    let me = mem.sea_map.me();
    let pause_after_refusal = mem.tuning.pause_after_refusal;
    let state = &mut mem.state;
    match event {
        Event::Answered { island, answer } => match answer {
            IslandResponse::Respond(clue) => {
                state.wait = None;
                if !mem.beliefs.add_island_clue(&mem.sea_map, *island, *clue) {
                    // a true clue can't remove every candidate: something is wrong in our memory
                    Logbook::new(me).warning(round, "Island clue leaves no candidate cell: ignored");
                }
            }
            IslandResponse::Wait(n) => {
                state.wait = Some(PendingWait {
                    island: *island,
                    ask_from_round: round.saturating_add(*n),
                });
                state.islands.entry(*island).or_default().waits.push(*n);
            }
            IslandResponse::NothingMore => {
                state.wait = None;
                mem.beliefs.mark_full(*island);
            }
            IslandResponse::Refused => {
                let island = state.islands.entry(*island).or_default();
                island.refusals += 1;
                island.retry_from = round.saturating_add(pause_after_refusal);
            }
            _ => {}
        },
        Event::Moored { island } => {
            state.mooring = Some(*island);
            state.islands.entry(*island).or_default().moorings += 1;
        }
        Event::Declared { cell, .. } => {
            if let Some(i) = mem.sea_map.index(*cell) {
                mem.beliefs.exclude(i);
            }
        }
        Event::Fired { by, target } if *target == me => state.hit_by = Some((*by, round)),
        Event::Hit { target, hull_left } if *target != me => {
            state.rival_hulls.insert(*target, *hull_left);
        }
        Event::StruckRock { ship } if *ship != me => {
            // a rock takes half of the full hull
            // if we don't know the hull we start from full
            let params = mem.sea_map.params();
            let before = state.rival_hulls.get(ship).copied().unwrap_or(params.hull_strength);
            state
                .rival_hulls
                .insert(*ship, before.saturating_sub(params.rock_damage()));
        }
        Event::Sunk { ship, .. } => {
            state.rival_hulls.remove(ship);
            state.sunk_ships.insert(*ship);
            state.sightings.remove(ship);
            if *ship == me {
                state.sunk = true;
            }
        }
        Event::Inherited { from, clues } => {
            for clue in clues {
                mem.beliefs.record_external(ClueSource::Loot(*from), *clue);
            }
        }
        Event::Fired { .. }
        | Event::Hit { .. }
        | Event::StruckRock { .. }
        | Event::Missed { .. }
        | Event::Repaired { .. }
        | Event::Visitors { .. }
        | Event::AllianceFormed { .. }
        | Event::AllianceBroken { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use common::clues::Clue;
    use common::geometry::DefaultMap;
    use common::shared::{IslandId, ShipId};

    use super::*;
    use crate::test_utils::{VIEW_HULL, cell, map, memory, view};

    const ISLAND: IslandId = IslandId(0);

    fn mem() -> Memory<DefaultMap> {
        memory(map(4, &[]), 7)
    }

    fn clue() -> Clue {
        Clue::Within {
            centre: cell(0, 0),
            radius: 2,
        }
    }

    fn event(mem: &mut Memory<DefaultMap>, round: Round, event: Event) {
        on_round_result(mem, round, &[event], &[], None);
    }

    fn answer(mem: &mut Memory<DefaultMap>, round: Round, answer: IslandResponse) {
        event(mem, round, Event::Answered { island: ISLAND, answer });
    }

    #[test]
    fn round_open_copies_view_and_saves_sightings() {
        let mut m = mem();
        let rival = (ShipId(2), cell(-1, 0));
        on_round_open(&mut m, 5, &view(cell(1, 0), true, &[rival]));

        assert_eq!(m.state.round, 5);
        assert_eq!(m.state.position, cell(1, 0));
        assert_eq!(m.state.hull, VIEW_HULL);
        assert!(m.state.moored);
        assert_eq!(m.state.visible, vec![rival]);
        assert_eq!(
            m.state.sightings[&ShipId(2)],
            Sighting {
                cell: rival.1,
                round: 5
            }
        );
    }

    #[test]
    fn older_round_is_ignored() {
        let mut m = mem();
        on_round_open(&mut m, 5, &view(cell(1, 0), true, &[]));
        let before = m.state.clone();
        on_round_open(&mut m, 4, &view(cell(0, 0), false, &[(ShipId(3), cell(2, 0))]));
        assert_eq!(m.state, before);
    }

    #[test]
    fn not_moored_clears_mooring_and_wait() {
        let mut m = mem();
        m.state.mooring = Some(ISLAND);
        m.state.wait = Some(PendingWait {
            island: ISLAND,
            ask_from_round: 9,
        });
        on_round_open(&mut m, 1, &view(cell(1, 0), false, &[]));
        assert_eq!(m.state.mooring, None);
        assert_eq!(m.state.wait, None);
    }

    #[test]
    fn respond_adds_clue_to_beliefs() {
        let mut m = mem();
        answer(&mut m, 3, IslandResponse::Respond(clue()));
        assert_eq!(m.beliefs.clues(ISLAND), &[clue()]);
    }

    #[test]
    fn wait_sets_pending_wait() {
        let mut m = mem();
        answer(&mut m, 3, IslandResponse::Wait(4));
        let wait = PendingWait {
            island: ISLAND,
            ask_from_round: 7,
        };
        assert_eq!(m.state.wait, Some(wait));
        assert_eq!(m.state.islands[&ISLAND].waits, vec![4]);
    }

    #[test]
    fn nothing_more_marks_island_full() {
        let mut m = mem();
        answer(&mut m, 3, IslandResponse::NothingMore);
        assert!(m.beliefs.is_full(ISLAND));
    }

    #[test]
    fn refused_adds_refusal_and_sets_retry_from() {
        let mut m = mem();
        answer(&mut m, 3, IslandResponse::Refused);
        let seen = &m.state.islands[&ISLAND];
        assert_eq!(seen.refusals, 1);
        assert_eq!(seen.retry_from, 3 + m.tuning.pause_after_refusal);
    }

    #[test]
    fn moored_sets_mooring_and_counts_it() {
        let mut m = mem();
        event(&mut m, 3, Event::Moored { island: ISLAND });
        assert_eq!(m.state.mooring, Some(ISLAND));
        assert_eq!(m.state.islands[&ISLAND].moorings, 1);
    }

    #[test]
    fn declared_cell_leaves_candidates() {
        let mut m = mem();
        let (i, n) = (m.beliefs.candidates()[0], m.beliefs.n());
        let declared = m.sea_map.cell(i).unwrap();
        event(
            &mut m,
            3,
            Event::Declared {
                ship: ShipId(3),
                cell: declared,
            },
        );
        assert!(!m.beliefs.contains(i));
        assert_eq!(m.beliefs.n(), n - 1);
    }

    #[test]
    fn fired_at_us_sets_hit_by() {
        let mut m = mem();
        event(
            &mut m,
            3,
            Event::Fired {
                by: ShipId(1),
                target: ShipId(2),
            },
        );
        assert_eq!(m.state.hit_by, None);
        event(
            &mut m,
            4,
            Event::Fired {
                by: ShipId(1),
                target: ShipId(0),
            },
        );
        assert_eq!(m.state.hit_by, Some((ShipId(1), 4)));
    }

    #[test]
    fn sunk_of_us_sets_sunk() {
        let mut m = mem();
        event(
            &mut m,
            3,
            Event::Sunk {
                ship: ShipId(0),
                by: Some(ShipId(1)),
            },
        );
        assert!(m.state.sunk);
        assert!(m.state.sunk_ships.contains(&ShipId(0)));
    }

    #[test]
    fn letter_and_loot_go_to_externals() {
        let mut m = mem();
        let before = m.beliefs.candidates().to_vec();
        let letter = Delivered {
            round: 2,
            from: ShipId(1),
            clues: vec![clue()],
            text: String::new(),
        };
        let loot = Event::Inherited {
            from: ShipId(4),
            clues: BTreeSet::from([clue()]),
        };
        on_round_result(&mut m, 3, &[loot], &[letter], None);

        let expected = [
            (ClueSource::Loot(ShipId(4)), clue()),
            (ClueSource::Letter(ShipId(1), 2), clue()),
        ];
        assert_eq!(m.beliefs.externals(), &expected);
        assert_eq!(m.beliefs.candidates(), before);
    }

    #[test]
    fn no_berth_after_moor_adds_refusal() {
        let mut m = mem();
        m.state.last_action = Some(Action::Moor { island: ISLAND });
        on_round_result(&mut m, 10, &[], &[], Some(Rejection::NoBerth));
        let seen = &m.state.islands[&ISLAND];
        assert_eq!(seen.refusals, 1);
        assert_eq!(seen.retry_from, 10 + m.tuning.mooring_pause);
        assert_eq!(m.state.last_rejection, Some(Rejection::NoBerth));
    }

    #[test]
    fn hit_saves_the_hull_of_a_rival_but_not_ours() {
        let mut m = mem();
        event(
            &mut m,
            3,
            Event::Hit {
                target: ShipId(1),
                hull_left: 2,
            },
        );
        event(
            &mut m,
            3,
            Event::Hit {
                target: ShipId(0),
                hull_left: 1,
            },
        );
        assert_eq!(m.state.rival_hulls.get(&ShipId(1)), Some(&2));
        assert_eq!(m.state.rival_hulls.get(&ShipId(0)), None);
    }

    #[test]
    fn struck_rock_takes_the_rock_damage_from_the_hull() {
        let mut m = mem();
        let params = *m.sea_map.params();
        // unknown hull: we start from a full hull
        event(&mut m, 3, Event::StruckRock { ship: ShipId(1) });
        let after_one = params.hull_strength - params.rock_damage();
        assert_eq!(m.state.rival_hulls.get(&ShipId(1)), Some(&after_one));
        // a second rock never goes below 0
        event(&mut m, 4, Event::StruckRock { ship: ShipId(1) });
        assert_eq!(m.state.rival_hulls.get(&ShipId(1)), Some(&0));
    }

    #[test]
    fn sunk_forgets_the_hull_of_the_rival() {
        let mut m = mem();
        m.state.rival_hulls.insert(ShipId(1), 1);
        event(
            &mut m,
            3,
            Event::Sunk {
                ship: ShipId(1),
                by: None,
            },
        );
        assert!(m.state.rival_hulls.is_empty());
    }

    #[test]
    fn against_the_wind_and_impossible_clue_do_not_panic() {
        let mut m = mem();
        on_round_result(&mut m, 3, &[], &[], Some(Rejection::AgainstTheWind));
        assert_eq!(m.state.last_rejection, Some(Rejection::AgainstTheWind));

        // a clue far from every candidate cell is ignored
        let before = m.beliefs.candidates().len();
        let far = Clue::Within {
            centre: cell(40, 0),
            radius: 0,
        };
        answer(&mut m, 4, IslandResponse::Respond(far));
        assert_eq!(m.beliefs.candidates().len(), before);
    }
}
