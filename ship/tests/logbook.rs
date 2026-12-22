//! Logbook tests (C2, Majheaale, spec v1.5 §5.10): the log written to memory with
//! `logging::init_with`.
//!
//! The `tracing` subscriber is global and installed once per process: that is why
//! everything is in a single test.

mod bench;

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use bench::TestSea;
use common::clues::Clue;
use common::geometry::{Cell, DefaultMap, Terrain};
use common::islandtrait::island::IslandResponse;
use common::messages::api::ship::{CommsOutcome, ShipChannelManager, ShipMessageManager};
use common::messages::messages::info_types::{Action, Delivered, EndReason};
use common::messages::messages::message_types::{AdmiraltyToShip, ShipToAdmiralty};
use common::shared::{IslandId, Params, ShipId};
use common::shiptrait::ship_trait::ShipTrait;
use common::views::{Event, Rejection};
use rustdoit_ship::bridge::guard::Discard;
use rustdoit_ship::crew::{Proposal, Reason, Rule};
use rustdoit_ship::logbook::Logbook;
use rustdoit_ship::memory::{Memory, ShipWelcome};
use rustdoit_ship::tuning::Tuning;

/// A wind seed that is easy to spot: it must never appear in the log.
const SEED: u64 = 987_654_321_123;

/// The in-memory writer: every JSON line ends up in the same buffer.
#[derive(Clone, Default)]
struct Record(Arc<Mutex<Vec<u8>>>);

impl io::Write for Record {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Record {
    fn lines(&self) -> Vec<String> {
        let buf = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&buf).lines().map(str::to_owned).collect()
    }
}

/// A ship that answers `Hold` every round through the real `ShipChannelManager`, so
/// the Common Code logs its messages (`dir: recv` and `dir: send`). It stands in for
/// `RustDoItShip` until `bridge::sail` is written.
struct AlwaysHold {
    channels: ShipChannelManager<DefaultMap>,
}

impl ShipTrait<DefaultMap> for AlwaysHold {
    fn new(channels: ShipChannelManager<DefaultMap>) -> Self {
        Self { channels }
    }

    fn run(&mut self) {
        loop {
            match self.channels.receive_from_admiralty() {
                CommsOutcome::Success(Some(AdmiraltyToShip::RoundOpen { round, token, .. })) => {
                    let _ = self.channels.send_to_admiralty(ShipToAdmiralty::Submit {
                        round,
                        token,
                        action: Action::Hold,
                        outbox: Vec::new(),
                    });
                }
                CommsOutcome::Success(Some(AdmiraltyToShip::GameOver { .. })) | CommsOutcome::NonExistent => return,
                _ => {}
            }
        }
    }
}

/// A minimal Memory: radius 4, one island in the centre.
fn memory(me: ShipId) -> Memory<DefaultMap> {
    let centre = Cell { q: 0, r: 0 };
    let cells = centre.disc(4).map(|c| {
        let t = if c == centre {
            Terrain::Island(IslandId(0))
        } else {
            Terrain::Clear
        };
        (c, t)
    });
    let welcome = ShipWelcome {
        me,
        roster: ShipId::ALL.to_vec(),
        params: Params::default().with_archipelago_radius(4).with_island_count(1),
        map: DefaultMap::try_new(4, cells).expect("valid map"),
        wind_seed: SEED,
    };
    Memory::new(welcome, Tuning::default())
}

/// Writes with the Logbook of `me` a fake four-round game: welcome, one decision per
/// round, a discard, a result with rejection, answer, event and letter, a warning and
/// the end.
fn write_a_logbook(me: ShipId) {
    let mem = memory(me);
    let logbook = Logbook::new(me);
    logbook.welcome(&mem);
    for round in 1..=4 {
        let choice = Proposal {
            action: Action::Move {
                to: Cell { q: 3, r: 0 },
            },
            rule: Rule::IslandTour,
            cost: 5,
            reason: Reason::ToIsland {
                island: IslandId(0),
                round: 5,
            },
        };
        logbook.decision(&mem, round, &choice);
    }
    logbook.discard(4, &Proposal::hold(), Discard::Sunk);
    let events = [
        Event::Answered {
            island: IslandId(0),
            answer: IslandResponse::Wait(3),
        },
        Event::Moored { island: IslandId(0) },
    ];
    let mail = [Delivered {
        round: 4,
        from: ShipId(1),
        clues: vec![Clue::Within {
            centre: Cell { q: 0, r: 0 },
            radius: 1,
        }],
        text: String::from("trust me"),
    }];
    logbook.result(&mem, 4, &events, &mail, Some(Rejection::NotMoored));
    logbook.warning(4, "a warning");
    logbook.end(4, EndReason::RoundCap, None);
}

#[test]
fn the_logbook_writes_the_right_lines() {
    let record = Record::default();
    let writer = record.clone();
    logging::init_with("trace", move || writer.clone()).expect("first and only subscriber");

    // 1. A real game on the bench: the Common Code logs the messages of ship 0.
    let mut sea = TestSea::simple(1);
    sea.wind_seed = SEED;
    let result = sea.play_with::<AlwaysHold>(5);
    assert_eq!(result.round, 5);

    // 2. The Logbook of ship 3, called by hand: lines all its own, on target ship::3.
    write_a_logbook(ShipId(3));

    let lines = record.lines();
    let ours: Vec<&String> = lines.iter().filter(|l| l.contains("\"target\":\"ship::3\"")).collect();
    let level = |l: &&String, v: &str| l.contains(&format!("\"level\":\"{v}\""));

    // One info decision line per round, with the action field.
    for round in 1..=4 {
        let decisions = ours
            .iter()
            .filter(|l| level(l, "INFO") && l.contains("candidates:") && l.contains(&format!("\"round\":{round}")))
            .count();
        assert_eq!(decisions, 1, "round {round}: {ours:#?}");
    }
    assert!(
        ours.iter()
            .any(|l| l.contains("\"action\":\"Move\"") && l.contains("\"cell_q\":3"))
    );
    assert!(ours.iter().any(|l| level(l, "INFO") && l.contains("La Ciurma salpa")));

    // The rejection and the discard at warn level.
    assert!(
        ours.iter()
            .any(|l| level(l, "WARN") && l.contains("\"rejection\":\"NotMoored\""))
    );
    assert!(ours.iter().any(|l| level(l, "WARN") && l.contains("Guard: Sunk")));

    // The island answer at info, the other events and the letter at trace.
    assert!(
        ours.iter()
            .any(|l| level(l, "INFO") && l.contains("\"response\":\"Wait\""))
    );
    assert!(ours.iter().any(|l| level(l, "TRACE") && l.contains("Moored")));
    assert!(
        ours.iter()
            .any(|l| level(l, "TRACE") && l.contains("Lettera ricevuta") && l.contains("\"other_ship\":1"))
    );
    assert!(
        !ours.iter().any(|l| l.contains("trust me")),
        "letter text is never written"
    );
    assert!(ours.iter().any(|l| l.contains("\"reason\":\"RoundCap\"")));

    // The Logbook never writes the direction: dir stays None.
    assert!(!ours.iter().any(|l| l.contains("\"dir\":")));

    // The Common Code logs the messages of ship 0 in both directions.
    let ship0: Vec<&String> = lines.iter().filter(|l| l.contains("\"target\":\"ship::0\"")).collect();
    assert!(
        ship0.iter().any(|l| l.contains("\"dir\":\"recv\"")),
        "dir: recv missing"
    );
    assert!(
        ship0.iter().any(|l| l.contains("\"dir\":\"send\"")),
        "dir: send missing"
    );

    // Never the wind seed, never a token in clear.
    assert!(
        !lines.iter().any(|l| l.contains(&SEED.to_string())),
        "the seed is in the log"
    );
    for line in lines.iter().filter(|l| l.contains("nonce")) {
        assert!(line.contains("redacted"), "token in clear: {line}");
    }
}
