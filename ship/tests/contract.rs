//! Contract tests between the ship and the Admiralty.
//!
//! Each test plays the Admiralty over the real Common Code channels while
//! `RustDoItShip` runs in its own thread. They check that the ship respects the
//! protocol, not how well it plays: the names and doc comments of the tests are the
//! ship's contract.
//!
//! Every test has the same shape: setup, what the Admiralty does, what the ship must do.
//!
//! What the Admiralty can observe: the Common Code accepts only the first `Submit` that
//! names the open round, and silently discards every other one (protocol §7.3,
//! "submissions for closed rounds are discarded"). A duplicate or stray `Submit` is
//! therefore invisible here and harmless to the game, so "answers once" means that the
//! Admiralty receives one valid `Submit` for each round it opens.

use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use common::clues::Clue;
use common::geometry::{Cell, DefaultMap, Map, Terrain};
use common::messages::harness_prelude::{
    Action, AdmiraltyChannelManager, AdmiraltyMessageManager, AdmiraltyToShip, CommsOutcome, Delivered, EndReason,
    Letter, MAX_CHARACTERS, MAX_CLUES, MAX_LETTERS, Outcome, ShipStanding, ShipToAdmiralty,
    generate_all_channel_managers,
};
use common::shared::{Params, Round, Seed, ShipId, TurnToken};
use common::shiptrait::ship_trait::ShipTrait;
use common::views::{KeyedSource, Rejection, ShipStatus, ShipView};
use rustdoit_ship::RustDoItShip;

/// Radius of the hand-made test sea: small, so that every decision is quick.
const MAP_RADIUS: u32 = 4;

/// Rounds played by the tests that run a whole game.
const ROUND_COUNT: Round = 10;

/// How long the Admiralty waits for a `Submit`, in milliseconds. It is the
/// `deadline_ms` of every normal round, so a receive never waits longer.
const ANSWER_TIMEOUT_MS: u32 = 2_000;

/// The short deadline of `answers_within_the_deadline`, in milliseconds.
const SHORT_DEADLINE_MS: u32 = 100;

/// How long the ship thread may take to return after its last message.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);

/// How often `assert_ship_stops` checks whether the ship thread has returned.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Capacity of every channel. Plenty: the test never has more than a few messages in flight.
const CHANNEL_CAPACITY: usize = 16;

/// The ship under test, unless a test says otherwise.
const OUR_SHIP: ShipId = ShipId(0);

/// The weather seed of every `Welcome`.
const WEATHER_SEED: Seed = 0x5EA5;

/// Nonce of the first `TurnToken`; each round opened takes the next one.
const FIRST_TOKEN_NONCE: u64 = 0x7E57_0000;

/// A round that the Admiralty never opens, far past every round the tests play.
const NEVER_OPENED_ROUND: Round = ROUND_COUNT * 10;

/// The round in which a test sends a second `Welcome`, or sinks the ship.
const MID_GAME_ROUND: Round = ROUND_COUNT / 2;

// ---------------------------------------------------------------------------------
// The contract
// ---------------------------------------------------------------------------------

/// A `RoundOpen` that arrives before the `Welcome` is answered with `Hold`, with the
/// same round and token: the ship never stays silent (protocol §5.2, §7.1).
#[test]
fn answers_hold_when_a_round_opens_before_welcome() {
    // Setup
    let (mut admiralty, ship) = start_ship();

    // The Admiralty opens round 1 without a Welcome.
    admiralty.open_round(1);

    // The ship holds, for that round, with that token.
    assert_eq!(admiralty.expect_submit(1).action, Action::Hold);
    admiralty.finish_game(1);
    assert_ship_stops(ship);
}

/// After the `Welcome`, every `RoundOpen` gets one `Submit` carrying the round and
/// the token of that `RoundOpen` (protocol §7.1: "Exactly one action").
#[test]
fn answers_every_round_once_with_its_round_and_token() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();

    // The Admiralty plays ROUND_COUNT rounds, each closed by an empty RoundResult.
    for round in 1..=ROUND_COUNT {
        admiralty.open_round(round);
        // The ship answers that round, with that token.
        admiralty.expect_submit(round);
        admiralty.send_empty_result(round);
    }

    admiralty.finish_game(ROUND_COUNT);
    assert_ship_stops(ship);
}

/// With a short `deadline_ms` the `Submit` still arrives before the deadline, in every
/// round (main §6.1: a late ship is recorded as playing `Hold`).
#[test]
fn answers_within_the_deadline() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();
    let deadline = Duration::from_millis(u64::from(SHORT_DEADLINE_MS));

    // The Admiralty opens every round with a short deadline.
    for round in 1..=ROUND_COUNT {
        let opened_at = Instant::now();
        admiralty.open_round_with_deadline(round, SHORT_DEADLINE_MS);

        // The ship answers before it expires.
        admiralty.expect_submit(round);
        let elapsed = opened_at.elapsed();
        assert!(
            elapsed <= deadline,
            "round {round}: the Submit took {elapsed:?}, the deadline is {deadline:?}"
        );
        admiralty.send_empty_result(round);
    }

    admiralty.finish_game(ROUND_COUNT);
    assert_ship_stops(ship);
}

/// After a `GameOver` the ship thread returns, without panicking (protocol §7.1:
/// "`GameOver` is what lets a Ship thread stop").
#[test]
fn stops_after_game_over() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();
    admiralty.play_rounds(1..=ROUND_COUNT);

    // The Admiralty ends the game at the round cap.
    admiralty.finish_game(ROUND_COUNT);

    // The ship stops.
    assert_ship_stops(ship);
}

/// A ship told it sank gets `GameOver { Sunk, None }` mid-game and returns, without
/// panicking (protocol §7.1: a sunk Ship "must drop its endpoints, return").
#[test]
fn stops_after_sinking_without_an_outcome() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();
    admiralty.play_rounds(1..=MID_GAME_ROUND);

    // The Admiralty tells the ship it sank: no outcome yet.
    admiralty.send_game_over(MID_GAME_ROUND, EndReason::Sunk, None);

    // The ship stops.
    assert_ship_stops(ship);
}

/// When the Admiralty drops its channels, `run` returns without panicking (main §7.5:
/// a component on the other side of a channel may disappear).
#[test]
fn stops_when_the_admiralty_hangs_up() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();
    admiralty.play_rounds(1..=MID_GAME_ROUND);

    // The Admiralty goes away without a GameOver.
    admiralty.hang_up();

    // The ship stops.
    assert_ship_stops(ship);
}

/// A `RoundResult` for a round that was never opened causes no panic, and the next
/// round gets its normal answer (protocol §7.3: results are keyed by round). Whether
/// it causes a stray `Submit` is not observable: the Common Code discards it.
#[test]
fn ignores_a_round_result_without_a_round_open() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();
    admiralty.play_rounds(1..=1);

    // The Admiralty sends a result for a round it never opened.
    admiralty.send_empty_result(NEVER_OPENED_ROUND);

    // The ship goes on answering the rounds that are open.
    admiralty.play_rounds(2..=ROUND_COUNT);
    admiralty.finish_game(ROUND_COUNT);
    assert_ship_stops(ship);
}

/// A second `Welcome` in the middle of the game causes no panic, and the ship keeps
/// answering every `RoundOpen` (protocol §11.2: hostile or buggy input).
#[test]
fn survives_a_second_welcome() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();
    admiralty.play_rounds(1..=MID_GAME_ROUND);

    // The Admiralty welcomes the ship again.
    admiralty.send_welcome();

    // The ship keeps answering.
    admiralty.play_rounds(MID_GAME_ROUND + 1..=ROUND_COUNT);
    admiralty.finish_game(ROUND_COUNT);
    assert_ship_stops(ship);
}

/// Every outbox respects `MAX_LETTERS`, `MAX_CLUES` and `MAX_CHARACTERS` and is never
/// addressed to the ship itself (protocol §9, main §7.5). Every `expect_submit` of
/// this file checks it; here the inbox is full of letters, to give the ship a reason
/// to write.
#[test]
fn sends_valid_mail_only() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();

    // The Admiralty delivers letters every round.
    for round in 1..=ROUND_COUNT {
        admiralty.open_round(round);
        let submit = admiralty.expect_submit(round);

        // The ship's mail is within the limits and goes to someone else.
        assert_valid_mail(&submit.outbox, OUR_SHIP);
        admiralty.send_result(round, letters_from_every_rival(round), None);
    }

    admiralty.finish_game(ROUND_COUNT);
    assert_ship_stops(ship);
}

/// Letters that lie, contradict each other, point outside the sea or fill the text
/// limit cause no panic, and the ship keeps answering (main §6.5: "That is the lie,
/// and it is meant to be possible").
#[test]
fn survives_lying_letters_in_its_inbox() {
    // Setup
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();

    // The Admiralty delivers lies every round.
    for round in 1..=ROUND_COUNT {
        admiralty.open_round(round);
        // The ship keeps answering.
        admiralty.expect_submit(round);
        admiralty.send_result(round, lying_letters(round), None);
    }

    admiralty.finish_game(ROUND_COUNT);
    assert_ship_stops(ship);
}

/// A rejected action causes no panic, and the ship keeps answering every round
/// (main §7.5: a rejected Ship "is never removed from the game for this").
#[test]
fn keeps_answering_after_a_rejection() {
    // Setup
    let rejections = [
        Rejection::NotANeighbour,
        Rejection::CellOccupied,
        Rejection::AgainstTheWind,
        Rejection::MailRefused,
        Rejection::RoundError,
    ];
    let (mut admiralty, ship) = start_ship();
    admiralty.send_welcome();

    // The Admiralty rejects the ship's action every round.
    for (round, rejection) in (1..=ROUND_COUNT).zip(rejections.into_iter().cycle()) {
        admiralty.open_round(round);
        // The ship keeps answering.
        admiralty.expect_submit(round);
        admiralty.send_result(round, Vec::new(), Some(rejection));
    }

    admiralty.finish_game(ROUND_COUNT);
    assert_ship_stops(ship);
}

/// The ship plays with whatever `ShipId` the `Welcome` gives it, and never writes to
/// itself (protocol §5.2: identity and params are delivered, not assumed).
#[test]
fn plays_under_any_ship_id_it_is_given() {
    for id in ShipId::ALL {
        // Setup
        let (mut admiralty, ship) = start_ship_as(id);

        // The Admiralty plays a whole game with this ship.
        admiralty.send_welcome();
        admiralty.play_rounds(1..=ROUND_COUNT);
        admiralty.finish_game(ROUND_COUNT);

        // The ship answered every round (checked by play_rounds) and stops.
        assert_ship_stops(ship);
    }
}

// ---------------------------------------------------------------------------------
// The Admiralty's side
// ---------------------------------------------------------------------------------

/// The test's side of the game: the Admiralty's channels and what it told the ship.
struct Admiralty {
    /// The Admiralty's end of the Common Code channels.
    channels: AdmiraltyChannelManager<DefaultMap>,
    /// The ship under test.
    ship: ShipId,
    /// The sea of the game.
    map: DefaultMap,
    /// The rules of the game.
    params: Params,
    /// Nonce of the next `TurnToken`.
    next_nonce: u64,
    /// The round opened last, with its token, until its `Submit` is taken.
    open: Option<(Round, TurnToken)>,
}

/// What the ship submitted for a round.
struct Submit {
    /// The action of the round.
    action: Action,
    /// The letters sent with it.
    outbox: Vec<Letter>,
}

/// Creates the channels and launches `OUR_SHIP` in its own thread.
///
/// # Panics
///
/// Panics as `start_ship_as` does.
fn start_ship() -> (Admiralty, JoinHandle<()>) {
    start_ship_as(OUR_SHIP)
}

/// Creates the channels and launches the ship `id` in its own thread.
///
/// # Panics
///
/// Panics if the Common Code has no channels for `id`, which never happens for an id
/// in `ShipId::ALL`.
fn start_ship_as(id: ShipId) -> (Admiralty, JoinHandle<()>) {
    let (channels, mut ships, _cartographer) = generate_all_channel_managers::<DefaultMap>(CHANNEL_CAPACITY);
    let ship_channels = ships
        .remove(&id)
        .expect("the Common Code creates channels for every ShipId");
    let ship = thread::spawn(move || RustDoItShip::new(ship_channels).run());
    let admiralty = Admiralty {
        channels,
        ship: id,
        map: clear_disc(MAP_RADIUS),
        params: Params::default()
            .with_archipelago_radius(MAP_RADIUS)
            .with_round_deadline_ms(ANSWER_TIMEOUT_MS)
            .with_round_cap(ROUND_COUNT),
        next_nonce: FIRST_TOKEN_NONCE,
        open: None,
    };
    (admiralty, ship)
}

impl Admiralty {
    /// Sends the `Welcome`: the ship's id, the full roster, the params and the map.
    ///
    /// # Panics
    ///
    /// Panics if the ship has closed its channel.
    fn send_welcome(&mut self) {
        self.send(AdmiraltyToShip::Welcome {
            ship: self.ship,
            roster: ShipId::ALL.to_vec(),
            params: self.params,
            map: self.map.clone(),
            weather_seed: WEATHER_SEED,
        });
    }

    /// Opens `round` with the normal deadline, `ANSWER_TIMEOUT_MS`.
    ///
    /// # Panics
    ///
    /// Panics as `open_round_with_deadline` does.
    fn open_round(&mut self, round: Round) {
        self.open_round_with_deadline(round, ANSWER_TIMEOUT_MS);
    }

    /// Opens `round` with `deadline_ms` and a fresh token. The ship sits on its corner
    /// with a full hull and sees nobody else.
    ///
    /// # Panics
    ///
    /// Panics if the ship has closed its channel.
    fn open_round_with_deadline(&mut self, round: Round, deadline_ms: u32) {
        let token = TurnToken::new(self.next_nonce);
        self.next_nonce += 1;
        self.open = Some((round, token.clone()));
        let view = self.view();
        self.send(AdmiraltyToShip::RoundOpen {
            round,
            deadline_ms,
            view,
            token,
        });
    }

    /// Waits, until the deadline of the open round, for the ship's `Submit`, and checks
    /// that it carries `round` and the token of its `RoundOpen` and that its mail is
    /// valid (`assert_valid_mail`).
    ///
    /// # Panics
    ///
    /// Panics if no round is open, if the open round is not `round`, if no `Submit`
    /// arrives before the deadline, or if any of the checks fails.
    fn expect_submit(&mut self, round: Round) -> Submit {
        let (open_round, token) = self.open.take().expect("expect_submit follows open_round");
        assert_eq!(open_round, round, "the test expects a Submit for the round it opened");
        match self.channels.receive_from_ship(self.ship) {
            CommsOutcome::Success(Some(ShipToAdmiralty::Submit {
                round: submitted_round,
                token: submitted_token,
                action,
                outbox,
            })) => {
                assert_eq!(
                    submitted_round, round,
                    "the Submit must name the round of its RoundOpen"
                );
                assert_eq!(
                    submitted_token, token,
                    "the Submit must carry the token of its RoundOpen"
                );
                assert_valid_mail(&outbox, self.ship);
                Submit { action, outbox }
            }
            other => panic!("no Submit for round {round} before its deadline: {other:?}"),
        }
    }

    /// Plays `rounds`: for each, opens it, expects its `Submit` and sends an empty result.
    ///
    /// # Panics
    ///
    /// Panics as `expect_submit` does.
    fn play_rounds(&mut self, rounds: RangeInclusive<Round>) {
        for round in rounds {
            self.open_round(round);
            self.expect_submit(round);
            self.send_empty_result(round);
        }
    }

    /// Sends a `RoundResult` for `round` with no events, no letters and no rejection.
    ///
    /// # Panics
    ///
    /// Panics if the ship has closed its channel.
    fn send_empty_result(&mut self, round: Round) {
        self.send_result(round, Vec::new(), None);
    }

    /// Sends a `RoundResult` for `round` with no events, `inbox` and `rejected`.
    ///
    /// # Panics
    ///
    /// Panics if the ship has closed its channel.
    fn send_result(&mut self, round: Round, inbox: Vec<Delivered>, rejected: Option<Rejection>) {
        self.send(AdmiraltyToShip::RoundResult {
            round,
            events: Vec::new(),
            inbox,
            rejected,
        });
    }

    /// Ends the game at the round cap: `GameOver` with `RoundCap` and the full ranking.
    ///
    /// # Panics
    ///
    /// Panics if the ship has closed its channel.
    fn finish_game(&mut self, round: Round) {
        let ranking = ShipId::ALL.map(|ship| ShipStanding {
            ship,
            full_clues: 0,
            sunk_round: None,
        });
        self.send_game_over(round, EndReason::RoundCap, Some(Outcome::RoundCap { ranking }));
    }

    /// Sends the one `GameOver` of the game.
    ///
    /// # Panics
    ///
    /// Panics if the ship has closed its channel.
    fn send_game_over(&mut self, round: Round, reason: EndReason, outcome: Option<Outcome>) {
        self.send(AdmiraltyToShip::GameOver { round, reason, outcome });
    }

    /// Drops the Admiralty's end of every channel.
    fn hang_up(self) {
        drop(self);
    }

    /// Sends `message` to the ship.
    ///
    /// # Panics
    ///
    /// Panics if the ship has closed its channel or the channel is full.
    fn send(&mut self, message: AdmiraltyToShip<DefaultMap>) {
        let outcome = self.channels.send_to_ship(self.ship, message);
        assert!(
            matches!(outcome, CommsOutcome::Success(_)),
            "the ship did not take the message: {outcome:?}"
        );
    }

    /// The ship's view: on its own corner, full hull, not moored, nobody else in sight.
    ///
    /// # Panics
    ///
    /// Panics if the ship's id has no corner, which never happens for an id in
    /// `ShipId::ALL`.
    fn view(&self) -> ShipView {
        let index = usize::from(self.ship.0);
        let position = *self.map.corners().get(index).expect("every ShipId has a corner");
        let mut positions = [None; ShipId::ALL.len()];
        if let Some(own) = positions.get_mut(index) {
            *own = Some(position);
        }
        ShipView {
            ship_position: Box::new(Positions(positions)),
            ship_status: ShipStatus::Afloat {
                position,
                hull: self.params.hull_strength,
                moored: false,
                ally: None,
                owned_clues: BTreeSet::new(),
            },
        }
    }
}

/// The positions in a `ShipView`, indexed by `ShipId`.
#[derive(Debug)]
struct Positions([Option<Cell>; ShipId::ALL.len()]);

impl KeyedSource for Positions {
    type Key = ShipId;
    type Value = Option<Cell>;

    fn iter(&self) -> Box<dyn Iterator<Item = (ShipId, &Option<Cell>)> + '_> {
        Box::new(ShipId::ALL.into_iter().zip(self.0.iter()))
    }

    /// A `ShipId` out of range gives `None` instead of panicking.
    fn get(&self, key: ShipId) -> &Option<Cell> {
        self.0.get(usize::from(key.0)).unwrap_or(&None)
    }
}

// ---------------------------------------------------------------------------------
// Checks
// ---------------------------------------------------------------------------------

/// Waits up to `SHUTDOWN_TIMEOUT` for the ship thread to return, then checks that it
/// did not panic.
///
/// # Panics
///
/// Panics if the thread is still running after `SHUTDOWN_TIMEOUT`, or if it panicked.
fn assert_ship_stops(ship: JoinHandle<()>) {
    let give_up_at = Instant::now() + SHUTDOWN_TIMEOUT;
    while !ship.is_finished() {
        assert!(
            Instant::now() < give_up_at,
            "the ship thread is still running {SHUTDOWN_TIMEOUT:?} after its last message"
        );
        thread::sleep(POLL_INTERVAL);
    }
    assert!(ship.join().is_ok(), "the ship thread panicked");
}

/// Checks the protocol limits of an outbox and that no letter goes to `me`.
///
/// # Panics
///
/// Panics if the outbox has more than `MAX_LETTERS` letters, a letter has more than
/// `MAX_CLUES` Clues or more than `MAX_CHARACTERS` characters, or a letter is
/// addressed to `me`.
fn assert_valid_mail(outbox: &[Letter], me: ShipId) {
    assert!(
        outbox.len() <= MAX_LETTERS,
        "{} letters, at most {MAX_LETTERS} allowed",
        outbox.len()
    );
    for letter in outbox {
        assert!(
            letter.clues.len() <= MAX_CLUES,
            "a letter with {} Clues, at most {MAX_CLUES} allowed",
            letter.clues.len()
        );
        let characters = letter.text.chars().count();
        assert!(
            characters <= MAX_CHARACTERS,
            "a letter with {characters} characters, at most {MAX_CHARACTERS} allowed"
        );
        assert_ne!(letter.to, me, "the ship wrote a letter to itself");
    }
}

// ---------------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------------

/// A sea of `radius`, every cell `Clear`.
///
/// # Panics
///
/// Panics if `radius` does not fit in an `i32` or is too large for `DefaultMap`;
/// `MAP_RADIUS` is neither.
fn clear_disc(radius: u32) -> DefaultMap {
    let n = i32::try_from(radius).expect("the radius fits in i32");
    // Axial coordinates: the cells with |q| <= n, |r| <= n and |q + r| <= n.
    let cells = (-n..=n).flat_map(|q| ((-n).max(-q - n)..=n.min(n - q)).map(move |r| (Cell { q, r }, Terrain::Clear)));
    DefaultMap::try_new(radius, cells).expect("a full disc is a valid map")
}

/// One letter in `round` from each rival, with as many Clues and characters as the
/// protocol allows: a friendly-looking inbox the ship may want to answer.
fn letters_from_every_rival(round: Round) -> Vec<Delivered> {
    let origin = Cell { q: 0, r: 0 };
    ShipId::ALL
        .into_iter()
        .filter(|ship| *ship != OUR_SHIP)
        .map(|from| Delivered {
            round,
            from,
            clues: vec![
                Clue::Within {
                    centre: origin,
                    radius: 1
                };
                MAX_CLUES
            ],
            text: "a".repeat(MAX_CHARACTERS),
        })
        .collect()
}

/// Letters in `round` that contradict each other, point far outside the sea and fill
/// the text limit with multi-byte characters.
fn lying_letters(round: Round) -> Vec<Delivered> {
    let origin = Cell { q: 0, r: 0 };
    let far_away = Cell { q: 1_000, r: -1_000 };
    vec![
        Delivered {
            round,
            from: ShipId(1),
            clues: vec![
                Clue::Within {
                    centre: origin,
                    radius: 0,
                },
                Clue::Beyond {
                    centre: origin,
                    radius: 0,
                },
            ],
            text: "the treasure is at the origin, and it is not".to_owned(),
        },
        Delivered {
            round,
            from: ShipId(2),
            clues: vec![Clue::Within {
                centre: far_away,
                radius: 1,
            }],
            text: "🏝".repeat(MAX_CHARACTERS),
        },
        Delivered {
            round,
            from: ShipId(3),
            clues: Vec::new(),
            text: String::new(),
        },
    ]
}
