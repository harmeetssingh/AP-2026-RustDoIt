//! A small fake Chart and scripted Ships for the Admiralty's tests, on the types.
//!
//! Rules of the fake: Ship `i` starts at `(10·i, 0)` with 2 hull points; a
//! move must go to a free neighbour; a bombard deals 1 damage at any range;
//! the Treasure is at Ship 0's start, so `Declare` by Ship 0 (if it has not
//! moved) wins; the game also ends at the round cap or when nobody is afloat.
//! Events are: `Fired` (shooter and target), `Hit` (target),
//! `Sunk` and `Declared` (everybody).

#![allow(dead_code, clippy::missing_panics_doc, clippy::unused_self)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::time::Duration;

use admiralty::ShipMain;
use admiralty::protocol::{
    Action, AdmiraltyToShip, Chart, EndReason, Event, GenError, Outcome, Rejection, Report, ShipStanding,
    ShipToAdmiralty, ShipView, SpectatorView, ToShip,
};
use common::clues::Clue;
use common::geometry::{Cell, DefaultMap, Map, Terrain};
use common::messages::harness_prelude::{CommsOutcome, ShipChannelManager, ShipMessageManager};
use common::shared::{Params, Round, Seed, ShipId, TurnToken};
use common::views::{EntityId, KeyedSource, ShipStatus};
use crossbeam_channel::Sender;

/// One value per Ship id, for the `KeyedSource` views.
#[derive(Debug)]
pub struct Table<V> {
    rows: Vec<Option<V>>,
    none: Option<V>,
}

impl<V> Table<V> {
    pub fn new(rows: Vec<Option<V>>) -> Self {
        Self { rows, none: None }
    }
}

impl<V: Debug + Send> KeyedSource for Table<V> {
    type Key = ShipId;
    type Value = Option<V>;

    fn iter(&self) -> Box<dyn Iterator<Item = (ShipId, &Option<V>)> + '_> {
        Box::new(self.rows.iter().enumerate().map(|(i, v)| (ShipId::from_index(i), v)))
    }

    fn get(&self, key: ShipId) -> &Option<V> {
        self.rows.get(key.index()).unwrap_or(&self.none)
    }
}

#[derive(Debug)]
pub struct Valid(ShipId, Action);

#[derive(Debug, Clone)]
pub struct FakeChart {
    pub params: Params,
    pub seed: Seed,
    pub round: Round,
    pub pos: BTreeMap<ShipId, Cell>,
    pub hull: BTreeMap<ShipId, u32>,
    pub sunk: BTreeMap<ShipId, Round>,
    pub declared: Option<ShipId>,
    /// Every applied action: (round, ship, action), in order.
    pub log: Vec<(Round, ShipId, Action)>,
    pub advances: u32,
    /// Every `learn` call: (round, recipient, clues).
    pub learned: Vec<(Round, ShipId, Vec<Clue>)>,
    /// Reports of the applied actions, returned by the next `advance_round`.
    pending: Vec<Report>,
    map: DefaultMap,
}

pub const TREASURE: Cell = Cell { q: 0, r: 0 };

impl FakeChart {
    fn afloat(&self) -> BTreeSet<ShipId> {
        self.pos.keys().copied().collect()
    }

    fn to_all(&self, event: Event) -> Report {
        Report {
            to: ShipId::ALL.into_iter().collect(),
            event,
        }
    }

    fn positions(&self) -> Table<Cell> {
        Table::new(ShipId::ALL.iter().map(|s| self.pos.get(s).copied()).collect())
    }

    fn ranking(&self) -> [ShipStanding; 6] {
        ShipId::ALL.map(|ship| ShipStanding {
            ship,
            full_clues: 0,
            sunk_round: self.sunk.get(&ship).copied(),
        })
    }
}

impl Chart for FakeChart {
    type ValidatedAction = Valid;

    fn generate(seed: Seed, params: &Params) -> Result<Self, GenError> {
        if params.round_cap == 0 {
            return Err(GenError::Unsolvable);
        }
        let pos = ShipId::ALL
            .into_iter()
            .map(|s| {
                (
                    s,
                    Cell {
                        q: 10 * i32::from(s.0),
                        r: 0,
                    },
                )
            })
            .collect();
        let hull = ShipId::ALL.into_iter().map(|s| (s, 2)).collect();
        let map = DefaultMap::try_new(1, Cell { q: 0, r: 0 }.disc(1).map(|c| (c, Terrain::Clear)))
            .map_err(|_| GenError::Unsolvable)?;
        Ok(Self {
            params: *params,
            seed,
            round: 1,
            pos,
            hull,
            sunk: BTreeMap::new(),
            declared: None,
            log: Vec::new(),
            advances: 0,
            learned: Vec::new(),
            pending: Vec::new(),
            map,
        })
    }

    fn validate(&self, ship: ShipId, action: &Action) -> Result<Valid, Rejection> {
        let Some(&at) = self.pos.get(&ship) else {
            return Err(Rejection::TargetHasSunk);
        };
        match *action {
            Action::Hold | Action::Declare => Ok(Valid(ship, *action)),
            Action::Move { to } => {
                if at.neighbours().contains(&to) {
                    if self.pos.values().any(|&c| c == to) {
                        Err(Rejection::CellOccupied)
                    } else {
                        Ok(Valid(ship, *action))
                    }
                } else {
                    Err(Rejection::NotANeighbour)
                }
            }
            Action::Bombard { target } => {
                if target != ship && self.pos.contains_key(&target) {
                    Ok(Valid(ship, *action))
                } else {
                    Err(Rejection::TargetHasSunk)
                }
            }
            _ => Err(Rejection::NotMoored),
        }
    }

    fn apply(&mut self, valid: Valid) {
        let reports = self.act(valid);
        self.pending.extend(reports);
    }

    fn advance_round(&mut self) -> Vec<Report> {
        self.round += 1;
        self.advances += 1;
        std::mem::take(&mut self.pending)
    }

    fn view_for(&self, ship: ShipId) -> Option<ShipView> {
        self.view(ship)
    }

    fn spectator_view(&self) -> SpectatorView {
        SpectatorView {
            ship_position: Box::new(self.positions()),
            ship_views: Box::new(Table::new(ShipId::ALL.iter().map(|s| self.view(*s)).collect())),
            events: Vec::new(),
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result()
    }

    fn params(&self) -> Params {
        self.params
    }
    fn map(&self) -> &impl Map {
        &self.map
    }
    fn weather_seed(&self) -> Seed {
        self.seed ^ 0x5EA
    }
    fn round(&self) -> Round {
        self.round
    }
    fn is_sunken(&self, ship: ShipId) -> bool {
        !self.pos.contains_key(&ship)
    }
    fn learn(&mut self, to: ShipId, clues: &[Clue]) {
        self.learned.push((self.round, to, clues.to_vec()));
    }
}

impl FakeChart {
    fn act(&mut self, Valid(ship, action): Valid) -> Vec<Report> {
        self.log.push((self.round, ship, action));
        match action {
            Action::Move { to } => {
                self.pos.insert(ship, to);
                Vec::new()
            }
            Action::Bombard { target } => {
                let left = self.hull.get(&target).copied().unwrap_or(0).saturating_sub(1);
                self.hull.insert(target, left);
                let mut out = vec![
                    Report {
                        to: BTreeSet::from([ship, target]),
                        event: Event::Fired { by: ship, target },
                    },
                    Report {
                        to: BTreeSet::from([target]),
                        event: Event::Hit {
                            target,
                            hull_left: left,
                        },
                    },
                ];
                if left == 0 {
                    self.pos.remove(&target);
                    self.sunk.insert(target, self.round);
                    out.push(self.to_all(Event::Sunk {
                        ship: target,
                        by: Some(ship),
                    }));
                }
                out
            }
            Action::Declare => {
                let cell = self.pos.get(&ship).copied().unwrap_or(TREASURE);
                if cell == TREASURE {
                    self.declared = Some(ship);
                }
                vec![self.to_all(Event::Declared { ship, cell })]
            }
            _ => Vec::new(),
        }
    }

    fn view(&self, ship: ShipId) -> Option<ShipView> {
        let &position = self.pos.get(&ship)?;
        Some(ShipView {
            ship_position: Box::new(self.positions()),
            ship_status: ShipStatus::Afloat {
                position,
                hull: self.hull.get(&ship).copied().unwrap_or(0),
                moored: false,
                ally: None,
                owned_clues: BTreeSet::new(),
            },
        })
    }

    fn result(&self) -> Option<Outcome> {
        if let Some(winner) = self.declared {
            Some(Outcome::Declared {
                winner,
                treasure: TREASURE,
            })
        } else if self.round > self.params.round_cap {
            Some(Outcome::RoundCap {
                ranking: self.ranking(),
            })
        } else if self.pos.is_empty() {
            Some(Outcome::AllSunk {
                ranking: self.ranking(),
            })
        } else {
            None
        }
    }
}

pub type Msg = ToShip;

pub fn params(round_cap: Round, deadline_ms: u32) -> Params {
    Params::default()
        .with_round_cap(round_cap)
        .with_round_deadline_ms(deadline_ms)
}

/// Positions in a `SpectatorView`, as a map.
pub fn spectator_positions(view: &SpectatorView) -> BTreeMap<ShipId, Cell> {
    view.ship_position
        .iter()
        .filter_map(|(s, c)| c.map(|c| (s, c)))
        .collect()
}

// ---------------------------------------------------------------------------
// Scripted Ships for the transport tests. Each one runs in its own thread,
// started by `play` with its WG `ShipChannelManager`, and reports what it sees
// on a `Sender` that the test reads afterwards.

/// What a scripted Ship saw, reported to the test thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    Welcome,
    Open(Round),
    Result(Round, Option<Rejection>),
    Over(Round, EndReason),
    /// Any message that arrived after `GameOver` (must never happen).
    AfterOver,
}

/// The channel a scripted Ship reports on.
pub type Log = Sender<(ShipId, Seen)>;

/// The Ship's id, read from its `Welcome`.
fn seen(msg: &Msg) -> Seen {
    match msg {
        AdmiraltyToShip::Welcome { .. } => Seen::Welcome,
        AdmiraltyToShip::RoundOpen { round, .. } => Seen::Open(*round),
        AdmiraltyToShip::RoundResult { round, rejected, .. } => Seen::Result(*round, *rejected),
        AdmiraltyToShip::GameOver { round, reason, .. } => Seen::Over(*round, *reason),
    }
}

/// Next message, `None` once the Admiralty is gone.
fn next(ch: &ShipChannelManager<DefaultMap>) -> Option<Msg> {
    match ch.receive_from_admiralty() {
        CommsOutcome::Success(Some(m)) => Some(m),
        _ => None,
    }
}

fn submit(round: Round, token: TurnToken, action: Action) -> ShipToAdmiralty {
    ShipToAdmiralty::Submit {
        round,
        token,
        action,
        outbox: Vec::new(),
    }
}

/// A Ship that answers every `RoundOpen` with `decide(me, round)` after `delay`
/// (`None`: no answer). It reads until the Admiralty closes its channel.
pub fn scripted(
    log: Log,
    delay: Duration,
    decide: impl Fn(ShipId, Round) -> Option<(Round, Action)> + Send + 'static,
) -> ShipMain<DefaultMap> {
    Box::new(move |ch| {
        let mut me = ShipId(u8::MAX);
        let mut over = false;
        while let Some(msg) = next(&ch) {
            if let AdmiraltyToShip::Welcome { ship, .. } = &msg {
                me = *ship;
            }
            let _ = log.send((me, if over { Seen::AfterOver } else { seen(&msg) }));
            match msg {
                AdmiraltyToShip::RoundOpen { round, token, .. } => {
                    if let Some((r, action)) = decide(me, round) {
                        std::thread::sleep(delay);
                        let _ = ch.send_to_admiralty(submit(r, token, action));
                    }
                }
                AdmiraltyToShip::GameOver { .. } => over = true,
                _ => {}
            }
        }
    })
}

/// Always answers `Hold`, at once.
pub fn holder(log: Log) -> ShipMain<DefaultMap> {
    scripted(log, Duration::ZERO, |_, r| Some((r, Action::Hold)))
}

/// Never answers, but reads everything.
pub fn silent(log: Log) -> ShipMain<DefaultMap> {
    scripted(log, Duration::ZERO, |_, _| None)
}

/// Answers `Declare`, always naming the next round.
pub fn wrong_round(log: Log) -> ShipMain<DefaultMap> {
    scripted(log, Duration::ZERO, |_, r| Some((r + 1, Action::Declare)))
}

/// Answers `Hold` for three rounds, then never again.
pub fn quitter(log: Log) -> ShipMain<DefaultMap> {
    scripted(log, Duration::ZERO, |_, r| (r <= 3).then_some((r, Action::Hold)))
}

/// Reads two messages, then panics (its manager is dropped).
pub fn panicker() -> ShipMain<DefaultMap> {
    Box::new(|ch| {
        let _ = next(&ch);
        let _ = next(&ch);
        panic!("this ship panics on purpose");
    })
}

/// Returns at once, dropping its manager before the game starts.
pub fn vanished() -> ShipMain<DefaultMap> {
    Box::new(drop)
}

/// Every round: one real `Hold`, then 100 submissions with wrong rounds and
/// fake tokens, all `Declare`. Never reads results.
pub fn flooder() -> ShipMain<DefaultMap> {
    Box::new(|ch| {
        while let Some(msg) = next(&ch) {
            if let AdmiraltyToShip::RoundOpen { round, token, .. } = msg {
                let _ = ch.send_to_admiralty(submit(round, token, Action::Hold));
                for k in 1..=100u32 {
                    let _ = ch.send_to_admiralty(submit(
                        round.wrapping_add(k),
                        TurnToken::new(u64::from(k)),
                        Action::Declare,
                    ));
                }
            }
        }
    })
}

/// Answers with a guessed token (nonce 1, 2, 3...) and `Declare`.
pub fn forger(log: Log) -> ShipMain<DefaultMap> {
    Box::new(move |ch| {
        let mut me = ShipId(u8::MAX);
        let mut guess = 0u64;
        while let Some(msg) = next(&ch) {
            if let AdmiraltyToShip::Welcome { ship, .. } = &msg {
                me = *ship;
            }
            let _ = log.send((me, seen(&msg)));
            if let AdmiraltyToShip::RoundOpen { round, .. } = msg {
                guess += 1;
                let _ = ch.send_to_admiralty(submit(round, TurnToken::new(guess), Action::Declare));
            }
        }
    })
}

/// Never reads anything: its inbound channel fills up. Keeps its manager for `for_ms`.
pub fn deaf(for_ms: u64) -> ShipMain<DefaultMap> {
    Box::new(move |ch| {
        std::thread::sleep(Duration::from_millis(for_ms));
        drop(ch);
    })
}
