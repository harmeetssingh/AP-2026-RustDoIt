//! The brain: connects lookout, crew, captain, guard and logbook

use crate::bridge::stopwatch::Stopwatch;
use crate::crew::{Context, Crew};
use crate::tuning::Tuning;
use common::geometry::Map;
use common::messages::harness_prelude::{Action, Delivered, EndReason, Outcome};
use common::shared::{Round, ShipId};
use common::views::{Event, Rejection, ShipView};

/// The ship's decision engine.
pub struct Brain<T: Map> {
    me: ShipId,
    map: T,
    _tuning: Tuning,
    /// crew members proposing actions
    pub crew: Crew,
    // TODO stub: replace me/map/_tuning with Memory<T>, Captain and Logbook
}

impl<T: Map> Brain<T> {
    /// constructor
    #[must_use]
    pub fn new(me: ShipId, map: T, tuning: Tuning) -> Self {
        // TODO stub: take ShipWelcome<T>, create Logbook and Memory
        Self {
            me,
            map,
            _tuning: tuning,
            crew: Crew::default(),
        }
    }

    /// decides next move for the ship
    pub fn decide(&mut self, round: Round, _view: &ShipView, stopwatch: &Stopwatch) -> Action {
        let span_round = logging::ShipRound::new(self.me, round);
        let _span = span_round.enter();

        // TODO stub: update memory via lookout::on_round_open
        if stopwatch.expired() || self.map.corners().is_empty() {
            return Action::Hold;
        }

        let ctx = Context { round, stopwatch };
        let _proposals = self.crew.propose(&self.map, &ctx);

        // TODO stub: compute arrivals, sort proposals with captain and validate with guard
        Action::Hold
    }

    /// updates memory and logbook with the round results
    pub fn record_result(
        &mut self,
        _round: Round,
        _events: &[Event],
        _mail: &[Delivered],
        _rejection: Option<Rejection>,
    ) {
        // TODO stub: check round mismatch and update lookout + logbook
    }

    /// logs a failed submission
    pub fn send_failed(&self, _round: Round) {
        // TODO stub: log warning via logbook
    }

    /// logs the end of the game
    pub fn game_over(&self, _round: Round, _reason: EndReason, _outcome: Option<&Outcome>) {
        // TODO stub: write final outcome to logbook
    }
}
