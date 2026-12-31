//!Cartographer
//!
use common::geometry::{Cell, Direction, Map, Terrain};
use common::messages::api::cartographer::{CartographerMessageManager, CommsOutcome};
use common::messages::messages::message_types::{AdmiraltyToCartographer, CartographerToAdmiralty};
use common::shared::{IslandId, Round, ShipId, TurnMode};
use common::views::{Event, Report, ShipStatus, SpectatorView};
use crossbeam_channel::{Receiver, Sender, TryRecvError};
use log::{debug, info, warn};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::thread;
use std::time::Duration;

///User commands
#[derive(Clone, PartialEq, Debug)]
pub enum UserCommand {
    ///command to the admiralty
    Control(CartographerToAdmiralty),
    ///ship details
    InspectShip(ShipId),
    ///island details
    InspectIsland(IslandId),
    ///redraw based on last snapshot
    Redraw,
    ///commands list
    Help,
    ///close the Cartographer
    Quit,
}

///User commands error
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UserCommandError {
    ///empty line
    Empty,
    ///unknown command
    UnknownCommand(String),
    ///missing argument
    MissingArgument(&'static str),
    ///invalid argument
    InvalidArgument(&'static str),
}

impl std::fmt::Display for UserCommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "Error, empty command"),
            Self::UnknownCommand(cmd) => write!(
                f,
                "Unknown command {cmd}. Type 'help' to discover all the commands you can use."
            ),
            Self::MissingArgument(arg) => write!(f, "missing argument: {arg}"),
            Self::InvalidArgument(arg) => write!(f, "argument {arg}, is not valid"),
        }
    }
}

///Converts the text in command
/// # Errors
/// If the command is incorrect it returns `UserCommandError`
// Ai ghenerated function. prompt "non capisco come generare la funzione che mi gestisce i comandi utente in input"
pub fn parse_user_command(line: &str) -> Result<UserCommand, UserCommandError> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let Some(&cmd) = parts.first() else {
        return Err(UserCommandError::Empty);
    };

    match cmd.to_ascii_lowercase().as_str() {
        "pause" | "p" => Ok(UserCommand::Control(CartographerToAdmiralty::Pause)),
        "resume" | "r" => Ok(UserCommand::Control(CartographerToAdmiralty::Resume)),
        "step" | "s" => Ok(UserCommand::Control(CartographerToAdmiralty::Step)),
        "dump" | "d" => Ok(UserCommand::Control(CartographerToAdmiralty::Dump)),
        "redraw" | "view" => Ok(UserCommand::Redraw),
        "help" | "h" | "?" => Ok(UserCommand::Help),
        "quit" | "exit" | "q" => Ok(UserCommand::Quit),
        "mode" => {
            let arg = parts.get(1).ok_or(UserCommandError::MissingArgument("<seq|sim>"))?;
            let mode = match arg.to_ascii_lowercase().as_str() {
                "seq" | "sequential" => TurnMode::Sequential,
                "sim" | "simultaneous" => TurnMode::Simultaneous,
                _ => return Err(UserCommandError::InvalidArgument("usa 'seq' o 'sim'")),
            };
            Ok(UserCommand::Control(CartographerToAdmiralty::SetMode { mode }))
        }
        "deadline" => {
            let arg = parts.get(1).ok_or(UserCommandError::MissingArgument("<ms>"))?;
            let deadline_ms = arg
                .parse::<u32>()
                .map_err(|_| UserCommandError::InvalidArgument("ms deve essere u32"))?;
            Ok(UserCommand::Control(CartographerToAdmiralty::SetDeadline {
                deadline_ms,
            }))
        }
        "expire" => {
            let arg = parts.get(1).ok_or(UserCommandError::MissingArgument("<ship_id>"))?;
            let id = arg
                .parse::<u8>()
                .map_err(|_| UserCommandError::InvalidArgument("ship_id deve essere u8"))?;
            Ok(UserCommand::Control(CartographerToAdmiralty::ExpireTurn {
                ship: ShipId(id),
            }))
        }
        "ship" => {
            let arg = parts.get(1).ok_or(UserCommandError::MissingArgument("<ship_id>"))?;
            let id = arg
                .parse::<u8>()
                .map_err(|_| UserCommandError::InvalidArgument("ship_id deve essere u8"))?;
            Ok(UserCommand::InspectShip(ShipId(id)))
        }
        "island" => {
            let arg = parts.get(1).ok_or(UserCommandError::MissingArgument("<island_id>"))?;
            let id = arg
                .parse::<u8>()
                .map_err(|_| UserCommandError::InvalidArgument("island_id deve essere u8"))?;
            Ok(UserCommand::InspectIsland(IslandId(id)))
        }
        other => Err(UserCommandError::UnknownCommand(other.to_owned())),
    }
}

///Last snapshot
#[derive(Debug)]
pub struct Observed {
    ///round
    pub round: Round,
    ///game mod
    pub mode: TurnMode,
    ///spectator view
    pub state: SpectatorView,
    ///events
    pub events: Vec<Event>,
    ///number of letter exchanged
    pub letters_count: usize,
}

///Wind rapresentation
#[must_use]
pub fn wind_label(d: Direction) -> &'static str {
    match d {
        Direction::East => "E->",
        Direction::NorthEast => "NE/",
        Direction::NorthWest => "\\NW",
        Direction::West => "<-W",
        Direction::SouthWest => "/SW",
        Direction::SouthEast => "SE\\",
    }
}

///Map rapresentation
///Ai generated function. prompt "come rappresento la mappa"
#[must_use]
pub fn render_snapshot<M: Map>(snap: &Observed, map: &M) -> String {
    let mut out = String::new();

    writeln!(
        out,
        "=========================================================================="
    )
    .expect("writing to a String cannot fail");
    writeln!(
        out,
        " CARTOGRAPHER VIEW | Round: {:>3} | Letters: {}",
        snap.round, snap.letters_count
    )
    .expect("writing to a String cannot fail");
    writeln!(
        out,
        "=========================================================================="
    )
    .expect("writing to a String cannot fail");

    render_hex_grid(snap, map, &mut out);

    writeln!(
        out,
        "--------------------------------------------------------------------------"
    )
    .expect("writing to a String cannot fail");
    writeln!(out, "FLEET:").expect("writing to a String cannot fail");

    for (ship_id, maybe_view) in snap.state.ship_views.iter() {
        let Some(view) = maybe_view else {
            writeln!(out, "  Ship {} [NO VIEW]", ship_id.0).expect("writing to a String cannot fail");
            continue;
        };

        match &view.ship_status {
            ShipStatus::Afloat {
                position,
                hull,
                moored,
                ally,
                owned_clues,
            } => {
                let ally_str = ally.map_or_else(|| "-".to_owned(), |id| format!("S{}", id.0));
                writeln!(
                    out,
                    "  Ship {} [AFLOAT] Pos=({:>3},{:>3}) Hull={} Moored={} Ally={:<3} Clues={}",
                    ship_id.0,
                    position.q,
                    position.r,
                    hull,
                    moored,
                    ally_str,
                    owned_clues.len()
                )
                .expect("writing to a String cannot fail");
            }
            ShipStatus::Sunk {
                sunk_round,
                full_strength_clues_at_sinking,
            } => {
                writeln!(
                    out,
                    "  Ship {} [SUNK  ] SunkRound={} FullCluesAtSinking={}",
                    ship_id.0, sunk_round, full_strength_clues_at_sinking
                )
                .expect("writing to a String cannot fail");
            }
        }
    }

    if !snap.events.is_empty() {
        writeln!(
            out,
            "--------------------------------------------------------------------------"
        )
        .expect("writing to a String cannot fail");
        writeln!(out, "ROUND EVENTS {} ({}):", snap.round, snap.events.len()).expect("writing to a String cannot fail");
        for ev in &snap.events {
            writeln!(out, "  - {ev:?}").expect("writing to a String cannot fail");
        }
    }

    if !snap.state.events.is_empty() {
        writeln!(
            out,
            "--------------------------------------------------------------------------"
        )
        .expect("writing to a String cannot fail");
        writeln!(out, "REPORTS SUBMITTED ({}):", snap.state.events.len()).expect("writing to a String cannot fail");
        for report in &snap.state.events {
            format_report(report, &mut out);
        }
    }

    out
}

fn format_report(report: &Report, out: &mut String) {
    let recipients: Vec<u8> = report.to.iter().map(|s| s.0).collect();
    writeln!(out, "  - to={recipients:?} {:?}", report.event).expect("writing to a String cannot fail");
}

fn render_hex_grid<M: Map>(snap: &Observed, map: &M, out: &mut String) {
    let radius = i32::try_from(map.radius()).unwrap_or(i32::MAX);
    if radius > 25 {
        writeln!(
            out,
            "[Map with radius {radius} > 25: ASCII grid omitted; use 'ship <id>' or 'island <id>']"
        )
        .expect("writing to a String cannot fail");
        return;
    }

    let mut ship_at_cell: BTreeMap<Cell, ShipId> = BTreeMap::new();
    for (ship_id, pos) in snap.state.ship_position.iter() {
        if let Some(cell) = pos {
            ship_at_cell.insert(*cell, ship_id);
        }
    }

    for r in -radius..=radius {
        let indent = usize::try_from(r.unsigned_abs()).unwrap_or(0).saturating_mul(2);
        write!(out, "{:indent$}", "").expect("writing to a String cannot fail");

        let q_min = (-radius).max(-r - radius);
        let q_max = radius.min(-r + radius);
        for q in q_min..=q_max {
            let cell = Cell { q, r };
            let token = format_cell_token(cell, map, &ship_at_cell);
            write!(out, "{token:<3} ").expect("writing to a String cannot fail");
        }
        out.push('\n');
    }

    writeln!(out, "Legend: S#=Ship | I#=Island | ##=Cliff | ^^=Rock |  .=Sea")
        .expect("writing to a String cannot fail");
}

fn format_cell_token<M: Map>(cell: Cell, map: &M, ship_at_cell: &BTreeMap<Cell, ShipId>) -> String {
    if let Some(&ship_id) = ship_at_cell.get(&cell) {
        return format!("S{}", ship_id.0);
    }
    match map.terrain(cell) {
        Some(Terrain::Island(id)) => format!("I{}", id.0),
        Some(Terrain::Cliff) => "##".to_owned(),
        Some(Terrain::Rock) => "^^".to_owned(),
        Some(Terrain::Clear) | None => " .".to_owned(),
    }
}

///Cartographer config
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CartographerConfig {
    ///draw the map in every new state
    pub auto_render: bool,
    ///send pause to the admiralty
    pub start_paused: bool,
}

impl Default for CartographerConfig {
    fn default() -> Self {
        Self {
            auto_render: true,
            start_paused: false,
        }
    }
}

///Spectator
pub struct Cartographer<M: Map, C: CartographerMessageManager> {
    map: M,
    comms: C,
    user_commands: Receiver<UserCommand>,
    latest_snapshot: Option<Observed>,
    config: CartographerConfig,
    write_error_logged: bool,
}

impl<M: Map, C: CartographerMessageManager> Cartographer<M, C> {
    ///new cartographer
    #[must_use]
    pub fn new(map: M, comms: C, user_commands: Receiver<UserCommand>, config: CartographerConfig) -> Self {
        Self {
            map,
            comms,
            user_commands,
            latest_snapshot: None,
            config,
            write_error_logged: false,
        }
    }

    ///last snapshot
    #[must_use]
    pub fn latest_snapshot(&self) -> Option<&Observed> {
        self.latest_snapshot.as_ref()
    }

    fn write_line<W: Write>(&mut self, out: &mut W, text: &str) {
        if let Err(err) = writeln!(out, "{text}").and_then(|()| out.flush())
            && !self.write_error_logged
        {
            warn!(target: "cartographer", "Output viewer write error: {err}");
            self.write_error_logged = true;
        }
    }

    ///message from admiralty
    pub fn handle_admiralty<W: Write>(&mut self, msg: AdmiraltyToCartographer, out: &mut W) {
        let AdmiraltyToCartographer::State {
            round,
            state,
            events,
            mode,
            letters,
        } = msg;

        info!(
            target: "cartographer",
            "Full status received: round={round}, events={}, letters={}",
            events.len(),
            letters.len()
        );
        let snap = Observed {
            round,
            mode,
            state,
            events,
            letters_count: letters.len(),
        };
        if self.config.auto_render {
            let rendered = render_snapshot(&snap, &self.map);
            self.write_line(out, &rendered);
        }
        self.latest_snapshot = Some(snap);
    }

    ///user command
    pub fn handle_user_command<W: Write>(&mut self, cmd: UserCommand, out: &mut W) -> bool {
        match cmd {
            UserCommand::Control(ctrl) => {
                self.send_control(ctrl, out);
            }
            UserCommand::InspectShip(ship_id) => {
                let text = self.latest_snapshot.as_ref().map_or_else(
                    || "Nothing has been received from the Admiralty yet.".to_owned(),
                    |snap| Self::inspect_ship(snap, ship_id),
                );
                self.write_line(out, &text);
            }
            UserCommand::InspectIsland(island_id) => {
                let text = Self::inspect_island(&self.map, island_id, self.latest_snapshot.as_ref());
                self.write_line(out, &text);
            }
            UserCommand::Redraw => {
                let text = self.latest_snapshot.as_ref().map_or_else(
                    || "Nothing has been received from the Admiralty yet.".to_owned(),
                    |snap| render_snapshot(snap, &self.map),
                );
                self.write_line(out, &text);
            }
            UserCommand::Help => {
                self.write_line(
                    out,
                    "Cartographer Commands:\n  pause | resume | step | dump | redraw | quit\n  mode <seq|sim> | deadline <ms> | expire <ship_id>\n  ship <ship_id> | island <island_id>",
                );
            }
            UserCommand::Quit => {
                info!(target: "cartographer", "Exit requested by the user (the game continues).");
                self.send_control(CartographerToAdmiralty::Resume, out);
                self.write_line(
                    out,
                    "[Cartographer] Voluntary disconnection. The match continues without an observer.",
                );
                return false;
            }
        }
        true
    }

    ///ship info
    #[must_use]
    pub fn inspect_ship(snap: &Observed, ship: ShipId) -> String {
        match snap.state.ship_views.get(ship) {
            Some(view) => match &view.ship_status {
                ShipStatus::Afloat {
                    position,
                    hull,
                    moored,
                    ally,
                    owned_clues,
                } => {
                    let visible: Vec<u8> = view
                        .ship_position
                        .iter()
                        .filter_map(|(id, pos)| pos.as_ref().map(|_| id.0))
                        .collect();
                    format!(
                        "Ship Inspection {} (Round {}):\n  Status: Afloat\n  Position: ({}, {})\n  Hull: {}\n  Moored: {}\n  Ally: {:?}\n  Visible ships: {:?}\n  Clues held ({}): {:?}",
                        ship.0,
                        snap.round,
                        position.q,
                        position.r,
                        hull,
                        moored,
                        ally,
                        visible,
                        owned_clues.len(),
                        owned_clues
                    )
                }
                ShipStatus::Sunk {
                    sunk_round,
                    full_strength_clues_at_sinking,
                } => format!(
                    "Ship {} Inspection (Round {}):\n  Status: Sunk in round {}\n  Full-strength clues at the time of sinking: {}",
                    ship.0, snap.round, sunk_round, full_strength_clues_at_sinking
                ),
            },
            None => format!("No ship found with ID {}", ship.0),
        }
    }

    ///island info
    #[must_use]
    pub fn inspect_island(map: &M, island: IslandId, snap: Option<&Observed>) -> String {
        let cells: Vec<Cell> = Cell { q: 0, r: 0 }
            .disc(map.radius())
            .filter(|&cell| map.terrain(cell) == Some(Terrain::Island(island)))
            .collect();

        let footprint: Vec<(i32, i32)> = cells.iter().map(|c| (c.q, c.r)).collect();

        let moored_ships: Vec<u8> = match snap {
            Some(s) => s
                .state
                .ship_views
                .iter()
                .filter_map(|(ship_id, maybe_view)| {
                    let view = maybe_view.as_ref()?;
                    if let ShipStatus::Afloat {
                        position, moored: true, ..
                    } = &view.ship_status
                    {
                        let is_adjacent = cells.iter().any(|c| {
                            (c.q - position.q).abs() <= 1
                                && (c.r - position.r).abs() <= 1
                                && (c.q + c.r - (position.q + position.r)).abs() <= 1
                        });
                        if is_adjacent {
                            return Some(ship_id.0);
                        }
                    }
                    None
                })
                .collect(),
            None => Vec::new(),
        };

        format!(
            "Inspection Island {}:\nCell footprint: {:?}\nMoored ships: {:?}",
            island.0, footprint, moored_ships
        )
    }
    ///general loop
    pub fn run<W: Write>(&mut self, out: &mut W) {
        info!(target: "cartographer", "Cartographer started");

        if self.config.start_paused {
            self.send_control(CartographerToAdmiralty::Pause, out);
        }

        let mut user_open = true;
        loop {
            match self.comms.try_receive_from_admiralty() {
                CommsOutcome::Success(Some(msg)) => {
                    self.handle_admiralty(msg, out);
                }
                CommsOutcome::Success(None) => {}
                CommsOutcome::NonExistent => {
                    info!(target: "cartographer", "Admiralty Channel closed: match over.");
                    self.write_line(out, "[Cartographer] Match finished.");
                    break;
                }
                CommsOutcome::Full | CommsOutcome::TimeOut => {
                    debug!(target: "cartographer", "Unexpected result received from the Admiralty.");
                }
            }

            if user_open {
                match self.user_commands.try_recv() {
                    Ok(cmd) => {
                        if !self.handle_user_command(cmd, out) {
                            break;
                        }
                    }
                    Err(TryRecvError::Empty) => {}
                    Err(TryRecvError::Disconnected) => {
                        debug!(target: "cartographer", "User command channel closed; continuing in observation-only mode.");
                        user_open = false;
                        // Nobody can type `resume` anymore; ensure the match does not stay paused.
                        self.send_control(CartographerToAdmiralty::Resume, out);
                    }
                }
            }

            thread::sleep(Duration::from_millis(10));
        }
    }

    fn send_control<W: Write>(&mut self, ctrl: CartographerToAdmiralty, out: &mut W) {
        match self.comms.send_to_admiralty(ctrl) {
            CommsOutcome::Success(_) => {}
            CommsOutcome::Full => {
                self.write_line(
                    out,
                    "[Cartographer] Channel toward the Admiralty full: command discarded.",
                );
            }
            CommsOutcome::NonExistent => {
                self.write_line(out, "[Cartographer] Error sending command (Admiralty disconnected).");
            }
            CommsOutcome::TimeOut => {
                self.write_line(out, "[Cartographer] Timeout while sending command to the Admiralty.");
            }
        }
    }
}

///thread for the stdin
///generated by AI. prompt "come leggo dal terminale"
#[must_use]
pub fn spawn_stdin_reader(cmd_tx: Sender<UserCommand>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let stdin = io::stdin();
        for line_res in stdin.lock().lines() {
            match line_res {
                Ok(line) => match parse_user_command(&line) {
                    Ok(cmd) => {
                        let is_quit = cmd == UserCommand::Quit;
                        if cmd_tx.send(cmd).is_err() || is_quit {
                            break;
                        }
                    }
                    Err(UserCommandError::Empty) => {}
                    Err(err) => {
                        eprintln!("[Cartographer] {err}");
                    }
                },
                Err(err) => {
                    warn!(target: "cartographer", "Error reading stdin: {err}");
                    break;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests;
