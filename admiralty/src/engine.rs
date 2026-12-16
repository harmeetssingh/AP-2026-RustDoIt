//! The transport only moves messages and measures deadlines; every decision
//! goes through these calls, so the engine is tested deterministically
//! against a fake Chart.
//!
//! A round, in both modes (Protocol, "The order of business" and "Two modes, one Ship"):
//! 1. [`Engine::begin_round`] fixes the conflict order;
//! 2. [`Engine::open_for`] issues a `RoundOpen` with a fresh token
//!    (Simultaneous: every Ship; Sequential: one at a time, in order);
//! 3. [`Engine::submit`] checks one submission and applies it at once;
//!    a missing, late or refused submission is `Hold`;
//! 4. [`Engine::finish_round`] calls `advance_round` and builds the
//!    `RoundResult`s (with the rejection, if any), letters, `GameOver`s and
//!    the Cartographer's state.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use common::geometry::MapError;
use common::shared::{Params, Round, Seed, ShipId, TurnToken};
use logging::{Fields, GameScope, LogContext, Source};

use crate::conflict_order::{base_order, round_order};
use crate::protocol::{
    Action, AdmiraltyToCartographer, AdmiraltyToShip, Chart, Delivered, EndReason, Event, Letter, Outcome, Rejection,
    Relayed, Report, ShipToAdmiralty, StartError, ToShip, TurnMode, WelcomeMap, action_name, check_mail,
    end_reason_name, mail_refused_name, rejection_name, welcome_map,
};
use crate::record::{Applied, GameRecord, RoundRecord, deliverable};

/// A message produced by the engine, for the transport to deliver.
///
/// Ship messages never carry the turn mode; only the Cartographer's do.
#[derive(Debug)]
pub enum Outgoing {
    /// To one Ship.
    Ship(ShipId, ToShip),
    /// To the Cartographer, if there is one.
    Cartographer(AdmiraltyToCartographer),
}

/// The Admiralty's log context: source, round and Ship. Never the seed or the mode.
pub(crate) fn ctx(round: Option<Round>, ship: Option<ShipId>) -> LogContext {
    LogContext {
        round,
        ship,
        ..LogContext::new(Source::Admiralty)
    }
}

/* What happened to each Ship this round, for the `RoundScope` counters.
Counted when the round ends, because `RoundScope` borrows the `GameScope`.*/
#[derive(Debug)]
enum Tally {
    Accepted,
    Rejected(ShipId, &'static str, &'static str),
    Missed(ShipId),
    Sunk(ShipId),
}

/* Everything about the round being played. It exists only between
`begin_round` and `finish_round`, so nothing leaks into the next round.
- `tokens`: the token issued to each Ship, to check its answer;
- `done`: Ships whose turn is over (applied or skipped), so a second
  submission is ignored;
- `events`: what each Ship may know; `all_events`: everything, for the
  Cartographer;
- `rejected`: the rejection of each Ship, sent inside its `RoundResult`;
- `letters`: accepted letters with their real sender, delivered at the end.*/
#[derive(Debug)]
struct RoundState {
    round: Round,
    order: Vec<ShipId>,
    tokens: BTreeMap<ShipId, TurnToken>,
    done: BTreeSet<ShipId>,
    events: BTreeMap<ShipId, Vec<Event>>,
    all_events: Vec<Event>,
    rejected: BTreeMap<ShipId, Rejection>,
    letters: Vec<(ShipId, Letter)>,
    tally: Vec<Tally>,
    record: RoundRecord,
}

/* The state of one game.
- `base`: the conflict order computed once from the seed;
- `told`: Ships that already got their single `GameOver`;
- `over`: set as soon as the Chart reports an outcome or the round cap is reached;
- `record`: what `replay` needs; `history`: every report, to compare replays;
- `scope`: the WG logging counters. It is dropped (and its "game summary"
  written) as soon as the game ends, not when the engine is dropped, because
  the caller may keep the engine for a long time after `play` returns.*/
/// The Admiralty's rules for one game: conflict order, tokens, deadlines as
/// `Hold`, mail limits, rejections, letters, `GameOver`s and the record.
///
/// Every method is deterministic, never blocks and never panics, whatever a
/// Ship submits.
pub struct Engine<C: Chart> {
    chart: C,
    map: WelcomeMap,
    base: [u8; 6],
    mode: TurnMode,
    told: BTreeSet<ShipId>,
    over: bool,
    current: Option<RoundState>,
    record: GameRecord,
    history: Vec<Vec<Report>>,
    scope: Option<GameScope>,
}

// Written by hand: `GameScope` has no `Debug`, and the seed and the mode stay out.
impl<C: Chart> fmt::Debug for Engine<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("round", &self.round())
            .field("over", &self.over)
            .field("told", &self.told)
            .finish_non_exhaustive()
    }
}

impl<C: Chart> Engine<C> {
    /*Construction. `start` generates the world; `with_chart` takes one already
    made (used by tests). The seed is stored only in the record, never logged.
    The map is copied here, once: it is fixed for the whole game.*/
    /// Generates the world from `seed` and prepares a game in `mode`.
    ///
    /// # Errors
    /// The Chart's generation error, or a map that cannot be copied into the
    /// `Welcome` ([`StartError`]).
    pub fn start(seed: Seed, params: &Params, mode: TurnMode) -> Result<Self, StartError> {
        let chart = C::generate(seed, params).map_err(StartError::Generation)?;
        Self::with_chart(chart, seed, mode).map_err(StartError::Map)
    }

    /// Wraps a Chart already generated from `seed`.
    ///
    /// # Errors
    /// The Chart's map is not a complete hexagon ([`welcome_map`]).
    pub fn with_chart(chart: C, seed: Seed, mode: TurnMode) -> Result<Self, MapError> {
        let params = chart.params();
        let map = welcome_map(chart.map())?;
        Ok(Self {
            chart,
            map,
            base: base_order(seed),
            mode,
            told: BTreeSet::new(),
            over: false,
            current: None,
            record: GameRecord::new(seed, params),
            history: Vec::new(),
            scope: Some(GameScope::new()),
        })
    }

    /*Read-only accessors and the mode switch. A new mode only takes effect at
    the next `begin_round`, because the round state copies it there.*/
    /// The Chart, read-only.
    #[must_use]
    pub fn chart(&self) -> &C {
        &self.chart
    }

    /// The current mode.
    #[must_use]
    pub fn mode(&self) -> TurnMode {
        self.mode
    }

    /// Changes the mode from the next round.
    pub fn set_mode(&mut self, mode: TurnMode) {
        self.mode = mode;
    }

    /// `true` once the game has ended.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.over
    }

    /* The single test for "still in the game", used everywhere. It asks the
    Chart's `is_sunken`, not `view_for(..).is_none()`: the `ShipView` has a
    `ShipStatus::Sunk`, so a Chart may well return `Some` for a sunk Ship, and
    `is_none()` alone would never send that Ship its `GameOver`.*/
    fn in_game(&self, ship: ShipId) -> bool {
        !self.told.contains(&ship) && !self.chart.is_sunken(ship)
    }

    /// Ships still in the game: afloat and not yet told `GameOver`, in id order.
    #[must_use]
    pub fn afloat(&self) -> Vec<ShipId> {
        ShipId::ALL.into_iter().filter(|s| self.in_game(*s)).collect()
    }

    /*One `Welcome` per Ship: its id, the roster, params, map and the wind
    seed. Never the game seed: with it a Ship could regenerate the world.*/
    /// The `Welcome` for every Ship.
    #[must_use]
    pub fn welcomes(&self) -> Vec<(ShipId, ToShip)> {
        ShipId::ALL
            .into_iter()
            .map(|ship| {
                (
                    ship,
                    AdmiraltyToShip::Welcome {
                        ship,
                        roster: ShipId::ALL.to_vec(),
                        params: self.chart.params(),
                        map: self.map.clone(),
                        weather_seed: self.chart.weather_seed(),
                    },
                )
            })
            .collect()
    }

    /*Uses `round_order` with the Ships afloat now, converts the `u8` ids to
    `ShipId` and opens a fresh round state. Also starts a new entry in
    `history`, so reports are grouped by round as `replay` returns them.
    Neither the mode nor the order is logged: the order comes from the seed.*/
    /// Starts a round and returns its conflict order (Ships afloat only).
    /// Empty once the game is over.
    pub fn begin_round(&mut self) -> Vec<ShipId> {
        if self.over {
            return Vec::new();
        }
        let round = self.chart.round();
        let afloat: BTreeSet<ShipId> = self.afloat().into_iter().collect();
        let order: Vec<ShipId> = round_order(self.base, round, |s| afloat.contains(&ShipId(s)))
            .map(ShipId)
            .collect();
        logging::info(ctx(Some(round), None), Fields::default(), "round begins");
        self.history.push(Vec::new());
        self.current = Some(RoundState {
            round,
            order: order.clone(),
            tokens: BTreeMap::new(),
            done: BTreeSet::new(),
            events: BTreeMap::new(),
            all_events: Vec::new(),
            rejected: BTreeMap::new(),
            letters: Vec::new(),
            tally: Vec::new(),
            record: RoundRecord {
                round,
                mode: self.mode,
                applied: Vec::new(),
                letters: Vec::new(),
            },
        });
        order
    }

    /// The round being played, if any.
    #[must_use]
    pub fn round(&self) -> Option<Round> {
        self.current.as_ref().map(|r| r.round)
    }

    /*Builds the `RoundOpen` and remembers a copy of the token. Refused for a
    sunk Ship, a Ship not in the order, or one already done.*/
    /// `RoundOpen` for `ship`, with a token made from `nonce` (the transport
    /// draws it so the Ships cannot guess it). `None` if `ship` is not in this round.
    pub fn open_for(&mut self, ship: ShipId, deadline_ms: u32, nonce: u64) -> Option<ToShip> {
        if !self.in_game(ship) {
            return None;
        }
        let view = self.chart.view_for(ship)?;
        let state = self.current.as_mut()?;
        if self.over || !state.order.contains(&ship) || state.done.contains(&ship) {
            return None;
        }
        let token = TurnToken::new(nonce);
        state.tokens.insert(ship, token.clone());
        Some(AdmiraltyToShip::RoundOpen {
            round: state.round,
            deadline_ms,
            view,
            token,
        })
    }

    /*The Admiralty's own checks, in this order:
    1. ignore it if there is no round, the game is over, the Ship is not in
    the order or its turn is already done (`done.insert` fails);
    2. skip it if the Ship sank earlier in this round;
    3. wrong round: discarded with no answer, `Hold`;
    4. wrong token: `Rejection::RoundError` (`RoundError::StaleToken`), `Hold`;
    5. too much mail: `Rejection::MailRefused`, `Hold`, and the letters go too;
    6. otherwise the letters are kept and the action goes to the Chart.
    `None` (silence or timeout) is `Hold`. The rejection travels in the
    Ship's `RoundResult` at the end of the round.*/
    /// Checks and applies `ship`'s submission (`None` = no answer: `Hold`).
    ///
    /// Never panics, whatever the submission contains. Ignored if the game is
    /// over, the Ship is not in the round, or its turn is already done.
    /// Returns the `GameOver`s of Ships that sank because of this action.
    pub fn submit(&mut self, ship: ShipId, submission: Option<ShipToAdmiralty>) -> Vec<Outgoing> {
        let Some(state) = self.current.as_mut() else {
            return Vec::new();
        };
        if self.over || !state.order.contains(&ship) || !state.done.insert(ship) {
            return Vec::new();
        }
        let round = state.round;
        if self.told.contains(&ship) || self.chart.is_sunken(ship) {
            return Vec::new();
        }
        let here = ctx(Some(round), Some(ship));
        let mut submitted = false;
        let action = match submission {
            Some(ShipToAdmiralty::Submit {
                round: r,
                token,
                action,
                outbox,
            }) => {
                if r != round {
                    logging::warn(here, Fields::default(), format_args!("answered round {r}, discarded"));
                    state.tally.push(Tally::Missed(ship));
                    Action::Hold
                } else if state.tokens.get(&ship) != Some(&token) {
                    // `RoundError::StaleToken`: the WG `Rejection::RoundError`
                    // has no payload, so only the logs can say which one.
                    state.rejected.insert(ship, Rejection::RoundError);
                    state
                        .tally
                        .push(Tally::Rejected(ship, action_name(&action), "RoundError"));
                    Action::Hold
                } else if let Err(why) = check_mail(&outbox) {
                    logging::warn(
                        here,
                        Fields::default(),
                        format_args!("mail refused: {}", mail_refused_name(why)),
                    );
                    state.rejected.insert(ship, Rejection::MailRefused);
                    state
                        .tally
                        .push(Tally::Rejected(ship, action_name(&action), "MailRefused"));
                    Action::Hold
                } else {
                    for letter in outbox {
                        state.letters.push((ship, letter.clone()));
                        state.record.letters.push((ship, letter));
                    }
                    submitted = true;
                    action
                }
            }
            None => {
                state.tally.push(Tally::Missed(ship));
                Action::Hold
            }
        };
        self.apply(ship, action, submitted)
    }

    /*`validate` then, immediately, `apply`: nothing can change the Chart in
    between. If the Chart refuses, the rejection is kept for the Ship's
    `RoundResult` and it plays `Hold` instead. Only what is really applied
    goes into the record, so `replay` repeats exactly the same calls. After
    each action: new sinkings get their `GameOver`, and an outcome stops the round.
    `submitted`: the action passed the Admiralty's checks, so it counts as
    accepted if the Chart takes it.*/
    fn apply(&mut self, ship: ShipId, action: Action, submitted: bool) -> Vec<Outgoing> {
        let mut out = Vec::new();
        let Some(round) = self.round() else {
            return out;
        };
        let (played, validated) = match self.chart.validate(ship, &action) {
            Ok(v) => {
                if submitted && let Some(state) = self.current.as_mut() {
                    state.tally.push(Tally::Accepted);
                }
                (action, Some(v))
            }
            Err(reason) => {
                if let Some(state) = self.current.as_mut() {
                    state.rejected.insert(ship, reason);
                    state
                        .tally
                        .push(Tally::Rejected(ship, action_name(&action), rejection_name(reason)));
                }
                (Action::Hold, self.chart.validate(ship, &Action::Hold).ok())
            }
        };
        if let Some(v) = validated {
            self.chart.apply(v);
            logging::trace(
                ctx(Some(round), Some(ship)),
                Fields {
                    action: Some(action_name(&played)),
                    ..Fields::default()
                },
                "applied",
            );
            if let Some(state) = self.current.as_mut() {
                state.record.applied.push(Applied { ship, action: played });
            }
        }
        out.extend(self.sinkings());
        if self.chart.outcome().is_some() {
            self.over = true;
        }
        out
    }

    /*Each report goes to the event list of each of its recipients (the Chart
    decides who may know what), to the Cartographer's list and to `history`.*/
    fn dispatch(&mut self, reports: Vec<Report>) {
        if let Some(state) = self.current.as_mut() {
            for report in &reports {
                for ship in &report.to {
                    state.events.entry(*ship).or_default().push(report.event.clone());
                }
                state.all_events.push(report.event.clone());
            }
        }
        if let Some(last) = self.history.last_mut() {
            last.extend(reports);
        }
    }

    /*A Ship has sunk when the Chart says so (`is_sunken`). Each one gets a
    single `GameOver { Sunk }`, right away; `told` makes sure it is the last
    message it ever receives.*/
    fn sinkings(&mut self) -> Vec<Outgoing> {
        let round = self.round().unwrap_or_else(|| self.chart.round());
        let sunk: Vec<ShipId> = ShipId::ALL
            .into_iter()
            .filter(|s| !self.told.contains(s) && self.chart.is_sunken(*s))
            .collect();
        sunk.into_iter()
            .map(|ship| {
                self.told.insert(ship);
                if let Some(state) = self.current.as_mut() {
                    state.tally.push(Tally::Sunk(ship));
                }
                Outgoing::Ship(
                    ship,
                    AdmiraltyToShip::GameOver {
                        round,
                        reason: EndReason::Sunk,
                        outcome: None,
                    },
                )
            })
            .collect()
    }

    /*Why the game is over for the Ships still afloat, if it is. The Chart's
    outcome decides; the round cap is checked here too, in case a Chart
    forgets. `AllSunk` leaves nobody afloat, so `Sunk` is never sent for it
    (the `EndReason` has no `AllSunk`, and needs none: Protocol, "There is
    no variant for everybody sank"). `stopped`: an action ended the game
    during the round; an unknown future outcome is then most likely a
    declaration.*/
    fn end_reason(outcome: Option<&Outcome>, stopped: bool, capped: bool) -> Option<EndReason> {
        match outcome {
            Some(Outcome::Declared { .. }) => Some(EndReason::Declared),
            Some(Outcome::RoundCap { .. }) => Some(EndReason::RoundCap),
            Some(Outcome::AllSunk { .. }) => Some(EndReason::Sunk),
            Some(_) if stopped => Some(EndReason::Declared),
            Some(_) => Some(EndReason::RoundCap),
            None if capped => Some(EndReason::RoundCap),
            None => None,
        }
    }

    /*The end of a round, in the Protocol's order of business: `advance_round`,
    called even when an action already ended the game (no more action is
    applied then, "every Action processing stops", Protocol "Conflict order"),
    because its events are the only record of the round, the declaration
    included; new sinkings, delivery of the letters
    (with `Chart::learn`), one `RoundResult` per Ship still afloat, the
    Cartographer's state, then the final `GameOver`s.*/
    /// Ends the round: `advance_round`, results, letters, `GameOver`s, Cartographer state.
    ///
    /// Sunk Ships get no `RoundResult` (they already had their `GameOver`).
    /// Does nothing if no round is open.
    pub fn finish_round(&mut self) -> Vec<Outgoing> {
        let mut out = Vec::new();
        if self.current.is_none() {
            return out;
        }
        let stopped = self.over;
        let reports = self.chart.advance_round();
        self.dispatch(reports);
        out.extend(self.sinkings());
        let Some(mut state) = self.current.take() else {
            return out;
        };
        let round = state.round;
        let outcome = self.chart.outcome();
        let capped = round >= self.chart.params().round_cap;
        if capped && outcome.is_none() {
            logging::warn(
                ctx(Some(round), None),
                Fields::default(),
                "round cap reached but the chart reports no outcome",
            );
        }
        let reason = Self::end_reason(outcome.as_ref(), stopped, capped);

        let afloat: BTreeSet<ShipId> = self.afloat().into_iter().collect();
        let (mut inbox, relayed) = self.relay(round, std::mem::take(&mut state.letters), &afloat);
        for &ship in &afloat {
            out.push(Outgoing::Ship(
                ship,
                AdmiraltyToShip::RoundResult {
                    round,
                    events: state.events.remove(&ship).unwrap_or_default(),
                    inbox: inbox.remove(&ship).unwrap_or_default(),
                    rejected: state.rejected.remove(&ship),
                },
            ));
        }
        out.push(Outgoing::Cartographer(AdmiraltyToCartographer::State {
            round,
            state: self.chart.spectator_view(),
            events: state.all_events,
            mode: self.mode,
            letters: relayed,
        }));
        if let Some(reason) = reason {
            logging::info(
                ctx(Some(round), None),
                Fields {
                    reason: Some(end_reason_name(reason)),
                    ..Fields::default()
                },
                "game over",
            );
            self.over = true;
            for ship in afloat {
                self.told.insert(ship);
                out.push(Outgoing::Ship(
                    ship,
                    AdmiraltyToShip::GameOver {
                        round,
                        reason,
                        outcome: outcome.clone(),
                    },
                ));
            }
        }
        self.count(round, std::mem::take(&mut state.tally));
        self.record.rounds.push(state.record);
        if self.over {
            // Writes the WG "game summary" now that the last round is counted.
            self.scope = None;
        }
        out
    }

    /*Delivers the accepted letters of `round`: each one goes to its
    recipient's inbox, stamped with the real sender, to the Cartographer as
    `Relayed`, and its clues to `Chart::learn`. Dropped (logged at `TRACE`):
    a letter to oneself, to an unknown id, to a sunk Ship or to one already
    told `GameOver`. Same rule as `replay`, through `deliverable`.*/
    fn relay(
        &mut self,
        round: Round,
        letters: Vec<(ShipId, Letter)>,
        afloat: &BTreeSet<ShipId>,
    ) -> (BTreeMap<ShipId, Vec<Delivered>>, Vec<Relayed>) {
        let mut inbox: BTreeMap<ShipId, Vec<Delivered>> = BTreeMap::new();
        let mut relayed = Vec::new();
        for (from, letter) in letters {
            if deliverable(&self.chart, from, letter.to) && afloat.contains(&letter.to) {
                if !letter.clues.is_empty() {
                    self.chart.learn(letter.to, &letter.clues);
                }
                logging::relayed(ctx(Some(round), None), from, letter.to, &letter.text);
                relayed.push(Relayed {
                    round,
                    from,
                    to: letter.to,
                    clues: letter.clues.clone(),
                    text: letter.text.clone(),
                });
                inbox.entry(letter.to).or_default().push(Delivered {
                    round,
                    from,
                    clues: letter.clues,
                    text: letter.text,
                });
            } else {
                logging::trace(
                    ctx(Some(round), Some(from)),
                    Fields {
                        other_ship: Some(letter.to.0),
                        ..Fields::default()
                    },
                    "letter dropped",
                );
            }
        }
        (inbox, relayed)
    }

    /*Writes the round's counters through the WG `RoundScope`, which logs
    rejections, missed deadlines and sinkings and one summary line when dropped.*/
    fn count(&mut self, round: Round, tally: Vec<Tally>) {
        let Some(game) = self.scope.as_mut() else {
            return;
        };
        let mut scope = game.round(round);
        for t in tally {
            match t {
                Tally::Accepted => scope.accepted(),
                Tally::Rejected(ship, action, rejection) => scope.rejected(
                    ctx(Some(round), Some(ship)),
                    Fields {
                        action: Some(action),
                        rejection: Some(rejection),
                        ..Fields::default()
                    },
                ),
                Tally::Missed(ship) => scope.deadline_missed(ctx(Some(round), Some(ship))),
                Tally::Sunk(ship) => scope.sunk(
                    ctx(Some(round), Some(ship)),
                    Fields {
                        reason: Some(end_reason_name(EndReason::Sunk)),
                        ..Fields::default()
                    },
                ),
            }
        }
    }

    /*For the Cartographer's `Dump`: the state now, with the events and the
    accepted letters of the round in progress (none between rounds). The
    letters are those accepted so far: the ones that will be dropped at
    delivery (to oneself, to a sunk Ship) are left out already.*/
    /// The full state now, for `Dump`. Changes nothing.
    #[must_use]
    pub fn dump(&self) -> AdmiraltyToCartographer {
        let (events, letters) = match &self.current {
            Some(s) => (
                s.all_events.clone(),
                s.letters
                    .iter()
                    .filter(|(from, l)| deliverable(&self.chart, *from, l.to))
                    .map(|(from, l)| Relayed {
                        round: s.round,
                        from: *from,
                        to: l.to,
                        clues: l.clues.clone(),
                        text: l.text.clone(),
                    })
                    .collect(),
            ),
            None => (Vec::new(), Vec::new()),
        };
        AdmiraltyToCartographer::State {
            round: self.chart.round(),
            state: self.chart.spectator_view(),
            events,
            mode: self.mode,
            letters,
        }
    }

    /// The record so far (seed, params, modes, every applied action and letter).
    #[must_use]
    pub fn record(&self) -> &GameRecord {
        &self.record
    }

    /// Every report produced, grouped by round, to compare with [`crate::record::replay`].
    #[must_use]
    pub fn history(&self) -> &[Vec<Report>] {
        &self.history
    }
}
