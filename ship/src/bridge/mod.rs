//! The bridge: talks to the Admiralty.

pub mod guard;
pub mod stopwatch;

use crate::brain::Brain;
use crate::bridge::stopwatch::Stopwatch;
use crate::tuning::Tuning;
use common::geometry::Map;
use common::messages::harness_prelude::{
    Action, AdmiraltyToShip, CommsOutcome, ShipChannelManager, ShipMessageManager, ShipToAdmiralty,
};

/// The ship's logic loop for the game
pub fn sail<T: Map + Clone + PartialEq + Send>(channels: &ShipChannelManager<T>, tuning: &Tuning) {
    // initialized once Welcome arrives
    let mut brain: Option<Brain<T>> = None;

    loop {
        let msg = match channels.receive_from_admiralty() {
            CommsOutcome::Success(Some(msg)) => msg,
            CommsOutcome::Success(None) | CommsOutcome::Full | CommsOutcome::TimeOut => continue,
            CommsOutcome::NonExistent => break,
        };
        if !handle(channels, &mut brain, msg, tuning) {
            break;
        }
    }
}

// handles one message from the admiralty, returns false when the game is over
fn handle<T: Map + Clone + PartialEq + Send>(
    channels: &ShipChannelManager<T>,
    brain: &mut Option<Brain<T>>,
    msg: AdmiraltyToShip<T>,
    tuning: &Tuning,
) -> bool {
    match msg {
        AdmiraltyToShip::Welcome {
            ship,
            roster: _,
            params: _,
            map,
            weather_seed: _,
        } => {
            // TODO stub: build ShipWelcome once memory::ShipWelcome exists
            *brain = Some(Brain::new(ship, map, tuning.clone()));
            true
        }
        AdmiraltyToShip::RoundOpen {
            round,
            deadline_ms,
            view,
            token,
        } => {
            // if a round opens before Welcome arrives, answer with Hold and keep the token valid
            let (action, outbox) = match brain.as_mut() {
                Some(ship_brain) => {
                    let timer = Stopwatch::start(deadline_ms, tuning.budget_percent);
                    (
                        ship_brain.decide(round, &view, &timer),
                        // TODO stub: call guard::check_mail(&ship_brain.mem, Vec::new())
                        Vec::new(),
                    )
                }
                None => (Action::Hold, Vec::new()),
            };
            let submit = ShipToAdmiralty::Submit {
                round,
                token,
                action,
                outbox,
            };
            match (channels.send_to_admiralty(submit), brain.as_ref()) {
                (CommsOutcome::Success(_), _) | (_, None) => {}
                (_, Some(ship_brain)) => ship_brain.send_failed(round),
            }
            true
        }
        AdmiraltyToShip::RoundResult {
            round,
            events,
            inbox,
            rejected,
        } => {
            if let Some(ship_brain) = brain.as_mut() {
                ship_brain.record_result(round, &events, &inbox, rejected);
            }
            true
        }
        AdmiraltyToShip::GameOver { round, reason, outcome } => {
            if let Some(ship_brain) = brain.as_ref() {
                ship_brain.game_over(round, reason, outcome.as_ref());
            }
            false // stops the loop in sail
        }
    }
}
