//! The brain: connects lookout, crew, captain, guard and logbook

use std::collections::BTreeSet;

use crate::bridge::guard;
use crate::bridge::stopwatch::Stopwatch;
use crate::compute::routes::arrivals;
use crate::crew::captain::Captain;
use crate::crew::{Context, Crew, Proposal};
use crate::logbook::Logbook;
use crate::lookout;
use crate::memory::{Memory, ShipWelcome};
use crate::tuning::Tuning;
use common::geometry::Map;
use common::messages::harness_prelude::{Action, Delivered, EndReason, Outcome};
use common::shared::Round;
use common::views::{Event, Rejection, ShipView};

/// The ship's decision engine.
pub struct Brain<T: Map> {
    /// Everything the ship knows
    pub mem: Memory<T>,
    /// Crew members proposing actions
    pub crew: Crew,
    /// Puts the proposals in line
    pub captain: Captain,
    /// Writes one line per round, plus warnings and the end of the game
    pub logbook: Logbook,
}

impl<T: Map> Brain<T> {
    /// Builds the brain from the `Welcome` content.
    #[must_use]
    pub fn new(welcome: ShipWelcome<T>, tuning: Tuning) -> Self {
        let mem = Memory::new(welcome, tuning);
        let logbook = Logbook::new(mem.sea_map.me());
        logbook.welcome(&mem);
        Self {
            mem,
            crew: Crew::default(),
            captain: Captain::new(),
            logbook,
        }
    }

    /// Decides the action of the round: always a legal-looking action, `Hold` when in doubt.
    pub fn decide(&mut self, round: Round, view: &ShipView, stopwatch: &Stopwatch) -> Action {
        let span_round = logging::ShipRound::new(self.mem.sea_map.me(), round);
        let _span = span_round.enter();

        lookout::on_round_open(&mut self.mem, round, view);
        if self.mem.state.sunk {
            return Action::Hold;
        }
        let Some(here) = self.mem.here() else {
            return Action::Hold;
        };
        if stopwatch.expired() {
            return Action::Hold;
        }

        // the cells of the ships we see cannot be entered with the first move
        let forbidden: BTreeSet<_> = self
            .mem
            .state
            .visible
            .iter()
            .filter_map(|(_, c)| self.mem.sea_map.index(*c))
            .collect();
        let routes = arrivals(
            &self.mem.sea_map,
            here,
            round,
            self.mem.horizon(),
            &forbidden,
            !self.mem.tuning.rocks_forbidden,
        );
        let ctx = Context {
            round,
            arrivals: &routes,
            stopwatch,
        };
        let proposals = self.crew.propose(&self.mem, &ctx);
        let ordered = self.captain.order(&self.mem, proposals);

        let action = self.first_legal(round, &ordered);
        // the only write to the memory outside the lookout
        self.mem.state.last_action = Some(action);
        action
    }

    /// The first proposal the guard accepts, in the captain's order; the discarded ones go to
    /// the logbook. `Hold` if the guard discards them all.
    fn first_legal(&self, round: Round, ordered: &[Proposal]) -> Action {
        for proposal in ordered {
            match guard::check(&self.mem, proposal.action) {
                Ok(()) => {
                    self.logbook.decision(&self.mem, round, proposal);
                    return proposal.action;
                }
                Err(discard) => self.logbook.discard(round, proposal, discard),
            }
        }
        Action::Hold
    }

    /// Updates memory and logbook with the round results.
    pub fn record_result(&mut self, round: Round, events: &[Event], mail: &[Delivered], rejection: Option<Rejection>) {
        if round != self.mem.state.round {
            self.logbook
                .warning(round, "round result for a round that is not the current one");
        }
        lookout::on_round_result(&mut self.mem, round, events, mail, rejection);
        self.logbook.result(&self.mem, round, events, mail, rejection);
    }

    /// Writes log of a failed submission
    pub fn send_failed(&self, round: Round) {
        self.logbook.warning(round, "the submission could not be sent");
    }

    /// Logs the end of the game
    pub fn game_over(&self, round: Round, reason: EndReason, outcome: Option<&Outcome>) {
        self.logbook.end(round, reason, outcome);
    }
}

#[cfg(test)]
mod tests {
    //! What the brain promises: it calls the lookout first, holds when it cannot or must not
    //! act, sends only what the guard accepts, remembers what it sent, and never panics on
    //! results or at the end of the game. Every test runs on a hand-made sea with a fixed wind
    //! seed and, unless it is about time, an unlimited stopwatch.

    use common::geometry::{Cell, DefaultMap, Map, Terrain};
    use common::messages::harness_prelude::{Action, EndReason, Outcome, ShipStanding};
    use common::shared::{IslandId, Params, Round, Seed, ShipId};
    use common::views::{Event, Rejection, ShipStatus, ShipView};

    use super::Brain;
    use crate::bridge::stopwatch::Stopwatch;
    use crate::crew::{Proposal, Reason, Rule};
    use crate::memory::ShipWelcome;
    use crate::memory::sea_map::DIRECTIONS;
    use crate::test_utils::{map, view};
    use crate::tuning::Tuning;

    /// Radius of the test sea: big enough for a voyage of a few rounds to the island.
    const RADIUS: u32 = 4;
    /// The only island of [`one_island_sea`].
    const ISLAND: IslandId = IslandId(0);
    /// The cell of [`ISLAND`]: the centre of the sea.
    const ISLAND_CELL: Cell = Cell { q: 0, r: 0 };
    /// Fixed wind seed: every test sees the same wind.
    const WIND_SEED: Seed = 7;
    /// A deadline of zero: the stopwatch has expired before the brain starts.
    const NO_DEADLINE_MS: u32 = 0;
    /// The round the tests open; the state starts at round 0.
    const FIRST_ROUND: Round = 1;
    /// How many rounds the determinism test plays.
    const DETERMINISM_ROUNDS: Round = 12;
    /// Our ship, as in `test_utils::memory`.
    const ME: ShipId = ShipId(0);
    /// A rival ship placed in our way.
    const RIVAL: ShipId = ShipId(1);
    /// The cost of a hand-made proposal: `first_legal` does not read it.
    const PROPOSAL_COST: u32 = 1;
    /// A cell for outcomes that name the treasure: only logged, never checked.
    const TREASURE: Cell = Cell { q: 2, r: -1 };

    /// The `Welcome` of ship 0 with the whole roster and default params on the map radius (the
    /// same data as `test_utils::memory`).
    fn welcome(map: DefaultMap, wind_seed: Seed) -> ShipWelcome<DefaultMap> {
        ShipWelcome {
            me: ME,
            roster: ShipId::ALL.to_vec(),
            params: Params::default().with_archipelago_radius(map.radius()),
            map,
            wind_seed,
        }
    }

    /// A brain for ship 0 on `map`, with default tuning.
    fn brain_on(map: DefaultMap, wind_seed: Seed) -> Brain<DefaultMap> {
        Brain::new(welcome(map, wind_seed), Tuning::default())
    }

    /// Radius [`RADIUS`], one island in the centre, the rest clear water: from its corner the
    /// ship always has an island to reach.
    fn one_island_sea() -> DefaultMap {
        map(RADIUS, &[(ISLAND_CELL, Terrain::Island(ISLAND))])
    }

    /// A brain on [`one_island_sea`] with [`WIND_SEED`], still at its starting corner.
    fn fresh_brain() -> Brain<DefaultMap> {
        brain_on(one_island_sea(), WIND_SEED)
    }

    /// The view of a ship afloat, unmoored, where the brain believes it is, seeing nobody.
    fn view_of(brain: &Brain<DefaultMap>) -> ShipView {
        view(brain.mem.state.position, false, &[])
    }

    /// The view of a ship that sank in `round`.
    fn sunk_view(brain: &Brain<DefaultMap>, round: Round) -> ShipView {
        let mut sunk = view_of(brain);
        sunk.ship_status = ShipStatus::Sunk {
            sunk_round: round,
            full_strength_clues_at_sinking: 0,
        };
        sunk
    }

    /// A proposal of `action` under `rule`; cost and reason do not matter to `first_legal`.
    fn proposal(action: Action, rule: Rule) -> Proposal {
        Proposal {
            action,
            rule,
            cost: PROPOSAL_COST,
            reason: Reason::Nothing,
        }
    }

    /// The water cells next to the starting corner.
    fn water_neighbours_of_start(brain: &Brain<DefaultMap>) -> Vec<Cell> {
        let start = brain.mem.sea_map.start();
        DIRECTIONS
            .into_iter()
            .map(|d| start.neighbour(d))
            .filter(|c| brain.mem.sea_map.index(*c).is_some())
            .collect()
    }

    /// A `Move` from the start to a water neighbour along a course the wind leaves open in
    /// `round`. The wind closes one course only, and a corner has three water neighbours.
    ///
    /// # Panics
    ///
    /// Panics if every water neighbour of the start is against the wind in `round`, which the
    /// rules exclude.
    fn open_move_from_start(brain: &Brain<DefaultMap>, round: Round) -> Action {
        let start = brain.mem.sea_map.start();
        let to = water_neighbours_of_start(brain)
            .into_iter()
            .find(|to| {
                DIRECTIONS
                    .into_iter()
                    .any(|d| start.neighbour(d) == *to && brain.mem.sea_map.is_open(round, d))
            })
            .expect("the wind closes one course only");
        Action::Move { to }
    }

    /// A `Move` from the start off the map: the guard rejects it whatever the wind.
    ///
    /// # Panics
    ///
    /// Panics if the start has no neighbour off the map, which is impossible on a corner.
    fn move_off_map(brain: &Brain<DefaultMap>) -> Action {
        let start = brain.mem.sea_map.start();
        let to = DIRECTIONS
            .into_iter()
            .map(|d| start.neighbour(d))
            .find(|c| !brain.mem.sea_map.map().contains(*c))
            .expect("a corner has neighbours off the map");
        Action::Move { to }
    }

    /// `AskClue` while unmoored: the guard always rejects it.
    fn ask_clue_unmoored() -> Proposal {
        proposal(Action::AskClue, Rule::AtIsland)
    }

    /// `Declare` on the starting corner, which is never a candidate (main §2.3, point 7): the
    /// guard always rejects it.
    fn declare_on_start() -> Proposal {
        proposal(Action::Declare, Rule::Declare)
    }

    /// Opens `round` with the view of `brain` and an unlimited stopwatch.
    fn decide_unhurried(brain: &mut Brain<DefaultMap>, round: Round) -> Action {
        let view = view_of(brain);
        brain.decide(round, &view, &Stopwatch::unlimited())
    }

    /// Plays `rounds` rounds from [`FIRST_ROUND`]: each `Move` is assumed to succeed, so the
    /// next view puts the ship where it moved. Returns the actions sent.
    fn play(brain: &mut Brain<DefaultMap>, rounds: Round) -> Vec<Action> {
        let mut position = brain.mem.state.position;
        (0..rounds)
            .map(|offset| {
                let round = FIRST_ROUND + offset;
                let action = brain.decide(round, &view(position, false, &[]), &Stopwatch::unlimited());
                if let Action::Move { to } = action {
                    position = to;
                }
                action
            })
            .collect()
    }

    /// Every outcome a `GameOver` can carry, with a ranking where nobody sank.
    fn every_outcome() -> Vec<Outcome> {
        let ranking = ShipId::ALL.map(|ship| ShipStanding {
            ship,
            full_clues: 0,
            sunk_round: None,
        });
        vec![
            Outcome::Declared {
                winner: ME,
                treasure: TREASURE,
            },
            Outcome::RoundCap { ranking },
            Outcome::AllSunk { ranking },
        ]
    }

    // ---- decide ----

    /// Out of time, the brain sends `Hold` at once instead of thinking past the deadline (main
    /// §6.1: a late ship is recorded as playing `Hold`).
    #[test]
    fn decide_holds_when_the_stopwatch_has_expired() {
        let mut brain = fresh_brain();
        let view = view_of(&brain);
        let expired = Stopwatch::start(NO_DEADLINE_MS, brain.mem.tuning.budget_percent);

        let action = brain.decide(FIRST_ROUND, &view, &expired);

        assert_eq!(action, Action::Hold);
    }

    /// A sunk ship only sends `Hold` (protocol §7.1).
    #[test]
    fn decide_holds_when_the_view_says_the_ship_is_sunk() {
        let mut brain = fresh_brain();
        let view = sunk_view(&brain, FIRST_ROUND);

        let action = brain.decide(FIRST_ROUND, &view, &Stopwatch::unlimited());

        assert_eq!(action, Action::Hold);
        assert!(brain.mem.state.sunk);
    }

    /// If the view puts the ship on a cell the `SeaMap` does not know (here, the island), the
    /// memory is inconsistent and the brain holds.
    #[test]
    fn decide_holds_when_the_ship_is_on_a_cell_the_sea_map_does_not_know() {
        let mut brain = fresh_brain();
        let view = view(ISLAND_CELL, false, &[]);

        let action = brain.decide(FIRST_ROUND, &view, &Stopwatch::unlimited());

        assert_eq!(action, Action::Hold);
    }

    /// With time left and an island to reach, the brain does something: it does not hold.
    #[test]
    fn decide_acts_when_there_is_an_island_to_reach() {
        let mut brain = fresh_brain();

        let action = decide_unhurried(&mut brain, FIRST_ROUND);

        assert_ne!(action, Action::Hold);
    }

    /// The action sent is stored in `state.last_action`: the lookout reads it to understand
    /// the next rejection.
    #[test]
    fn decide_records_the_action_it_sends_in_last_action() {
        let mut brain = fresh_brain();

        let action = decide_unhurried(&mut brain, FIRST_ROUND);

        assert_eq!(brain.mem.state.last_action, Some(action));
    }

    /// `State::last_action` is documented as "Last action sent", so a `Hold` sent because the
    /// time ran out should replace the previous action too.
    #[test]
    #[ignore = "bug: the early Hold returns of decide leave a stale last_action (see result.md)"]
    fn decide_records_hold_in_last_action_when_out_of_time() {
        let mut brain = fresh_brain();
        let first = decide_unhurried(&mut brain, FIRST_ROUND);
        assert_ne!(first, Action::Hold, "precondition: the first round sends a real action");
        let view = view_of(&brain);
        let expired = Stopwatch::start(NO_DEADLINE_MS, brain.mem.tuning.budget_percent);

        let action = brain.decide(FIRST_ROUND + 1, &view, &expired);

        assert_eq!(action, Action::Hold);
        assert_eq!(brain.mem.state.last_action, Some(Action::Hold));
    }

    /// `decide` hands the view to the lookout first: afterwards the state has the round and the
    /// position of the view.
    #[test]
    fn decide_saves_the_round_and_position_of_the_view() {
        let mut brain = fresh_brain();
        let elsewhere = water_neighbours_of_start(&brain)[0];
        let view = view(elsewhere, false, &[]);

        brain.decide(FIRST_ROUND, &view, &Stopwatch::unlimited());

        assert_eq!(brain.mem.state.round, FIRST_ROUND);
        assert_eq!(brain.mem.state.position, elsewhere);
    }

    /// The brain never moves into a cell held by a ship it sees (spec §5.9: `CellOccupied`):
    /// here a rival sits on the first cell of the route the brain would take.
    #[test]
    fn decide_never_moves_into_a_cell_held_by_a_visible_ship() {
        let Action::Move { to: first_cell } = decide_unhurried(&mut fresh_brain(), FIRST_ROUND) else {
            panic!("precondition: with nobody around, the first action is a Move");
        };
        let mut brain = fresh_brain();
        let blocked = view(brain.mem.state.position, false, &[(RIVAL, first_cell)]);

        let action = brain.decide(FIRST_ROUND, &blocked, &Stopwatch::unlimited());

        assert_ne!(action, Action::Move { to: first_cell });
    }

    /// Same `Welcome`, same views, same rounds: same actions. The brain has no hidden
    /// randomness, so a game can be replayed.
    #[test]
    fn decide_is_deterministic() {
        let mut one = fresh_brain();
        let mut other = fresh_brain();

        let actions_of_one = play(&mut one, DETERMINISM_ROUNDS);
        let actions_of_other = play(&mut other, DETERMINISM_ROUNDS);

        assert_eq!(actions_of_one, actions_of_other);
    }

    // ---- first_legal ----

    /// A proposal the guard rejects is skipped, and the next one is sent.
    #[test]
    fn first_legal_skips_a_rejected_proposal_and_sends_the_next() {
        let mut brain = fresh_brain();
        // the guard reads `state.round` for the wind: the move must be open in that round
        brain.mem.state.round = FIRST_ROUND;
        let legal_move = open_move_from_start(&brain, FIRST_ROUND);
        let ordered = [ask_clue_unmoored(), proposal(legal_move, Rule::IslandTour)];

        let action = brain.first_legal(FIRST_ROUND, &ordered);

        assert_eq!(action, legal_move);
    }

    /// If the guard rejects every proposal, the brain falls back to `Hold`.
    #[test]
    fn first_legal_holds_when_every_proposal_is_rejected() {
        let mut brain = fresh_brain();
        brain.mem.state.round = FIRST_ROUND;
        let off_map = move_off_map(&brain);
        let ordered = [
            ask_clue_unmoored(),
            proposal(off_map, Rule::IslandTour),
            declare_on_start(),
        ];

        let action = brain.first_legal(FIRST_ROUND, &ordered);

        assert_eq!(action, Action::Hold);
    }

    /// With no proposal at all, the brain falls back to `Hold`.
    #[test]
    fn first_legal_holds_when_there_is_no_proposal() {
        let brain = fresh_brain();

        let action = brain.first_legal(FIRST_ROUND, &[]);

        assert_eq!(action, Action::Hold);
    }

    /// The first legal proposal wins, unchanged, even when other legal ones follow: the
    /// captain's order is respected.
    #[test]
    fn first_legal_sends_the_first_legal_proposal_unchanged() {
        let mut brain = fresh_brain();
        // the guard reads `state.round` for the wind: the move must be open in that round
        brain.mem.state.round = FIRST_ROUND;
        let legal_move = open_move_from_start(&brain, FIRST_ROUND);
        let ordered = [
            proposal(legal_move, Rule::IslandTour),
            proposal(Action::Hold, Rule::SafeMove),
            ask_clue_unmoored(),
        ];

        let action = brain.first_legal(FIRST_ROUND, &ordered);

        assert_eq!(action, legal_move);
    }

    // ---- results and end of game ----

    /// A `Moored` event of the current round reaches the lookout: the state knows where we are
    /// moored and counts the mooring. (The `moored` flag itself comes from the next view.)
    #[test]
    fn record_result_of_the_current_round_updates_the_state() {
        let mut brain = fresh_brain();
        decide_unhurried(&mut brain, FIRST_ROUND);
        let moored = [Event::Moored { island: ISLAND }];

        brain.record_result(FIRST_ROUND, &moored, &[], None);

        assert_eq!(brain.mem.state.mooring, Some(ISLAND));
        assert_eq!(brain.mem.state.islands[&ISLAND].moorings, 1);
    }

    /// The rejection of the current round is stored, so the crew can react next round.
    #[test]
    fn record_result_stores_the_rejection() {
        let mut brain = fresh_brain();
        decide_unhurried(&mut brain, FIRST_ROUND);

        brain.record_result(FIRST_ROUND, &[], &[], Some(Rejection::AgainstTheWind));

        assert_eq!(brain.mem.state.last_rejection, Some(Rejection::AgainstTheWind));
    }

    /// A result for another round (older or newer) only gets a warning: no panic, and the
    /// current round does not change (protocol §7.3: results are keyed by round).
    #[test]
    fn record_result_for_another_round_does_not_panic_or_change_the_round() {
        let mut brain = fresh_brain();
        decide_unhurried(&mut brain, FIRST_ROUND);
        let moored = [Event::Moored { island: ISLAND }];

        brain.record_result(FIRST_ROUND - 1, &moored, &[], None);
        brain.record_result(FIRST_ROUND + 1, &moored, &[], None);

        assert_eq!(brain.mem.state.round, FIRST_ROUND);
    }

    /// A failed submission is only logged: it never panics.
    #[test]
    fn send_failed_does_not_panic() {
        let mut brain = fresh_brain();
        decide_unhurried(&mut brain, FIRST_ROUND);

        brain.send_failed(FIRST_ROUND);
    }

    /// The end of the game is only logged, for every reason, with or without an outcome: it
    /// never panics (protocol §7.1: after `GameOver` the ship returns).
    #[test]
    fn game_over_does_not_panic_for_any_reason_or_outcome() {
        let brain = fresh_brain();
        let outcomes = every_outcome();

        for reason in [EndReason::Sunk, EndReason::Declared, EndReason::RoundCap] {
            brain.game_over(FIRST_ROUND, reason, None);
            for outcome in &outcomes {
                brain.game_over(FIRST_ROUND, reason, Some(outcome));
            }
        }
    }
}
