//! Invariants that must hold whatever the Ships do (Main §10.5), checked on generated seas
//! with random and hostile actions.

use std::collections::BTreeSet;

use common::conformance::Chart as _;
use common::geometry::{Cell, Direction, Map, visible};
use common::messages::messages::info_types::Action;
use common::shared::{IslandId, Params, ShipId};
use common::views::{Event, Report, ShipStatus};
use common::wind::wind_at;
use proptest::prelude::*;

use crate::chart::Chart;
use crate::state::{ROSTER, ShipState};

const DIRECTIONS: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

fn small_params() -> Params {
    Params::default()
        .with_archipelago_radius(7)
        .with_vision_range(3)
        .with_island_count(3)
        .with_cliff_count(3)
        .with_rock_count(8)
        .with_round_cap(40)
}

/// A generated Chart, trying a few seeds from `seed` on.
fn generated(seed: u64) -> Chart {
    (0..200)
        .find_map(|k| Chart::generate(seed.wrapping_add(k), &small_params()).ok())
        .expect("some seed generates a sea")
}

/// One random choice for one Ship, turned into an action against the current state.
#[derive(Debug, Clone, Copy)]
struct Choice {
    kind: u8,
    direction: usize,
    id: u8,
    far: (i32, i32),
}

fn choice() -> impl Strategy<Value = Choice> {
    (0u8..12, 0usize..6, 0u8..9, (-20i32..20, -20i32..20)).prop_map(|(kind, direction, id, far)| Choice {
        kind,
        direction,
        id,
        far,
    })
}

fn action(chart: &Chart, ship: ShipId, c: Choice) -> Action {
    let here = chart.ships[usize::from(ship.0)].position.unwrap_or(Cell { q: 0, r: 0 });
    match c.kind {
        0..=3 => Action::Move {
            to: here.neighbour(DIRECTIONS[c.direction]),
        },
        4 => Action::Move {
            to: Cell { q: c.far.0, r: c.far.1 },
        },
        5 => Action::Moor { island: IslandId(c.id) },
        6 => Action::AskClue,
        7 => Action::Bombard { target: ShipId(c.id) },
        8 => Action::ProposeAlliance { to: ShipId(c.id) },
        9 => Action::AcceptAlliance { proposer: ShipId(c.id) },
        10 => Action::BreakAlliance,
        _ => {
            if c.id == 0 {
                Action::Declare
            } else {
                Action::Hold
            }
        }
    }
}

fn snapshot(chart: &Chart) -> (Vec<ShipState>, u32, usize, bool) {
    (
        chart.ships.to_vec(),
        chart.round,
        chart.pending.len(),
        chart.outcome.is_some(),
    )
}

/// Plays one round on `chart`, checking the per-action invariants, and returns its reports.
fn play_round(chart: &mut Chart, choices: &[Choice; 6]) -> Result<Vec<Report>, TestCaseError> {
    for (ship, &c) in ROSTER.iter().zip(choices) {
        let action = action(chart, *ship, c);
        let before = snapshot(chart);
        match chart.validate(*ship, &action) {
            Err(_) => prop_assert_eq!(snapshot(chart), before, "a rejected action changed the state"),
            Ok(valid) => {
                let wind = wind_at(chart.weather_seed, chart.round);
                let old = chart.ships.clone();
                chart.apply(valid);
                check_step(chart, &old, *ship, wind)?;
            }
        }
    }
    let reports = chart.advance_round();
    check_state(chart)?;
    check_views(chart)?;
    check_reports(&reports)?;
    Ok(reports)
}

fn check_step(chart: &Chart, old: &[ShipState], ship: ShipId, wind: Direction) -> Result<(), TestCaseError> {
    for (before, after) in old.iter().zip(&chart.ships) {
        if after.is_afloat() {
            prop_assert!(after.clues.is_superset(&before.clues), "an afloat ship lost clues");
        }
    }
    let i = usize::from(ship.0);
    if let (Some(from), Some(to)) = (old[i].position, chart.ships[i].position) {
        prop_assert!(from.distance(to) <= 1, "moved more than one cell");
        if from != to {
            let d = DIRECTIONS
                .into_iter()
                .find(|&d| from.neighbour(d) == to)
                .expect("a neighbour");
            prop_assert!(d.relative_angle(wind) != 3, "sailed into the wind");
        }
    }
    check_state(chart)
}

fn check_state(chart: &Chart) -> Result<(), TestCaseError> {
    let mut occupied = BTreeSet::new();
    for ship in &chart.ships {
        if let Some(cell) = ship.afloat_at() {
            prop_assert!(chart.map.is_water(cell), "a ship on land or outside the sea");
            prop_assert!(occupied.insert(cell), "two ships in one cell");
            prop_assert!(ship.hull >= 1 && ship.hull <= chart.params.hull_strength);
        } else {
            prop_assert_eq!(ship.hull, 0);
        }
        if let Some(ally) = ship.ally {
            let back = chart.ships[usize::from(ally.0)].ally;
            prop_assert!(back.is_some(), "an alliance must be mutual");
        }
    }
    Ok(())
}

fn check_views(chart: &Chart) -> Result<(), TestCaseError> {
    let range = chart.params.vision_range;
    for (viewer, me) in ROSTER.iter().zip(&chart.ships) {
        let view = chart.view_for(*viewer).expect("on the roster");
        let Some(own) = me.afloat_at() else {
            let sunk = matches!(view.ship_status, ShipStatus::Sunk { .. });
            prop_assert!(sunk, "a sunk ship must have a Sunk view");
            continue;
        };
        let ally = me.ally.and_then(|a| chart.ships[usize::from(a.0)].afloat_at());
        for (target, other) in ROSTER.iter().zip(&chart.ships) {
            let expected = other.afloat_at().filter(|&at| {
                target == viewer
                    || visible(&chart.map, own, at, range)
                    || ally.is_some_and(|a| visible(&chart.map, a, at, range))
            });
            prop_assert_eq!(*view.ship_position.get(*target), expected, "view leak or omission");
        }
    }
    Ok(())
}

fn check_reports(reports: &[Report]) -> Result<(), TestCaseError> {
    for report in reports {
        if matches!(
            report.event,
            Event::Hit { .. }
                | Event::Missed { .. }
                | Event::Inherited { .. }
                | Event::Moored { .. }
                | Event::Repaired { .. }
                | Event::Visitors { .. }
                | Event::Answered { .. }
        ) {
            prop_assert!(report.to.len() <= 1, "a private event went to several ships");
        }
        prop_assert!(!matches!(report.event, Event::Missed { .. }), "Missed is never emitted");
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn random_hostile_games_keep_every_invariant(
        seed in any::<u64>(),
        rounds in prop::collection::vec(prop::array::uniform6(choice()), 1..40),
    ) {
        let mut chart = generated(seed);
        for choices in &rounds {
            if chart.outcome.is_some() {
                break;
            }
            play_round(&mut chart, choices)?;
        }
    }

    #[test]
    fn the_same_seed_and_actions_replay_identically(
        seed in any::<u64>(),
        rounds in prop::collection::vec(prop::array::uniform6(choice()), 1..25),
    ) {
        let mut a = generated(seed);
        let mut b = generated(seed);
        for choices in &rounds {
            let ra = play_round(&mut a, choices)?;
            let rb = play_round(&mut b, choices)?;
            prop_assert_eq!(ra, rb);
            prop_assert_eq!(&a.ships, &b.ships);
            prop_assert_eq!(a.spectator_view(), b.spectator_view());
        }
    }
}
