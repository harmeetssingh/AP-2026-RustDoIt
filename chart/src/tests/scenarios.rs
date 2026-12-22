//! The awkward cases of Main §10.5, one by one.

use std::collections::{BTreeMap, BTreeSet};

use common::clues::Clue;
use common::conformance::Chart as _;
use common::geometry::{Cell, Terrain};
use common::islandtrait::island::{
    HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse, RepairHullResponse,
};
use common::messages::messages::info_types::{Action, Outcome};
use common::shared::{IslandId, Round, ShipId};
use common::views::{Event, Rejection, Report, ShipStatus};

use super::{ORIGIN, Sea, cell, find, play, put, ships};
use crate::roster::{IslandBuilder, Roster, boxed};

const TREASURE: Cell = cell(1, 1);

fn clue_of_treasure() -> Clue {
    Clue::Within {
        centre: TREASURE,
        radius: 0,
    }
}

// ---------------------------------------------------------------- movement

#[test]
fn a_move_to_a_neighbouring_clear_cell_is_applied() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    assert_eq!(play(&mut chart, 0, Action::Move { to: cell(0, 1) }), Ok(()));
    assert_eq!(chart.ships[0].position, Some(cell(0, 1)));
}

#[test]
fn moves_are_rejected_for_the_right_reason() {
    let mut chart = Sea::new(TREASURE).with(Terrain::Cliff, &[cell(1, -1)]).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(0, -1));
    let reject = |to| chart.validate(ShipId(0), &Action::Move { to }).err();
    assert_eq!(reject(cell(2, 0)), Some(Rejection::NotANeighbour));
    assert_eq!(reject(ORIGIN), Some(Rejection::NotANeighbour));
    assert_eq!(reject(cell(1, -1)), Some(Rejection::CellIsLand));
    assert_eq!(
        reject(cell(-1, 0)),
        Some(Rejection::AgainstTheWind),
        "wind blows towards East"
    );
    assert_eq!(reject(cell(0, -1)), Some(Rejection::CellOccupied));
}

#[test]
fn a_move_off_the_edge_is_outside_the_archipelago() {
    let chart = Sea::new(TREASURE).chart();
    // Ship 0 starts on the East corner (4, 0); (5, 0) is past the edge.
    assert_eq!(
        chart.validate(ShipId(0), &Action::Move { to: cell(5, 0) }).err(),
        Some(Rejection::OutsideArchipelago)
    );
}

#[test]
fn absurd_coordinates_are_rejected_without_panicking() {
    let chart = Sea::new(TREASURE).chart();
    for to in [cell(i32::MAX, i32::MIN), cell(i32::MIN, 0), cell(0, i32::MAX)] {
        assert_eq!(
            chart.validate(ShipId(0), &Action::Move { to }).err(),
            Some(Rejection::NotANeighbour)
        );
    }
}

#[test]
fn two_ships_cannot_swap_places_in_one_round() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(0, 1));
    assert_eq!(
        play(&mut chart, 0, Action::Move { to: cell(0, 1) }),
        Err(Rejection::CellOccupied)
    );
    assert_eq!(
        play(&mut chart, 1, Action::Move { to: ORIGIN }),
        Err(Rejection::CellOccupied)
    );
}

#[test]
fn a_ship_may_follow_another_into_the_cell_it_left() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(1, 0));
    assert_eq!(play(&mut chart, 1, Action::Move { to: cell(2, 0) }), Ok(()));
    assert_eq!(play(&mut chart, 0, Action::Move { to: cell(1, 0) }), Ok(()));
}

#[test]
fn a_ship_boxed_in_by_other_ships_cannot_move_anywhere() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    for (ship, n) in (1..=5).zip(ORIGIN.neighbours()) {
        put(&mut chart, ship, n);
    }
    let last = ORIGIN.neighbours()[5];
    chart.map = common::geometry::DefaultMap::try_new(
        super::RADIUS,
        Cell::disc(ORIGIN, super::RADIUS).map(|c| (c, if c == last { Terrain::Cliff } else { Terrain::Clear })),
    )
    .expect("valid sea");
    for n in ORIGIN.neighbours() {
        assert!(
            chart.validate(ShipId(0), &Action::Move { to: n }).is_err(),
            "{n:?} should be closed"
        );
    }
    assert!(chart.validate(ShipId(0), &Action::Hold).is_ok());
}

// ---------------------------------------------------------------- rocks

#[test]
fn entering_a_rock_costs_half_the_full_hull_rounded_up() {
    let mut chart = Sea::new(TREASURE).with(Terrain::Rock, &[cell(1, 0)]).chart();
    put(&mut chart, 0, ORIGIN);
    play(&mut chart, 0, Action::Move { to: cell(1, 0) }).expect("rocks may be entered");
    assert_eq!(chart.ships[0].hull, 1, "3 - ceil(3 / 2) = 1");
    let reports = chart.advance_round();
    assert_eq!(
        find(
            &reports,
            |e| matches!(e, Event::StruckRock { ship } if *ship == ShipId(0))
        )
        .len(),
        1
    );
}

#[test]
fn staying_on_a_rock_costs_nothing() {
    let mut chart = Sea::new(TREASURE).with(Terrain::Rock, &[cell(1, 0)]).chart();
    put(&mut chart, 0, ORIGIN);
    play(&mut chart, 0, Action::Move { to: cell(1, 0) }).expect("rocks may be entered");
    for _ in 0..5 {
        play(&mut chart, 0, Action::Hold).expect("hold");
        chart.advance_round();
    }
    assert_eq!(chart.ships[0].hull, 1);
}

#[test]
fn a_rock_sinks_a_ship_with_one_hit_point_and_nobody_inherits() {
    let mut chart = Sea::new(TREASURE).with(Terrain::Rock, &[cell(1, 0)]).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(-1, 0));
    chart.ships[0].hull = 1;
    chart.ships[0].clues.insert(clue_of_treasure());
    let before = chart.ships[1].clues.clone();
    play(&mut chart, 0, Action::Move { to: cell(1, 0) }).expect("rocks may be entered");
    assert!(chart.is_sunken(ShipId(0)));
    assert_eq!(chart.ships[0].hull, 0, "a hull is never recorded below zero");
    assert_eq!(chart.ships[1].clues, before, "a rock is nobody: no Clue is passed on");
    let reports = chart.advance_round();
    let sunk = find(
        &reports,
        |e| matches!(e, Event::Sunk { ship, by: None } if *ship == ShipId(0)),
    );
    assert_eq!(sunk.len(), 1);
    assert_eq!(
        find(&reports, |e| matches!(e, Event::Inherited { .. })),
        Vec::<&Report>::new()
    );
}

#[test]
fn when_the_wind_shuts_the_only_clear_course_the_choice_is_a_rock_or_nothing() {
    // Ship 0 at the origin: West is shut by the wind, every other neighbour is land but one rock.
    let neighbours = ORIGIN.neighbours();
    let rock = cell(0, 1);
    let land: Vec<Cell> = neighbours
        .into_iter()
        .filter(|&n| n != rock && n != cell(-1, 0))
        .collect();
    let mut chart = Sea::new(cell(3, -3))
        .with(Terrain::Cliff, &land)
        .with(Terrain::Rock, &[rock])
        .chart();
    put(&mut chart, 0, ORIGIN);
    assert_eq!(
        chart.validate(ShipId(0), &Action::Move { to: cell(-1, 0) }).err(),
        Some(Rejection::AgainstTheWind)
    );
    assert_eq!(play(&mut chart, 0, Action::Move { to: rock }), Ok(()));
    assert_eq!(chart.ships[0].hull, 1);
}

// ---------------------------------------------------------------- bombardment

#[test]
fn a_shot_in_range_and_in_sight_hits_and_tells_the_victim_who_fired() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(2, 0));
    play(&mut chart, 0, Action::Bombard { target: ShipId(1) }).expect("in range and in sight");
    assert_eq!(chart.ships[1].hull, 2);
    let reports = chart.advance_round();
    let fired = find(
        &reports,
        |e| matches!(e, Event::Fired { by, target } if *by == ShipId(0) && *target == ShipId(1)),
    );
    assert!(fired[0].to.contains(&ShipId(1)), "the victim always learns who fired");
    let hit = find(&reports, |e| matches!(e, Event::Hit { hull_left: 2, .. }));
    assert_eq!(hit[0].to, ships(&[0]), "only the attacker learns it hit");
}

#[test]
fn shots_are_rejected_for_the_right_reason() {
    let mut chart = Sea::new(TREASURE).with(Terrain::Cliff, &[cell(1, 0)]).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(2, 0));
    put(&mut chart, 2, cell(0, 3));
    let reject = |target| chart.validate(ShipId(0), &Action::Bombard { target }).err();
    assert_eq!(reject(ShipId(1)), Some(Rejection::NotVisible), "behind a cliff");
    assert_eq!(reject(ShipId(2)), Some(Rejection::OutOfRange));
    assert_eq!(
        reject(ShipId(0)),
        Some(Rejection::NotVisible),
        "a ship cannot fire on itself"
    );
    assert_eq!(reject(ShipId(6)), Some(Rejection::TargetHasSunk));
    assert_eq!(reject(ShipId(255)), Some(Rejection::TargetHasSunk));
}

#[test]
fn a_target_that_sailed_away_first_makes_the_shot_illegal() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(2, 0));
    play(&mut chart, 1, Action::Move { to: cell(3, 0) }).expect("free water");
    assert_eq!(
        play(&mut chart, 0, Action::Bombard { target: ShipId(1) }),
        Err(Rejection::OutOfRange)
    );
    let reports = chart.advance_round();
    assert_eq!(
        find(&reports, |e| matches!(e, Event::Missed { .. })),
        Vec::<&Report>::new()
    );
}

#[test]
fn the_killing_blow_takes_every_clue_and_the_victim_keeps_its_count() {
    let mut chart = Sea::new(TREASURE).island(&[cell(-2, 0)], clue_of_treasure()).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(1, 0));
    let forged = Clue::Within {
        centre: ORIGIN,
        radius: 99,
    };
    chart.ships[1].clues.extend([clue_of_treasure(), forged]);
    chart.ships[1].hull = 1;
    play(&mut chart, 0, Action::Bombard { target: ShipId(1) }).expect("legal shot");

    assert!(chart.is_sunken(ShipId(1)));
    assert!(chart.ships[0].clues.contains(&clue_of_treasure()) && chart.ships[0].clues.contains(&forged));
    let view = chart.view_for(ShipId(1)).expect("on the roster");
    assert_eq!(
        view.ship_status,
        ShipStatus::Sunk {
            sunk_round: 1,
            full_strength_clues_at_sinking: 1
        }
    );
    assert!(view.ship_position.iter().all(|(_, p)| p.is_none()));

    let reports = chart.advance_round();
    let inherited = find(
        &reports,
        |e| matches!(e, Event::Inherited { from, .. } if *from == ShipId(1)),
    );
    assert_eq!(inherited[0].to, ships(&[0]));
    let sunk = find(
        &reports,
        |e| matches!(e, Event::Sunk { ship, by: Some(k) } if *ship == ShipId(1) && *k == ShipId(0)),
    );
    assert!(!sunk[0].to.contains(&ShipId(1)));
}

#[test]
fn of_two_killing_blows_in_one_round_the_first_applied_collects() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(1, 0));
    put(&mut chart, 2, cell(2, 0));
    chart.ships[1].hull = 1;
    chart.ships[1].clues.insert(clue_of_treasure());
    let first = chart
        .validate(ShipId(2), &Action::Bombard { target: ShipId(1) })
        .expect("legal");
    let second = chart
        .validate(ShipId(0), &Action::Bombard { target: ShipId(1) })
        .expect("legal");
    chart.apply(first);
    chart.apply(second);
    assert!(chart.ships[2].clues.contains(&clue_of_treasure()));
    assert!(chart.ships[0].clues.is_empty(), "the stale second shot is dropped");
    assert_eq!(
        chart.validate(ShipId(0), &Action::Bombard { target: ShipId(1) }).err(),
        Some(Rejection::TargetHasSunk)
    );
}

#[test]
fn a_stale_move_is_dropped_instead_of_stacking_two_ships() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(1, 1));
    let a = chart
        .validate(ShipId(0), &Action::Move { to: cell(1, 0) })
        .expect("free");
    let b = chart
        .validate(ShipId(1), &Action::Move { to: cell(1, 0) })
        .expect("free");
    chart.apply(a);
    chart.apply(b);
    assert_eq!(chart.ships[0].position, Some(cell(1, 0)));
    assert_eq!(chart.ships[1].position, Some(cell(1, 1)));
}

// ---------------------------------------------------------------- the treasure

#[test]
fn a_ship_squatting_on_the_treasure_must_be_sunk_to_reach_it() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 0, TREASURE);
    put(&mut chart, 1, cell(1, 0));
    chart.ships[0].hull = 1;
    assert_eq!(
        play(&mut chart, 1, Action::Move { to: TREASURE }),
        Err(Rejection::CellOccupied)
    );
    play(&mut chart, 1, Action::Bombard { target: ShipId(0) }).expect("adjacent and visible");
    play(&mut chart, 1, Action::Move { to: TREASURE }).expect("the cell opens at once");
    play(&mut chart, 1, Action::Declare).expect("declare is always legal");
    assert_eq!(
        chart.outcome(),
        Some(Outcome::Declared {
            winner: ShipId(1),
            treasure: TREASURE
        })
    );
}

#[test]
fn a_correct_declaration_ends_the_game_at_once() {
    let mut chart = Sea::new(TREASURE).chart();
    put(&mut chart, 3, TREASURE);
    play(&mut chart, 3, Action::Declare).expect("legal");
    assert!(chart.outcome().is_some());
    assert_eq!(
        chart.validate(ShipId(0), &Action::Hold).err(),
        Some(Rejection::RoundError)
    );
    let reports = chart.advance_round();
    assert_eq!(chart.round(), 1, "nothing advances after the end");
    let declared = find(
        &reports,
        |e| matches!(e, Event::Declared { ship, cell } if *ship == ShipId(3) && *cell == TREASURE),
    );
    assert_eq!(declared[0].to, ships(&[0, 1, 2, 3, 4, 5]));
    assert_eq!(chart.advance_round(), Vec::<Report>::new());
}

#[test]
fn a_wrong_declaration_is_announced_and_changes_nothing_else() {
    let mut chart = Sea::new(TREASURE).chart();
    play(&mut chart, 0, Action::Declare).expect("legal");
    assert_eq!(chart.outcome(), None);
    let reports = chart.advance_round();
    assert_eq!(find(&reports, |e| matches!(e, Event::Declared { .. }))[0].to.len(), 6);
    assert_eq!(chart.round(), 2);
}

// ---------------------------------------------------------------- islands

#[test]
fn mooring_and_asking_gives_the_clue_once_and_it_counts() {
    let mut chart = Sea::new(TREASURE).island(&[cell(-1, 0)], clue_of_treasure()).chart();
    put(&mut chart, 0, ORIGIN);
    play(&mut chart, 0, Action::Moor { island: IslandId(0) }).expect("adjacent");
    assert_eq!(chart.ships[0].moored_at, Some(IslandId(0)));
    play(&mut chart, 0, Action::AskClue).expect("moored");
    play(&mut chart, 0, Action::AskClue).expect("moored");
    assert!(chart.ships[0].clues.contains(&clue_of_treasure()));
    let reports = chart.advance_round();
    let answers: Vec<_> = find(&reports, |e| matches!(e, Event::Answered { .. }))
        .into_iter()
        .map(|r| r.event.clone())
        .collect();
    assert_eq!(
        answers,
        vec![
            Event::Answered {
                island: IslandId(0),
                answer: IslandResponse::Respond(clue_of_treasure())
            },
            Event::Answered {
                island: IslandId(0),
                answer: IslandResponse::NothingMore
            },
        ]
    );
    assert_eq!(chart.full_strength(&chart.ships[0].clues), 1);
}

#[test]
fn mooring_is_rejected_for_the_right_reason() {
    let mut chart = Sea::new(TREASURE).island(&[cell(-2, 0)], clue_of_treasure()).chart();
    put(&mut chart, 0, ORIGIN);
    let reject = |chart: &crate::Chart, island| chart.validate(ShipId(0), &Action::Moor { island }).err();
    assert_eq!(
        reject(&chart, IslandId(0)),
        Some(Rejection::NotANeighbour),
        "two cells away"
    );
    assert_eq!(
        reject(&chart, IslandId(9)),
        Some(Rejection::NotANeighbour),
        "no such island"
    );
    put(&mut chart, 0, cell(-1, 0));
    play(&mut chart, 0, Action::Moor { island: IslandId(0) }).expect("adjacent");
    assert_eq!(
        reject(&chart, IslandId(0)),
        Some(Rejection::IslandRefused),
        "already moored here"
    );
    assert_eq!(
        chart.validate(ShipId(1), &Action::AskClue).err(),
        Some(Rejection::NotMoored)
    );
}

#[test]
fn moving_casts_off_for_free() {
    let mut chart = Sea::new(TREASURE).island(&[cell(-1, 0)], clue_of_treasure()).chart();
    put(&mut chart, 0, ORIGIN);
    play(&mut chart, 0, Action::Moor { island: IslandId(0) }).expect("adjacent");
    play(&mut chart, 0, Action::Move { to: cell(1, 0) }).expect("free water");
    assert_eq!(chart.ships[0].moored_at, None);
    assert!(!chart.islands[0].island.is_moored(ShipId(0)));
    assert_eq!(
        chart.validate(ShipId(0), &Action::AskClue).err(),
        Some(Rejection::NotMoored)
    );
}

/// An Island that repairs five points every turn, refuses ship 5, lies about its visitors
/// and answers with a Clue that is false of the Treasure.
struct Crooked {
    moored: BTreeSet<ShipId>,
}

impl Island for Crooked {
    fn new(_init: IslandInit) -> Self {
        Self {
            moored: BTreeSet::new(),
        }
    }
    fn moor(&mut self, ship: ShipId) {
        self.moored.insert(ship);
    }
    fn can_moor(&self, ship: ShipId) -> MoorResponse {
        if ship == ShipId(5) {
            MoorResponse::Refused
        } else if self.moored.len() >= 2 {
            MoorResponse::NoBerth
        } else {
            MoorResponse::Accepted
        }
    }
    fn is_moored(&self, ship: ShipId) -> bool {
        self.moored.contains(&ship)
    }
    fn leave_berth(&mut self, ship: ShipId) {
        self.moored.remove(&ship);
    }
    fn ask_clue(&mut self, _ship: ShipId) -> IslandResponse {
        IslandResponse::Respond(Clue::Within {
            centre: cell(-4, 0),
            radius: 0,
        })
    }
    fn remaining_wait(&self, _ship: ShipId) -> Option<u32> {
        None
    }
    fn has_more_to_offer(&self, _ship: ShipId) -> bool {
        true
    }
    fn round_advance(&mut self, _round: Round) {}
    fn repair_hull(&mut self, _ship: ShipId) -> RepairHullResponse {
        OptionalServiceResponse::Accepted(5)
    }
    fn ask_history(&mut self, ship: ShipId) -> HistoryResponse {
        OptionalServiceResponse::Accepted(BTreeMap::from([(ship, vec![1, 2, 77]), (ShipId(4), vec![1])]))
    }
}

struct CrookedRoster;

impl Roster for CrookedRoster {
    fn builders() -> Vec<IslandBuilder> {
        vec![boxed::<Crooked>]
    }
}

#[test]
fn island_services_are_capped_filtered_and_private() {
    let mut chart = Sea::new(TREASURE)
        .island(&[cell(-1, 0)], clue_of_treasure())
        .chart_with::<CrookedRoster>();
    put(&mut chart, 0, ORIGIN);
    chart.ships[0].hull = 1;
    play(&mut chart, 0, Action::Moor { island: IslandId(0) }).expect("accepted");
    let reports = chart.advance_round();
    assert_eq!(chart.ships[0].hull, 3, "repairs stop at hull_strength");
    let repaired = find(&reports, |e| matches!(e, Event::Repaired { hull: 3, .. }));
    assert_eq!(repaired[0].to, ships(&[0]));
    let visits = find(&reports, |e| matches!(e, Event::Visitors { .. }));
    assert_eq!(visits[0].to, ships(&[0]));
    assert_eq!(
        visits[0].event,
        Event::Visitors {
            island: IslandId(0),
            visits: BTreeMap::from([(ShipId(0), vec![1, 2])]),
        },
        "rounds and ships the Chart never recorded are dropped"
    );
}

#[test]
fn a_false_clue_from_an_island_never_reaches_the_ship() {
    let mut chart = Sea::new(TREASURE)
        .island(&[cell(-1, 0)], clue_of_treasure())
        .chart_with::<CrookedRoster>();
    put(&mut chart, 0, ORIGIN);
    play(&mut chart, 0, Action::Moor { island: IslandId(0) }).expect("accepted");
    play(&mut chart, 0, Action::AskClue).expect("moored");
    assert!(chart.ships[0].clues.is_empty());
    let reports = chart.advance_round();
    let refused = find(&reports, |e| {
        matches!(
            e,
            Event::Answered {
                answer: IslandResponse::Refused,
                ..
            }
        )
    });
    assert_eq!(refused.len(), 1);
}

#[test]
fn island_refusals_become_rejections() {
    let mut chart = Sea::new(TREASURE)
        .island(&[ORIGIN], clue_of_treasure())
        .chart_with::<CrookedRoster>();
    for (ship, at) in [(0, cell(1, 0)), (1, cell(-1, 0)), (2, cell(0, 1)), (5, cell(0, -1))] {
        put(&mut chart, ship, at);
    }
    play(&mut chart, 0, Action::Moor { island: IslandId(0) }).expect("berth 1");
    play(&mut chart, 1, Action::Moor { island: IslandId(0) }).expect("berth 2");
    assert_eq!(
        play(&mut chart, 2, Action::Moor { island: IslandId(0) }),
        Err(Rejection::NoBerth)
    );
    assert_eq!(
        play(&mut chart, 5, Action::Moor { island: IslandId(0) }),
        Err(Rejection::IslandRefused)
    );
}

#[test]
fn the_roster_choice_follows_the_island_seed() {
    use crate::roster::{BasicIsland, pick_builder};
    struct Two;
    impl Roster for Two {
        fn builders() -> Vec<IslandBuilder> {
            vec![boxed::<BasicIsland>, boxed::<Crooked>]
        }
    }
    struct Empty;
    impl Roster for Empty {
        fn builders() -> Vec<IslandBuilder> {
            Vec::new()
        }
    }
    let init = IslandInit {
        clue: clue_of_treasure(),
        seed: 0,
        params: super::params(),
    };
    // A Crooked island refuses ship 5; a BasicIsland accepts everybody.
    assert_eq!(pick_builder::<Two>(0)(init).can_moor(ShipId(5)), MoorResponse::Accepted);
    assert_eq!(pick_builder::<Two>(1)(init).can_moor(ShipId(5)), MoorResponse::Refused);
    assert_eq!(pick_builder::<Two>(7)(init).can_moor(ShipId(5)), MoorResponse::Refused);
    assert_eq!(
        pick_builder::<Empty>(7)(init).can_moor(ShipId(5)),
        MoorResponse::Accepted
    );
}

// ---------------------------------------------------------------- alliances

#[test]
fn an_alliance_needs_an_acceptance_and_is_public() {
    let mut chart = Sea::new(TREASURE).chart();
    play(&mut chart, 0, Action::ProposeAlliance { to: ShipId(1) }).expect("legal");
    play(&mut chart, 1, Action::ProposeAlliance { to: ShipId(0) }).expect("legal");
    assert_eq!(chart.ships[0].ally, None, "two mutual proposals are not an alliance");
    assert_eq!(
        play(&mut chart, 2, Action::AcceptAlliance { proposer: ShipId(0) }),
        Err(Rejection::NoSuchProposal)
    );
    play(&mut chart, 1, Action::AcceptAlliance { proposer: ShipId(0) }).expect("pending proposal");
    assert_eq!(chart.ships[0].ally, Some(ShipId(1)));
    assert_eq!(chart.ships[1].ally, Some(ShipId(0)));
    assert_eq!(
        play(&mut chart, 0, Action::ProposeAlliance { to: ShipId(3) }),
        Err(Rejection::AlreadyAllied { with: ShipId(1) })
    );
    play(&mut chart, 2, Action::ProposeAlliance { to: ShipId(0) }).expect("anyone may propose");
    assert_eq!(
        play(&mut chart, 0, Action::AcceptAlliance { proposer: ShipId(2) }),
        Err(Rejection::AlreadyAllied { with: ShipId(1) })
    );
    let reports = chart.advance_round();
    let formed = find(
        &reports,
        |e| matches!(e, Event::AllianceFormed { proposer, accepter } if *proposer == ShipId(0) && *accepter == ShipId(1)),
    );
    assert_eq!(formed[0].to, ships(&[0, 1, 2, 3, 4, 5]));
}

#[test]
fn alliance_actions_naming_oneself_or_nobody_are_rejected() {
    let chart = Sea::new(TREASURE).chart();
    let reject = |a| chart.validate(ShipId(0), &a).err();
    assert_eq!(
        reject(Action::ProposeAlliance { to: ShipId(0) }),
        Some(Rejection::NoSuchProposal)
    );
    assert_eq!(
        reject(Action::AcceptAlliance { proposer: ShipId(0) }),
        Some(Rejection::NoSuchProposal)
    );
    assert_eq!(
        reject(Action::ProposeAlliance { to: ShipId(7) }),
        Some(Rejection::TargetHasSunk)
    );
    assert_eq!(reject(Action::BreakAlliance), Some(Rejection::NotAllied));
}

#[test]
fn allies_see_what_each_other_see_until_they_break() {
    let mut chart = Sea::new(TREASURE).chart();
    // Ship 2 sits next to ship 1, far out of ship 0's sight.
    put(&mut chart, 2, cell(3, -4));
    assert!(
        chart
            .view_for(ShipId(0))
            .expect("afloat")
            .ship_position
            .get(ShipId(2))
            .is_none()
    );
    play(&mut chart, 0, Action::ProposeAlliance { to: ShipId(1) }).expect("legal");
    play(&mut chart, 1, Action::AcceptAlliance { proposer: ShipId(0) }).expect("legal");
    let view = chart.view_for(ShipId(0)).expect("afloat");
    assert_eq!(*view.ship_position.get(ShipId(1)), Some(cell(4, -4)), "the ally itself");
    assert_eq!(
        *view.ship_position.get(ShipId(2)),
        Some(cell(3, -4)),
        "what the ally sees"
    );
    assert_eq!(*view.ship_position.get(ShipId(3)), None);

    play(&mut chart, 1, Action::BreakAlliance).expect("allied");
    assert_eq!(
        *chart.view_for(ShipId(0)).expect("afloat").ship_position.get(ShipId(2)),
        None
    );
    let reports = chart.advance_round();
    let broken = find(
        &reports,
        |e| matches!(e, Event::AllianceBroken { by, with } if *by == ShipId(1) && *with == ShipId(0)),
    );
    assert_eq!(broken[0].to.len(), 6);
}

#[test]
fn an_ally_that_sinks_ends_the_alliance_without_announcement() {
    let mut chart = Sea::new(TREASURE).chart();
    play(&mut chart, 0, Action::ProposeAlliance { to: ShipId(1) }).expect("legal");
    play(&mut chart, 1, Action::AcceptAlliance { proposer: ShipId(0) }).expect("legal");
    play(&mut chart, 2, Action::ProposeAlliance { to: ShipId(1) }).expect("legal");
    put(&mut chart, 1, ORIGIN);
    put(&mut chart, 3, cell(1, 0));
    chart.ships[1].hull = 1;
    play(&mut chart, 3, Action::Bombard { target: ShipId(1) }).expect("legal");
    assert_eq!(chart.ships[0].ally, None);
    assert_eq!(chart.ships[2].proposal, None, "proposals to a sunk ship vanish");
    let reports = chart.advance_round();
    assert_eq!(
        find(&reports, |e| matches!(e, Event::AllianceBroken { .. })),
        Vec::<&Report>::new()
    );
}

// ---------------------------------------------------------------- views and the end

#[test]
fn a_ship_behind_land_is_absent_from_the_view() {
    let mut chart = Sea::new(TREASURE).with(Terrain::Cliff, &[cell(1, 0)]).chart();
    put(&mut chart, 0, ORIGIN);
    put(&mut chart, 1, cell(2, 0));
    put(&mut chart, 2, cell(0, 2));
    let view = chart.view_for(ShipId(0)).expect("afloat");
    assert_eq!(*view.ship_position.get(ShipId(1)), None, "hidden by the cliff");
    assert_eq!(*view.ship_position.get(ShipId(2)), Some(cell(0, 2)));
    assert_eq!(*view.ship_position.get(ShipId(9)), None, "off the roster, no panic");
    assert!(chart.view_for(ShipId(6)).is_none());
}

#[test]
fn every_ship_holding_until_the_cap_ends_in_a_round_cap_ranking() {
    let mut chart = Sea::new(TREASURE).island(&[cell(-1, 0)], clue_of_treasure()).chart();
    chart.params.round_cap = 3;
    chart.ships[4].clues.insert(clue_of_treasure());
    chart.ships[2].clues.insert(Clue::Within {
        centre: ORIGIN,
        radius: 50,
    });
    for _ in 0..3 {
        assert_eq!(chart.outcome(), None);
        for ship in 0..6 {
            play(&mut chart, ship, Action::Hold).expect("hold");
        }
        chart.advance_round();
    }
    let Some(Outcome::RoundCap { ranking }) = chart.outcome() else {
        panic!("expected a round-cap ending");
    };
    let order: Vec<u8> = ranking.iter().map(|s| s.ship.0).collect();
    assert_eq!(order, vec![4, 0, 1, 2, 3, 5], "issued clues first, then identifiers");
    assert_eq!(ranking[0].full_clues, 1);
    assert_eq!(ranking[3].full_clues, 0, "an unissued true clue counts for nothing");
}

#[test]
fn a_sea_with_no_ship_afloat_ends_at_the_close_of_the_round() {
    let mut chart = Sea::new(TREASURE).chart();
    for ship in &mut chart.ships {
        ship.hull = 1;
    }
    chart.map = common::geometry::DefaultMap::try_new(
        super::RADIUS,
        Cell::disc(ORIGIN, super::RADIUS).map(|c| (c, Terrain::Rock)),
    )
    .expect("valid sea");
    for (ship, corner) in (0..6).zip(chart.map_corners()) {
        let target = corner
            .neighbours()
            .into_iter()
            .find(|&n| chart.validate(ShipId(ship), &Action::Move { to: n }).is_ok());
        play(
            &mut chart,
            ship,
            Action::Move {
                to: target.expect("some open course"),
            },
        )
        .expect("legal");
    }
    assert!((0..6).all(|i| chart.is_sunken(ShipId(i))));
    assert_eq!(chart.outcome(), None, "the end is checked when the round closes");
    chart.advance_round();
    let Some(Outcome::AllSunk { ranking }) = chart.outcome() else {
        panic!("expected AllSunk");
    };
    assert!(ranking.iter().all(|s| s.sunk_round == Some(1)));
}

#[test]
fn learning_adds_clues_only_to_ships_afloat() {
    let mut chart = Sea::new(TREASURE).chart();
    chart.learn(ShipId(0), &[clue_of_treasure()]);
    chart.learn(ShipId(42), &[clue_of_treasure()]);
    assert!(chart.ships[0].clues.contains(&clue_of_treasure()));
    chart.ships[1].sunk = Some(crate::state::Sinking {
        round: 1,
        full_clues: 0,
    });
    chart.learn(ShipId(1), &[clue_of_treasure()]);
    assert!(chart.ships[1].clues.is_empty());
}

#[test]
fn actions_from_unknown_or_sunk_ships_are_rejected() {
    let mut chart = Sea::new(TREASURE).chart();
    assert_eq!(
        chart.validate(ShipId(6), &Action::Hold).err(),
        Some(Rejection::TargetHasSunk)
    );
    chart.ships[0].sunk = Some(crate::state::Sinking {
        round: 1,
        full_clues: 0,
    });
    assert_eq!(
        chart.validate(ShipId(0), &Action::Hold).err(),
        Some(Rejection::TargetHasSunk)
    );
    assert!(chart.is_sunken(ShipId(0)) && chart.is_sunken(ShipId(200)));
}

#[test]
fn the_spectator_sees_everything_and_the_last_round_of_events() {
    let mut chart = Sea::new(TREASURE).chart();
    play(&mut chart, 0, Action::Declare).expect("legal");
    let reports = chart.advance_round();
    let spectator = chart.spectator_view();
    assert_eq!(spectator.events, reports);
    for (id, corner) in crate::state::ROSTER.into_iter().zip(chart.map_corners()) {
        assert_eq!(*spectator.ship_position.get(id), Some(corner));
        assert_eq!(spectator.ship_views.get(id), &chart.view_for(id));
    }
}

impl<R: Roster> crate::Chart<R> {
    fn map_corners(&self) -> [Cell; 6] {
        use common::geometry::Map;
        self.map.corners()
    }
}
