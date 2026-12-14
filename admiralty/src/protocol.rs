//! Every message, view, event and rejection comes from the WG crates
//! (`messages`, `views`, `shared`) and is only re-exported here, so the
//! Admiralty speaks exactly the WG protocol. What is still ours: the `Chart`
//! interface, the mail check and the names
//! given to the logging crate.

use std::fmt::Debug;

use common::clues::Clue;
use common::geometry::Map;
use common::shared::{Params, Round, Seed, ShipId};

pub use common::messages::harness_prelude::{
    Action, AdmiraltyToCartographer, AdmiraltyToShip, CartographerToAdmiralty, Delivered, EndReason, Letter, Outcome,
    Relayed, ShipStanding, ShipToAdmiralty,
};
pub use common::shared::TurnMode;
pub use common::views::{Event, MailRefused, Rejection, Report, RoundError, ShipStatus, ShipView, SpectatorView};

// Mail limits per submission.
/// Letters per submission.
pub const MAX_LETTERS: usize = 3;
/// Clues per letter.
pub const MAX_CLUES: usize = 4;
/// Characters per letter, counted as Unicode scalar values (`char`), not bytes.
///
/// The Protocol says "256 characters" without saying which; the `logging`
/// crate counts `char`s too, so the two agree.
pub const MAX_CHARS: usize = 256;

/* The Chart's interface (Protocol, "The Chart's interface"). The WG has no
Chart trait yet, so this one is ours; it follows the Protocol's listing with
four deliberate differences, all written down in the review report:
- `apply` returns the `Report`s it caused. The Protocol says it returns
  nothing, but a Ship sinks *inside* `apply` ("there is no sinking step"),
  so the `Fired`/`Hit`/`Sunk` events have to come out of `apply` or they
  would be lost;
- `GenError` is an associated type instead of the Protocol's `GenError` enum,
  which no WG crate publishes yet;
- `Map` is an associated type instead of `&impl Map`, because the `Welcome`
  needs an owned `Clone + PartialEq + Send` map (bounds of `AdmiraltyToShip`);
- `is_sunken` and `learn` have a default body, so a Chart written before them
  still compiles; a real Chart should implement both.
`apply` takes only a `ValidatedAction`, which only `validate` can build, so
an unvalidated action is never applied.*/
/// The game world, as seen by the Admiralty.
///
/// The Admiralty calls it synchronously and owns it: the Chart sends nothing.
pub trait Chart: Sized {
    /// Proof that an action was validated. Only [`Chart::validate`] can build one.
    type ValidatedAction: Debug;
    /// Why generation failed.
    type GenError: Debug;
    /// The concrete map, copied into every `Welcome` (bounds of `AdmiraltyToShip`).
    type Map: Map + Clone + PartialEq + Debug + Send + 'static;

    /// Builds the world from the game seed.
    ///
    /// # Errors
    /// Parameters refused, or generation failed.
    fn generate(seed: Seed, params: &Params) -> Result<Self, Self::GenError>;

    /// Checks an action without changing anything; may be called speculatively.
    ///
    /// # Errors
    /// The action is illegal now (a Chart-level [`Rejection`]).
    fn validate(&self, ship: ShipId, action: &Action) -> Result<Self::ValidatedAction, Rejection>;

    /// Applies a validated action and returns the reports it caused. Cannot fail.
    ///
    /// Legality is judged at application time, so the Admiralty calls it right
    /// after [`Chart::validate`], with nothing in between.
    fn apply(&mut self, action: Self::ValidatedAction) -> Vec<Report>;

    /// Ends the round: the round number advances and the Islands take their turn.
    fn advance_round(&mut self) -> Vec<Report>;

    /// Tells the Chart that `to` received `clues` in a letter relayed by the
    /// Admiralty (Protocol, "The Chart's interface": `learn`).
    ///
    /// The Protocol does not say what the Chart does with them (the clues may
    /// be lies); the Admiralty only promises to call it once per delivered
    /// letter that carries clues, at the end of the round, in conflict order.
    /// The default does nothing.
    fn learn(&mut self, to: ShipId, clues: &[Clue]) {
        let _ = (to, clues);
    }

    /// What `ship` is permitted to see. Pure, may be called at will.
    ///
    /// A Chart may return `None` or a view with [`ShipStatus::Sunk`] for a
    /// sunk Ship: the Admiralty asks [`Chart::is_sunken`] to tell them apart.
    fn view_for(&self, ship: ShipId) -> Option<ShipView>;

    /// Whether `ship` is out of the game: sunk, or not a Ship of this game.
    ///
    /// The default reads [`Chart::view_for`]: `None`, or a view whose status is
    /// [`ShipStatus::Sunk`], means sunk.
    fn is_sunken(&self, ship: ShipId) -> bool {
        self.view_for(ship)
            .is_none_or(|view| matches!(view.ship_status, ShipStatus::Sunk { .. }))
    }

    /// What a spectator sees: everything.
    fn spectator_view(&self) -> SpectatorView;

    /// `Some` once the game is over (correct declaration, round cap, nobody afloat).
    fn outcome(&self) -> Option<Outcome>;

    /// The parameters the world was generated with.
    fn params(&self) -> Params;

    /// The public map, fixed for the whole game.
    fn map(&self) -> &Self::Map;

    /// The wind seed: never the seed the world was generated from.
    fn weather_seed(&self) -> Seed;

    /// The round being played (rounds are numbered from 1).
    fn round(&self) -> Round;
}

/// Admiralty → Ship messages for Chart `C`.
pub type ToShip<C> = AdmiraltyToShip<<C as Chart>::Map>;

/* The first broken limit wins: letters, then clues, then characters.
`chars().nth(MAX_CHARS)` counts characters, not bytes, and stops at the first extra one.*/
/// Checks an outbox against the mail limits.
///
/// Never panics and reads at most `MAX_CHARS + 1` characters of each text,
/// however long it is.
///
/// # Errors
/// The first limit broken, as the WG [`MailRefused`] reason. The WG
/// `Rejection::MailRefused` carries no reason, so the Ship never sees it: the
/// Admiralty only writes it in the logs.
pub fn check_mail(outbox: &[Letter]) -> Result<(), MailRefused> {
    if outbox.len() > MAX_LETTERS {
        return Err(MailRefused::TooMuchMessages);
    }
    for letter in outbox {
        if letter.clues.len() > MAX_CLUES {
            return Err(MailRefused::TooMuchClues);
        }
        if letter.text.chars().nth(MAX_CHARS).is_some() {
            return Err(MailRefused::TooMuchCharacters);
        }
    }
    Ok(())
}

/// Whether an outbox respects the mail limits (same rule as [`check_mail`]).
#[must_use]
pub fn mail_within_limits(outbox: &[Letter]) -> bool {
    check_mail(outbox).is_ok()
}

/* Names for the WG logging crate, which asks for conversion functions instead
of hand-typed strings. `Action` is `#[non_exhaustive]`: a future variant is
named "Other" instead of breaking the build.*/
/// The name of an action, for `Fields::action`.
#[must_use]
pub fn action_name(action: &Action) -> &'static str {
    match action {
        Action::Move { .. } => "Move",
        Action::Moor { .. } => "Moor",
        Action::AskClue => "AskClue",
        Action::Bombard { .. } => "Bombard",
        Action::ProposeAlliance { .. } => "ProposeAlliance",
        Action::AcceptAlliance { .. } => "AcceptAlliance",
        Action::BreakAlliance => "BreakAlliance",
        Action::Declare => "Declare",
        Action::Hold => "Hold",
        _ => "Other",
    }
}

/// The name of a rejection, for `Fields::rejection`.
#[must_use]
pub fn rejection_name(rejection: Rejection) -> &'static str {
    match rejection {
        Rejection::NotANeighbour => "NotANeighbour",
        Rejection::OutsideArchipelago => "OutsideArchipelago",
        Rejection::CellIsLand => "CellIsLand",
        Rejection::CellOccupied => "CellOccupied",
        Rejection::AgainstTheWind => "AgainstTheWind",
        Rejection::NotMoored => "NotMoored",
        Rejection::OutOfRange => "OutOfRange",
        Rejection::NotVisible => "NotVisible",
        Rejection::AlreadyAllied { .. } => "AlreadyAllied",
        Rejection::NotAllied => "NotAllied",
        Rejection::TargetHasSunk => "TargetHasSunk",
        Rejection::NoBerth => "NoBerth",
        Rejection::NoSuchProposal => "NoSuchProposal",
        Rejection::IslandRefused => "IslandRefused",
        Rejection::MailRefused => "MailRefused",
        Rejection::RoundError => "RoundError",
    }
}

/// The name of a mail refusal, written in the log message.
#[must_use]
pub fn mail_refused_name(reason: MailRefused) -> &'static str {
    match reason {
        MailRefused::TooMuchCharacters => "TooMuchCharacters",
        MailRefused::TooMuchClues => "TooMuchClues",
        MailRefused::TooMuchMessages => "TooMuchMessages",
    }
}

/// The name of an end reason, for `Fields::reason`.
#[must_use]
pub fn end_reason_name(reason: EndReason) -> &'static str {
    match reason {
        EndReason::Sunk => "Sunk",
        EndReason::Declared => "Declared",
        EndReason::RoundCap => "RoundCap",
    }
}

/* The mode is secret for the logs ("never log the turn mode"), so `SetMode`
is named without its value.*/
/// The name of a Cartographer command, without its arguments.
#[must_use]
pub fn command_name(command: &CartographerToAdmiralty) -> &'static str {
    match command {
        CartographerToAdmiralty::Pause => "Pause",
        CartographerToAdmiralty::Resume => "Resume",
        CartographerToAdmiralty::Step => "Step",
        CartographerToAdmiralty::SetMode { .. } => "SetMode",
        CartographerToAdmiralty::SetDeadline { .. } => "SetDeadline",
        CartographerToAdmiralty::ExpireTurn { .. } => "ExpireTurn",
        CartographerToAdmiralty::Dump => "Dump",
    }
}
