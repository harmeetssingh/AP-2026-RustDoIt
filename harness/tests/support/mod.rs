//! Support for the harness tests: short configurations and stub Ships.

#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use admiralty::ShipMain;
use admiralty::protocol::WelcomeMap;
use common::messages::harness_prelude::{
    Action, AdmiraltyToShip, CommsOutcome, Letter, ShipMessageManager, ShipToAdmiralty,
};
use common::shared::{ShipId, TurnMode};
use harness::cli::Config;
use harness::fleet::{hold, slot};

/// A short game, replayed afterwards: at most `rounds` rounds, each of at most `deadline_ms`.
pub fn config(rounds: u32, deadline_ms: u32, mode: TurnMode) -> Config {
    let mut c = Config {
        mode,
        verify_replay: true,
        ..Config::default()
    };
    c.params.round_cap = rounds;
    c.params.round_deadline_ms = deadline_ms;
    c
}

/// Six Ships that hold at once: fast and deterministic.
pub fn holders() -> Vec<ShipMain<WelcomeMap>> {
    ShipId::ALL.iter().map(|_| hold()).collect()
}

/// A Ship that only records whether it was ever started.
pub fn watched(started: &Arc<AtomicBool>) -> ShipMain<WelcomeMap> {
    let started = Arc::clone(started);
    Box::new(move |_| started.store(true, Ordering::SeqCst))
}

/// The real fleet: La Ciurma in every slot.
pub fn ciurma() -> Vec<ShipMain<WelcomeMap>> {
    ShipId::ALL.into_iter().map(slot).collect()
}

/// Panics on its first message.
pub fn panicking() -> ShipMain<WelcomeMap> {
    Box::new(|channels| {
        let _ = channels.receive_from_admiralty();
        panic!("a hostile Ship panics");
    })
}

/// Reads everything and never answers.
pub fn silent() -> ShipMain<WelcomeMap> {
    Box::new(|channels| {
        while !matches!(
            channels.receive_from_admiralty(),
            CommsOutcome::NonExistent | CommsOutcome::Success(Some(AdmiraltyToShip::GameOver { .. }))
        ) {}
    })
}

/// Answers every round 64 times, each with an outbox far over the mail limits.
pub fn flooding() -> ShipMain<WelcomeMap> {
    Box::new(|channels| {
        loop {
            match channels.receive_from_admiralty() {
                CommsOutcome::Success(Some(AdmiraltyToShip::RoundOpen { round, token, .. })) => {
                    for _ in 0..64 {
                        let letter = Letter {
                            to: ShipId(0),
                            clues: Vec::new(),
                            text: "x".repeat(10_000),
                        };
                        let _ = channels.send_to_admiralty(ShipToAdmiralty::Submit {
                            round,
                            token: token.clone(),
                            action: Action::Declare,
                            outbox: vec![letter; 50],
                        });
                    }
                }
                CommsOutcome::Success(Some(AdmiraltyToShip::GameOver { .. })) | CommsOutcome::NonExistent => return,
                _ => {}
            }
        }
    })
}
