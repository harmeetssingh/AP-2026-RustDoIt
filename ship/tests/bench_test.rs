//! The test bench tests itself: the seas, the rules
//! and the match loop, before it is used to test the ship.

mod bench;

use std::collections::BTreeMap;
use std::sync::Mutex;

use bench::{Effect, Match, MatchResult, Progress, TestSea, US, admissible};
use common::clues::Clue;
use common::geometry::{Cell, DefaultMap, Direction, Map, Terrain};
use common::islandtrait::island::{
    HistoryResponse, Island, IslandInit, IslandResponse, MoorResponse, OptionalServiceResponse, RepairHullResponse,
};
use common::messages::api::ship::{CommsOutcome, ShipChannelManager, ShipMessageManager};
use common::messages::messages::info_types::{Action, EndReason, Outcome};
use common::messages::messages::message_types::{AdmiraltyToShip, ShipToAdmiralty};
use common::shared::{Round, ShipId};
use common::shiptrait::ship_trait::ShipTrait;
use common::views::{Event, Rejection};
use common::wind::wind_at;

const DIRECTIONS: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

/// The relative angle of a move against the wind (see the bench).
const AGAINST_THE_WIND: u8 = 3;

/// What the fake ship saw of the match: the `round_cap` of the `Welcome` and the
/// `GameOver`. One per test that needs it, so parallel tests do not mix.
static SEEN: Mutex<Vec<(Round, EndReason, Option<Outcome>)>> = Mutex::new(Vec::new());

/// A fake ship that answers `Hold` every round and stops at `GameOver`. It writes what
/// it saw into [`SEEN`].
struct AlwaysHold {
    channels: ShipChannelManager<DefaultMap>,
}

impl ShipTrait<DefaultMap> for AlwaysHold {
    fn new(channels: ShipChannelManager<DefaultMap>) -> Self {
        Self { channels }
    }

    fn run(&mut self) {
        let mut cap = 0;
        loop {
            match self.channels.receive_from_admiralty() {
                CommsOutcome::Success(Some(AdmiraltyToShip::Welcome { params, .. })) => cap = params.round_cap,
                CommsOutcome::Success(Some(AdmiraltyToShip::RoundOpen { round, token, .. })) => {
                    let _ = self.channels.send_to_admiralty(ShipToAdmiralty::Submit {
                        round,
                        token,
                        action: Action::Hold,
                        outbox: Vec::new(),
                    });
                }
                CommsOutcome::Success(Some(AdmiraltyToShip::GameOver { reason, outcome, .. })) => {
                    if let Ok(mut seen) = SEEN.lock() {
                        seen.push((cap, reason, outcome));
                    }
                    return;
                }
                CommsOutcome::NonExistent => return,
                _ => {}
            }
        }
    }
}

/// The answer in an `Effect` that holds exactly one `Answered` event.
fn answer(e: Effect) -> IslandResponse {
    let mut events = e.events;
    match (events.pop(), events.is_empty()) {
        (Some(Event::Answered { answer, .. }), true) => answer,
        (last, _) => panic!("expected one answer, got {events:?} and {last:?}"),
    }
}

/// A neighbour of `from` that is `Clear` and open to the wind in `round`, if any.
fn open_neighbour(game: &Match, from: Cell, round: Round) -> Option<Cell> {
    let wind = wind_at(game.sea.wind_seed, round);
    DIRECTIONS
        .into_iter()
        .filter(|d| d.relative_angle(wind) != AGAINST_THE_WIND)
        .map(|d| from.neighbour(d))
        .find(|&c| game.sea.map.terrain(c) == Some(Terrain::Clear))
}

/// The first round from `from` (within 60) in which the wind allows the move to `to`.
fn open_round(game: &Match, from: Round, to: Cell) -> Option<Round> {
    let d = DIRECTIONS.into_iter().find(|d| game.position.neighbour(*d) == to)?;
    (from..from + 60).find(|&r| d.relative_angle(wind_at(game.sea.wind_seed, r)) != AGAINST_THE_WIND)
}

/// Puts the ship next to island `k` and moors it in round 1.
fn moor_at(game: &mut Match, k: usize) {
    let island = game.sea.islands[k].clone();
    game.position = island.cells[0].neighbour(Direction::East);
    let effect = game.apply(1, Action::Moor { island: island.id });
    assert_eq!(effect.events, vec![Event::Moored { island: island.id }]);
}

// --- The seas ---------------------------------------------------------------

/// test: every simple sea really has a single possible cell, the treasure.
#[test]
fn simple_has_one_solution() {
    for seed in 1..=100 {
        let sea = TestSea::simple(seed);
        assert_eq!(sea.solutions(), vec![sea.treasure], "seed {seed}");
        assert!(admissible(&sea.map, sea.treasure), "seed {seed}");
        assert_eq!(sea.islands.len(), 6, "seed {seed}");
        for island in &sea.islands {
            assert!(island.clue.holds(sea.treasure), "false clue, seed {seed}");
        }
    }
}

#[test]
fn simple_is_deterministic() {
    let a = TestSea::simple(42);
    let b = TestSea::simple(42);
    assert_eq!(a.treasure, b.treasure);
    assert_eq!(a.wind_seed, b.wind_seed);
    assert_eq!(a.islands, b.islands);
    assert_eq!(a.map, b.map);
}

#[test]
fn simple_follows_the_parameters() {
    let sea = TestSea::simple(7);
    assert_eq!(sea.params.archipelago_radius, 8);
    assert_eq!(sea.params.island_count, 6);
    let rocks = sea
        .map
        .water_cells()
        .filter(|&c| sea.map.terrain(c) == Some(Terrain::Rock))
        .count();
    assert_eq!(rocks, 4);
    // Waits 0, 2, 5 in turn; one island in six refuses; no weak clue and no closing.
    let waits: Vec<u32> = sea.islands.iter().map(|i| i.wait).collect();
    assert_eq!(waits, vec![0, 2, 5, 0, 2, 5]);
    assert_eq!(sea.islands.iter().filter(|i| i.refuses).count(), 1);
    assert!(sea.islands.iter().all(|i| i.weak.is_none() && i.closed_every.is_none()));
}

#[test]
fn generate_has_one_solution() {
    for (seed, radius) in [(1, 12), (2, 12), (3, 20), (4, 40)] {
        let sea = TestSea::generate(seed, radius);
        assert_eq!(sea.params.archipelago_radius, radius);
        assert_eq!(sea.solutions(), vec![sea.treasure], "seed {seed}, radius {radius}");
    }
}

// --- The rules --------------------------------------------------------------

/// test: a `Move` against the wind is rejected with `AgainstTheWind`.
#[test]
fn move_against_the_wind_is_rejected() {
    let mut game = Match::new(TestSea::simple(3));
    let start = game.position;
    // Look for a round in which the closed direction leads to water.
    let (round, to) = (1..=60)
        .find_map(|round| {
            let wind = wind_at(game.sea.wind_seed, round);
            let closed = DIRECTIONS
                .into_iter()
                .find(|d| d.relative_angle(wind) == AGAINST_THE_WIND)?;
            let to = start.neighbour(closed);
            game.sea.map.is_water(to).then_some((round, to))
        })
        .expect("within 60 rounds the wind closes a direction towards water");
    let effect = game.apply(round, Action::Move { to });
    assert_eq!(effect.rejection, Some(Rejection::AgainstTheWind));
    assert_eq!(game.position, start, "a rejected move does not move the ship");
}

#[test]
fn legal_move_moves_the_ship() {
    let mut game = Match::new(TestSea::simple(3));
    let to = open_neighbour(&game, game.position, 1).expect("the corner always has a free open neighbour");
    assert_eq!(game.apply(1, Action::Move { to }).rejection, None);
    assert_eq!(game.position, to);
}

#[test]
fn move_not_a_neighbour_and_off_the_map() {
    let mut game = Match::new(TestSea::simple(3));
    assert_eq!(
        game.apply(
            1,
            Action::Move {
                to: Cell { q: 0, r: 0 }
            }
        )
        .rejection,
        Some(Rejection::NotANeighbour)
    );
    // From the east corner (8, 0), the east neighbour (9, 0) is outside the sea.
    assert_eq!(
        game.apply(
            1,
            Action::Move {
                to: Cell { q: 9, r: 0 }
            }
        )
        .rejection,
        Some(Rejection::OutsideArchipelago)
    );
}

#[test]
fn move_onto_an_island_is_rejected() {
    let mut game = Match::new(TestSea::simple(3));
    let island = game.sea.islands[0].cells[0];
    game.position = island.neighbour(Direction::East);
    let effect = game.apply(1, Action::Move { to: island });
    assert_eq!(effect.rejection, Some(Rejection::CellIsLand));
}

#[test]
fn ask_clue_without_a_berth_is_rejected() {
    let mut game = Match::new(TestSea::simple(5));
    assert_eq!(game.apply(1, Action::AskClue).rejection, Some(Rejection::NotMoored));
}

#[test]
fn moor_far_away_or_twice_is_rejected() {
    let mut game = Match::new(TestSea::simple(5));
    let id = game.sea.islands[1].id;
    // From the corner no island is close (they are at least 3 cells away).
    assert_eq!(
        game.apply(1, Action::Moor { island: id }).rejection,
        Some(Rejection::NotANeighbour)
    );
    moor_at(&mut game, 1);
    assert_eq!(
        game.apply(2, Action::Moor { island: id }).rejection,
        Some(Rejection::NotANeighbour),
        "already moored"
    );
}

#[test]
fn island_makes_us_wait_then_answers_then_stops() {
    let mut game = Match::new(TestSea::simple(5));
    // Island 1 has wait 2.
    moor_at(&mut game, 1);
    let id = game.sea.islands[1].id;
    let clue = game.sea.islands[1].clue;
    assert_eq!(answer(game.apply(10, Action::AskClue)), IslandResponse::Wait(2));
    assert_eq!(answer(game.apply(11, Action::AskClue)), IslandResponse::Wait(1));
    assert_eq!(answer(game.apply(12, Action::AskClue)), IslandResponse::Respond(clue));
    assert_eq!(answer(game.apply(13, Action::AskClue)), IslandResponse::NothingMore);
    assert!(game.clues.contains(&clue));
    assert_eq!(game.full_clues, 1);
    assert_eq!(game.berth, Some(id));
}

#[test]
fn leaving_always_resets_the_wait() {
    // Protocol §8.2: for every island, leaving during the wait starts over.
    for k in [1_usize, 2] {
        let mut game = Match::new(TestSea::simple(5));
        moor_at(&mut game, k);
        game.apply(10, Action::AskClue);
        assert!(matches!(game.progress[k], Progress::Waiting { .. }));
        let here = game.position;
        let (round, to) = (11..=80)
            .find_map(|round| open_neighbour(&game, here, round).map(|c| (round, c)))
            .expect("a legal move exists");
        assert_eq!(game.apply(round, Action::Move { to }).rejection, None);
        assert_eq!(game.berth, None, "a Move leaves the berth");
        assert_eq!(game.progress[k], Progress::New, "island {k}");
    }
}

#[test]
fn refusing_island() {
    let mut game = Match::new(TestSea::simple(5));
    moor_at(&mut game, 5);
    assert_eq!(answer(game.apply(1, Action::AskClue)), IslandResponse::Refused);
}

#[test]
fn right_and_wrong_declare() {
    let mut game = Match::new(TestSea::simple(9));
    let wrong = game.position;
    assert_eq!(
        game.apply(1, Action::Declare).events,
        vec![Event::Declared { ship: US, cell: wrong }]
    );
    game.position = game.sea.treasure;
    assert!(game.apply(2, Action::Declare).victory);
}

#[test]
fn alliances_are_not_supported() {
    let mut game = Match::new(TestSea::simple(9));
    assert_eq!(
        game.apply(1, Action::BreakAlliance).rejection,
        Some(Rejection::RoundError)
    );
}

// --- Rocks, still ships and view --------------------------------------------

#[test]
fn two_rocks_sink_the_ship() {
    let mut game = Match::new(TestSea::simple(4));
    // Hull 3, damage 2: the first rock leaves 1, the second sinks us.
    let rock = game
        .sea
        .map
        .water_cells()
        .find(|&c| game.sea.map.terrain(c) == Some(Terrain::Rock))
        .expect("there are four rocks");
    let next_to = DIRECTIONS
        .into_iter()
        .map(|d| rock.neighbour(d))
        .find(|&c| game.sea.map.terrain(c) == Some(Terrain::Clear))
        .expect("a rock has a free neighbour");

    game.position = next_to;
    let r = open_round(&game, 1, rock).expect("the wind turns");
    assert_eq!(
        game.apply(r, Action::Move { to: rock }).events,
        vec![Event::StruckRock { ship: US }]
    );
    assert_eq!(game.hull, 1);

    let r = open_round(&game, r + 1, next_to).expect("the wind turns");
    assert_eq!(game.apply(r, Action::Move { to: next_to }).rejection, None);
    let r = open_round(&game, r + 1, rock).expect("the wind turns");
    assert_eq!(
        game.apply(r, Action::Move { to: rock }).events,
        vec![Event::StruckRock { ship: US }, Event::Sunk { ship: US, by: None }]
    );
    assert!(game.sunk);
    // Once sunk no action has an effect.
    assert_eq!(game.apply(r + 1, Action::Declare), Effect::default());
}

#[test]
fn occupied_cell_and_view() {
    let mut sea = TestSea::simple(6);
    let start = Match::new(sea.clone()).position;
    let near = open_neighbour(&Match::new(sea.clone()), start, 1).expect("a free open neighbour");
    let far = Cell { q: -8, r: 0 }; // the opposite corner: distance 16 > vision_range
    sea.other_ships = vec![(ShipId(1), near), (ShipId(2), far)];
    let mut game = Match::new(sea);

    let view = game.view();
    assert_eq!(*view.ship_position.get(US), Some(start));
    assert_eq!(*view.ship_position.get(ShipId(1)), Some(near));
    assert_eq!(*view.ship_position.get(ShipId(2)), None);
    assert_eq!(
        game.apply(1, Action::Move { to: near }).rejection,
        Some(Rejection::CellOccupied)
    );
}

#[test]
fn shots_until_a_still_ship_sinks() {
    let mut sea = TestSea::simple(6);
    let start = Match::new(sea.clone()).position;
    // A still ship 2 cells from our corner (8, 0), in range (bombard_range = 2). The
    // islands are at least 3 cells from the corners, so this is water.
    let target = ShipId(3);
    let cell = start.neighbour(Direction::West).neighbour(Direction::NorthWest);
    assert!(sea.map.is_water(cell));
    sea.other_ships = vec![(target, cell)];
    let mut game = Match::new(sea);

    // Hull 3, damage 1: three shots.
    for (round, left) in [(1, 2), (2, 1)] {
        assert_eq!(
            game.apply(round, Action::Bombard { target }).events,
            vec![
                Event::Fired { by: US, target },
                Event::Hit {
                    target,
                    hull_left: left
                }
            ]
        );
    }
    let effect = game.apply(3, Action::Bombard { target });
    assert_eq!(
        effect.events.last(),
        Some(&Event::Sunk {
            ship: target,
            by: Some(US)
        })
    );
    // Sunk: it disappears from the view and cannot be hit any more.
    assert_eq!(*game.view().ship_position.get(target), None);
    assert_eq!(
        game.apply(4, Action::Bombard { target }).rejection,
        Some(Rejection::TargetHasSunk)
    );
}

#[test]
fn shot_out_of_range_or_at_nobody() {
    let mut sea = TestSea::simple(6);
    let far = Cell { q: 4, r: 0 }; // from the corner (8, 0): distance 4 > bombard_range
    sea.other_ships = vec![(ShipId(1), far)];
    let mut game = Match::new(sea);
    if game.sea.map.is_water(far) {
        assert_eq!(
            game.apply(1, Action::Bombard { target: ShipId(1) }).rejection,
            Some(Rejection::OutOfRange)
        );
    }
    assert_eq!(
        game.apply(1, Action::Bombard { target: ShipId(4) }).rejection,
        Some(Rejection::NotVisible)
    );
}

#[test]
fn a_sunk_ship_frees_its_cell() {
    let mut sea = TestSea::simple(6);
    let probe = Match::new(sea.clone());
    let near = open_neighbour(&probe, probe.position, 10).expect("a free neighbour open in round 10");
    let target = ShipId(2);
    sea.other_ships = vec![(target, near)];
    let mut game = Match::new(sea);
    assert_eq!(
        game.apply(1, Action::Move { to: near }).rejection,
        Some(Rejection::CellOccupied)
    );
    for round in 1..=3 {
        game.apply(round, Action::Bombard { target });
    }
    assert_eq!(game.apply(10, Action::Move { to: near }).rejection, None);
}

// --- Weakening and closed islands ---------------------------------------------

#[test]
fn weak_island_then_full() {
    // Island 1: wait 2; clue weakened 2 steps, the full one after 3 more rounds.
    let mut game = Match::new(TestSea::simple(5).with_weak_islands(2, 3));
    moor_at(&mut game, 1);
    let island = game.sea.islands[1].clone();
    let weak = island.weak.expect("weakened");
    assert_ne!(weak, island.clue);
    assert!(weak.holds(game.sea.treasure), "the weak clue is true too");
    assert_eq!(answer(game.apply(10, Action::AskClue)), IslandResponse::Wait(2));
    assert_eq!(answer(game.apply(12, Action::AskClue)), IslandResponse::Respond(weak));
    assert_eq!(answer(game.apply(13, Action::AskClue)), IslandResponse::Wait(2));
    assert_eq!(
        answer(game.apply(15, Action::AskClue)),
        IslandResponse::Respond(island.clue)
    );
    assert_eq!(answer(game.apply(16, Action::AskClue)), IslandResponse::NothingMore);
    assert_eq!(game.full_clues, 1, "the weak clue does not count as full");
}

#[test]
fn island_with_zero_wait_gives_the_weak_one_at_once() {
    let mut game = Match::new(TestSea::simple(5).with_weak_islands(1, 0));
    moor_at(&mut game, 0); // island 0: wait 0
    let island = game.sea.islands[0].clone();
    assert_eq!(
        answer(game.apply(3, Action::AskClue)),
        IslandResponse::Respond(island.weak.expect("weakened"))
    );
    // full_wait = 0: the next question gives the full one at once.
    assert_eq!(
        answer(game.apply(4, Action::AskClue)),
        IslandResponse::Respond(island.clue)
    );
}

#[test]
fn leaving_after_the_weak_clue_starts_over() {
    let mut game = Match::new(TestSea::simple(5).with_weak_islands(2, 5));
    moor_at(&mut game, 0);
    game.apply(3, Action::AskClue); // weak clue
    assert!(matches!(game.progress[0], Progress::Weak { .. }));
    let here = game.position;
    let to = DIRECTIONS
        .into_iter()
        .map(|d| here.neighbour(d))
        .find(|&c| game.sea.map.terrain(c) == Some(Terrain::Clear))
        .expect("a free neighbour");
    let r = open_round(&game, 4, to).expect("the wind turns");
    assert_eq!(game.apply(r, Action::Move { to }).rejection, None);
    assert_eq!(game.progress[0], Progress::New);
}

#[test]
fn mooring_refused_in_closed_rounds() {
    let mut game = Match::new(TestSea::simple(5).with_closed_moorings(4));
    let island = game.sea.islands[1].clone();
    game.position = island.cells[0].neighbour(Direction::East);
    let moor = Action::Moor { island: island.id };
    assert_eq!(game.apply(8, moor).rejection, Some(Rejection::IslandRefused));
    assert_eq!(game.berth, None);
    assert_eq!(game.apply(9, moor).events, vec![Event::Moored { island: island.id }]);
}

// --- Real islands -----------------------------------------------------------

/// A minimal real island, to check that the bench calls the trait like the Chart: it
/// refuses the first `Moor`, repairs 1 point, discloses no history, and answers with its
/// clue only after a `round_advance` past the mooring round.
struct CountingIsland {
    clue: Clue,
    round: Round,
    moored_in: Option<Round>,
    refused_once: bool,
    left: u32,
}

impl Island for CountingIsland {
    fn new(init: IslandInit) -> Self {
        Self {
            clue: init.clue,
            round: 0,
            moored_in: None,
            refused_once: false,
            left: 0,
        }
    }

    fn moor(&mut self, _ship: ShipId) {
        self.moored_in = Some(self.round);
    }

    fn can_moor(&self, _ship: ShipId) -> MoorResponse {
        if self.refused_once {
            MoorResponse::Accepted
        } else {
            MoorResponse::Refused
        }
    }

    fn is_moored(&self, _ship: ShipId) -> bool {
        self.moored_in.is_some()
    }

    fn leave_berth(&mut self, _ship: ShipId) {
        self.moored_in = None;
        self.left += 1;
    }

    fn ask_clue(&mut self, _ship: ShipId) -> IslandResponse {
        match self.moored_in {
            Some(r) if self.round > r => IslandResponse::Respond(self.clue),
            Some(_) => IslandResponse::Wait(1),
            None => IslandResponse::Refused,
        }
    }

    fn remaining_wait(&self, _ship: ShipId) -> Option<u32> {
        None
    }

    fn has_more_to_offer(&self, _ship: ShipId) -> bool {
        true
    }

    fn round_advance(&mut self, round: Round) {
        self.round = round;
        // The first `round_advance` arrives before round 1; after it, accept moorings.
        self.refused_once = round > 1;
    }

    fn repair_hull(&mut self, _ship: ShipId) -> RepairHullResponse {
        OptionalServiceResponse::Accepted(1)
    }

    fn ask_history(&mut self, _ship: ShipId) -> HistoryResponse {
        OptionalServiceResponse::<BTreeMap<ShipId, Vec<Round>>>::NotImplemented
    }
}

#[test]
fn real_island_replaces_the_fake_policy() {
    let sea = TestSea::simple(5);
    let init = IslandInit {
        clue: sea.islands[0].clue,
        seed: 1,
        params: sea.params,
    };
    let clue = init.clue;
    let id = sea.islands[0].id;
    let mut game = Match::new(sea.with_real_islands(vec![Box::new(CountingIsland::new(init))]));
    game.position = game.sea.islands[0].cells[0].neighbour(Direction::East);
    game.hull = 1;

    // Round 1: the island's clock is at 1 and it refuses.
    game.sea_advance_for_test(1);
    assert_eq!(
        game.apply(1, Action::Moor { island: id }).rejection,
        Some(Rejection::IslandRefused)
    );
    // Round 2: accepted, with the Chart's repair (hull capped at hull_strength).
    game.sea_advance_for_test(2);
    let effect = game.apply(2, Action::Moor { island: id });
    assert_eq!(
        effect.events,
        vec![Event::Moored { island: id }, Event::Repaired { island: id, hull: 2 }]
    );
    assert_eq!(answer(game.apply(2, Action::AskClue)), IslandResponse::Wait(1));
    game.sea_advance_for_test(3);
    assert_eq!(answer(game.apply(3, Action::AskClue)), IslandResponse::Respond(clue));
    // The other five islands are still fake.
    moor_far_island_is_fake(&mut game);
}

/// Island 1 is still fake after `with_real_islands` with one island: wait 2.
fn moor_far_island_is_fake(game: &mut Match) {
    game.berth = None;
    let island = game.sea.islands[1].clone();
    game.position = island.cells[0].neighbour(Direction::East);
    game.apply(4, Action::Moor { island: island.id });
    assert_eq!(answer(game.apply(4, Action::AskClue)), IslandResponse::Wait(2));
}

// --- The match loop ---------------------------------------------------------

/// C3 test: a ship that always plays `Hold` reaches `round_max` without panicking, is
/// told the real `round_cap`, and at the end receives `GameOver` with the ranking.
#[test]
fn always_hold_ship_reaches_round_max() {
    let result: MatchResult = TestSea::simple(1).play_with::<AlwaysHold>(20);
    assert!(!result.won);
    assert_eq!(result.round, 20);
    assert_eq!(result.actions, vec![Action::Hold; 20]);
    assert_eq!(result.refusals, Vec::new());
    assert_eq!(result.late, 0);

    let seen = SEEN.lock().expect("no other test panicked holding the lock");
    let (cap, reason, outcome) = seen.last().expect("the ship saw the GameOver");
    assert_eq!(*cap, 20, "the Welcome says the game ends at round_max");
    assert_eq!(*reason, EndReason::RoundCap);
    let Some(Outcome::RoundCap { ranking }) = outcome else {
        panic!("a ship still afloat at the end is told everything, got {outcome:?}");
    };
    assert!(ranking.iter().all(|s| s.sunk_round.is_none()));
}

#[test]
fn our_ship_plays_on_the_bench_without_panicking() {
    let mut sea = TestSea::simple(2);
    sea.lying_mail = true;
    let result = sea.play(30);
    assert_eq!(result.round, 30);
    assert_eq!(result.actions.len(), 30);
    assert_eq!(result.late, 0);
}
