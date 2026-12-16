//! for the `Welcome`, the mail check and the names given to the logging crate.

use std::fmt;

use common::geometry::{Cell, DefaultMap, Map, MapError};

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

pub use common::conformance::{Chart, GenErrItem, GenError};

/// The map carried by every Admiralty → Ship message: the Chart's map copied
/// into the WG [`DefaultMap`].
pub type WelcomeMap = DefaultMap;

/// Admiralty → Ship messages.
pub type ToShip = AdmiraltyToShip<WelcomeMap>;

/// Why a game could not start.
#[derive(Debug, PartialEq, Eq)]
pub enum StartError {
    /// The Chart could not generate the world.
    Generation(GenError),
    /// The Chart's map is not a complete hexagon, so it cannot be copied into
    /// a [`WelcomeMap`] (see [`welcome_map`]).
    Map(MapError),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Generation(e) => write!(f, "generation failed: {e}"),
            StartError::Map(e) => write!(f, "the chart's map cannot be sent: {e}"),
        }
    }
}

impl std::error::Error for StartError {}

/// Copies `map` into a [`WelcomeMap`]: same radius, same terrain on every cell.
///
/// Never panics; reads each cell of the hexagon once.
///
/// # Errors
/// The WG [`MapError`] if `map` is not complete: a cell of its hexagon with no
/// terrain, or a radius the `DefaultMap` refuses.
pub fn welcome_map(map: &impl Map) -> Result<WelcomeMap, MapError> {
    let radius = map.radius();
    let cells = Cell { q: 0, r: 0 }
        .disc(radius)
        .filter_map(|cell| map.terrain(cell).map(|terrain| (cell, terrain)));
    DefaultMap::try_new(radius, cells)
}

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

/* Names for the logging crate, which asks for conversion functions instead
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
