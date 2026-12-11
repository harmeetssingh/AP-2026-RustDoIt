//!Cartographer

use common::clues::Clue;
use common::geometry::{Cell, Direction, Terrain};
use common::shared::{IslandId, Round, ShipId};
use crossbeam_channel::{Receiver, Sender, select};
use log::{debug, info, warn};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::thread;

///modulo temporaneo
pub mod protocol {

    use super::{BTreeMap, Cell, Clue, Direction, IslandId, Round, ShipId, Terrain};

    ///messaggi scambiati tra le navi
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub struct Delivered {
        ///round
        pub round: Round,
        ///indizi nel messaggio
        pub clues: Vec<Clue>,
        ///testo
        pub text: String,
        ///mittente:
        pub from: ShipId,
    }

    ///Info singola nave
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub struct ShipInfo {
        ///id
        pub id: ShipId,
        ///posizione
        pub position: Cell,
        ///HP
        pub hull: u32,
        ///max HP
        pub max_hull: u32,
        ///viva o morta
        pub afloat: bool,
        ///indicazione se è ormeggiata o meno
        pub moored_at: Option<IslandId>,
        ///alleanza
        pub ally: Option<ShipId>,
        ///indizi
        pub clues_held: Vec<Clue>,
        ///numero indizi full veri
        pub full_clue: usize,
    }

    ///Stato completo del mondo ricevuto
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub struct SpectatorView {
        ///raggio arcipelago
        pub archipelago_radius: u32,
        ///terra
        pub terrain: BTreeMap<Cell, Terrain>,
        ///tesoro
        pub treasure: Cell,
        ///direzione del vento
        pub wind: Direction,
        ///navi
        pub ships: BTreeMap<ShipId, ShipInfo>,
        ///indizio assegnato alle isole
        pub island_clues: BTreeMap<IslandId, Clue>,
        ///messaggi scambiati in un round
        pub mail: Vec<(ShipId, Delivered)>,
    }

    ///Eventi principali
    #[non_exhaustive]
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub enum Event {
        ///spostamento di una nave
        Moved {
            ///nave
            ship: ShipId,
            ///cella di partenza
            from: Cell,
            ///cella di arrivo
            to: Cell,
        },
        ///urto ad uno scoglio
        HitRock {
            ///nave
            ship: ShipId,
            ///cella dello scoglio
            at: Cell,
            ///danno
            damage: u32,
        },
        ///attracco
        Moored {
            ///nave
            ship: ShipId,
            ///isola
            island: IslandId,
        },
        ///consegna indizio da un'isola
        ClueGranted {
            ///nave
            ship: ShipId,
            ///isola
            island: IslandId,
        },
        ///battaglia tra navi
        Bombarded {
            ///attaccante
            attacker: ShipId,
            ///bersaglio
            target: ShipId,
            ///colpo a segno
            hit: bool,
            ///danno
            damage: u32,
        },
        ///nave affondata
        Sunk {
            ///nave
            ship: ShipId,
            ///eventuale colpo di grazia
            killer: Option<ShipId>,
        },
        ///creazione alleanza
        AllianceCreated {
            ///nave1
            a: ShipId,
            ///nave2
            b: ShipId,
        },
        ///rottura alleanza
        AllianceBroken {
            ///nave1
            a: ShipId,
            ///nave 2
            b: ShipId,
        },
        ///dichiarazione del tesoro
        Declared {
            ///nave
            ship: ShipId,
            ///cella
            at: Cell,
            ///corretto
            correct: bool,
        },
        ///nessuna azione
        Held {
            ///nave
            ship: ShipId,
        },
    }

    ///modalita
    #[non_exhaustive]
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    pub enum TurnMode {
        ///uno alla volta
        Sequential,
        ///tutti insieme
        Simultaneous,
    }

    ///messaggi inviati dal Cartoghrapher
    #[non_exhaustive]
    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    pub enum CartographerToAdmiralty {
        ///pause dell'avanzamento automatico dei round
        Pause,
        ///ripresa
        Resume,
        ///avanza di un round
        Step,
        ///cambia modalità tra sequenziale e simultanea
        SetMode {
            ///modalità
            mode: TurnMode,
        },
        ///nuovo timeout
        SetDeadLine {
            ///deadline
            deadline: u32,
        },
        ///termina round forzata
        ExpireTurn {
            ///nave
            ship: ShipId,
        },
        ///stato completo
        Dump,
    }

    ///Messaggi ricevuti dal Cartographer
    #[non_exhaustive]
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub enum AdmiraltyToCartographer {
        ///Aggiornamento stato
        State {
            ///round
            round: Round,
            ///mondo
            state: SpectatorView,
            ///eventi avvenuti nel round
            events: Vec<Event>,
            ///modalità
            mode: TurnMode,
        },
    }
}

use protocol::{AdmiraltyToCartographer, CartographerToAdmiralty, Event, SpectatorView, TurnMode};

///comandi utente
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UserCommand {
    ///controllo privilegiato all'Admiralty
    Control(CartographerToAdmiralty),
    ///info nave
    InspectShip(ShipId),
    ///info isola
    InspectIsland(IslandId),
    ///ultimo stato
    Redraw,
    ///elenco comandi
    Help,
    ///prosegui la partita senza spettatore
    Quit,
}

///Errori comandi utente
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UserCommandError {
    ///riga vuota
    Empty,
    ///comando non riconosciuto
    UnknownCommand(String),
    ///parametro mancance
    MissingArgument(&'static str),
    ///errore di conversione
    InvalidArgument(&'static str),
}

impl std::fmt::Display for UserCommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => write!(f, "comando vuoto"),
            Self::UnknownCommand(cmd) => write!(
                f,
                "comando {cmd} sconosciuto. Digita Help per scoprire tutti i comandi che puoi usare"
            ),
            Self::MissingArgument(arg) => write!(f, "argomento mancante: {arg}"),
            Self::InvalidArgument(arg) => write!(f, "argomento {arg} non valido"),
        }
    }
}

///Conversione del testo in comando. Funzione generata dall'IA. prompt "non so come scrivere la funzione che mi trasforma il testo in comando"
/// # Errors
/// Restituisce `UserCommandError` se la stringa è vuota, sconosciuta o ha parametri malformati.
// Funzione generata dall'IA. prompt "non capisco come generare la funzione che mi gestisce i comandi utente in input. falla e spiegamela"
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
            Ok(UserCommand::Control(CartographerToAdmiralty::SetDeadLine {
                deadline: deadline_ms,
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

///cosa abbiamo ricevuto dall'Admiralty
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Observed {
    ///round
    pub round: Round,
    ///modalita
    pub mode: TurnMode,
    ///mondo
    pub state: SpectatorView,
    ///eventi
    pub events: Vec<Event>,
}

///Rappresentazione della mappa
///Funzione generata dall'IA. prompt: "mi hai detto di rappresentare la mappa ma come lo faccio"
///Rappresentazione della mappa
#[must_use]
pub fn render_snapshot(snap: &Observed) -> String {
    let mut out = String::new();

    writeln!(
        out,
        "=========================================================================="
    )
    .expect("writing to a String cannot fail");
    writeln!(
        out,
        " CARTOGRAPHER VIEW | Round: {:>3} | Mode: {:?} | Wind: {} | Treasure: ({},{})",
        snap.round,
        snap.mode,
        wind_label(snap.state.wind),
        snap.state.treasure.q,
        snap.state.treasure.r
    )
    .expect("writing to a String cannot fail");
    writeln!(
        out,
        "=========================================================================="
    )
    .expect("writing to a String cannot fail");

    render_hex_grid(snap, &mut out);

    writeln!(
        out,
        "--------------------------------------------------------------------------"
    )
    .expect("writing to a String cannot fail");
    writeln!(out, "FLOTTA:").expect("writing to a String cannot fail");
    for (&ship_id, info) in &snap.state.ships {
        let status = if info.afloat { "AFLOAT" } else { "SUNK  " };
        let moored = info.moored_at.map_or_else(|| "-".to_owned(), |id| format!("I{}", id.0));
        let ally = info.ally.map_or_else(|| "-".to_owned(), |id| format!("S{}", id.0));
        writeln!(
            out,
            "  Ship {} [{}] Pos=({:>3},{:>3}) Hull={}/{} Moored={:<3} Ally={:<3} Clues={} (Full={})",
            ship_id.0,
            status,
            info.position.q,
            info.position.r,
            info.hull,
            info.max_hull,
            moored,
            ally,
            info.clues_held.len(),
            info.full_clue
        )
        .expect("writing to a String cannot fail");
    }

    if !snap.events.is_empty() {
        writeln!(
            out,
            "--------------------------------------------------------------------------"
        )
        .expect("writing to a String cannot fail");
        writeln!(out, "EVENTI DEL ROUND {}:", snap.round).expect("writing to a String cannot fail");
        for ev in &snap.events {
            writeln!(out, "  - {ev:?}").expect("writing to a String cannot fail");
        }
    }

    if !snap.state.mail.is_empty() {
        writeln!(
            out,
            "--------------------------------------------------------------------------"
        )
        .expect("writing to a String cannot fail");
        writeln!(out, "MESSAGGI RELAYED ({}):", snap.state.mail.len()).expect("writing to a String cannot fail");
        for (to, msg) in &snap.state.mail {
            writeln!(
                out,
                "  S{} -> S{}: clues={} text={:?}",
                msg.from.0,
                to.0,
                msg.clues.len(),
                msg.text
            )
            .expect("writing to a String cannot fail");
        }
    }

    out
}

#[must_use]
///Rappresentazione del vento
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

fn render_hex_grid(snap: &Observed, out: &mut String) {
    let radius = i32::try_from(snap.state.archipelago_radius).unwrap_or(i32::MAX);
    if radius > 25 {
        writeln!(
            out,
            "[Mappa con raggio {radius} > 25: griglia ASCII omessa, usa 'ship <id>' o 'island <id>']"
        )
        .expect("writing to a String cannot fail");
        return;
    }

    let mut ship_at_cell: BTreeMap<Cell, ShipId> = BTreeMap::new();
    for (&ship_id, info) in &snap.state.ships {
        if info.afloat {
            ship_at_cell.insert(info.position, ship_id);
        }
    }

    for r in -radius..=radius {
        let indent = usize::try_from(r.unsigned_abs()).unwrap_or(0).saturating_mul(2);
        write!(out, "{:indent$}", "").expect("writing to a String cannot fail");

        let q_min = (-radius).max(-r - radius);
        let q_max = radius.min(-r + radius);
        for q in q_min..=q_max {
            let cell = Cell { q, r };
            let token = format_cell_token(cell, &snap.state, &ship_at_cell);
            write!(out, "{token:<3} ").expect("writing to a String cannot fail");
        }
        out.push('\n');
    }

    writeln!(
        out,
        "Legenda: S#=Nave | #!=Nave sul tesoro | X!=Tesoro | I#=Isola | ##=Scogliera | ^^=Scoglio |  .=Mare"
    )
    .expect("writing to a String cannot fail");
}

fn format_cell_token(cell: Cell, state: &SpectatorView, ship_at_cell: &BTreeMap<Cell, ShipId>) -> String {
    if let Some(&ship_id) = ship_at_cell.get(&cell) {
        if cell == state.treasure {
            return format!("{}!", ship_id.0);
        }
        return format!("S{}", ship_id.0);
    }
    if cell == state.treasure {
        return "X!".to_owned();
    }
    match state.terrain.get(&cell) {
        Some(Terrain::Island(id)) => format!("I{}", id.0),
        Some(Terrain::Cliff) => "##".to_owned(),
        Some(Terrain::Rock) => "^^".to_owned(),
        Some(Terrain::Clear) | None => " .".to_owned(),
    }
}

///Opzioni Cartographer
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CartographerConfig {
    ///stampo la mappa ad ogni stato
    pub auto_render: bool,
    ///pause all'Admiralty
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

///Spettaore privilegiato
pub struct Cartographer {
    from_admiralty: Receiver<AdmiraltyToCartographer>,
    to_admiralty: Sender<CartographerToAdmiralty>,
    user_commands: Receiver<UserCommand>,
    latest_snapshot: Option<Observed>,
    config: CartographerConfig,
    write_error_logged: bool,
}

impl Cartographer {
    ///creazione
    #[must_use]
    pub fn new(
        from_admiralty: Receiver<AdmiraltyToCartographer>,
        to_admiralty: Sender<CartographerToAdmiralty>,
        user_commands: Receiver<UserCommand>,
        config: CartographerConfig,
    ) -> Self {
        Self {
            from_admiralty,
            to_admiralty,
            user_commands,
            latest_snapshot: None,
            config,
            write_error_logged: false,
        }
    }

    ///ultimo stato
    #[must_use]
    pub fn latest_snapshot(&self) -> Option<&Observed> {
        self.latest_snapshot.as_ref()
    }

    fn write_line<W: Write>(&mut self, out: &mut W, text: &str) {
        if let Err(err) = writeln!(out, "{text}").and_then(|()| out.flush())
            && !self.write_error_logged
        {
            warn!(target: "cartographer", "Errore di scrittura output viewer: {err}");
            self.write_error_logged = true;
        }
    }

    ///Elaborazione messaggio dall'admiralty
    pub fn handle_admiralty<W: Write>(&mut self, msg: AdmiraltyToCartographer, out: &mut W) {
        match msg {
            AdmiraltyToCartographer::State {
                round,
                state,
                events,
                mode,
            } => {
                info!(
                    target: "cartographer",
                    "Ricevuto stato completo: round={round}, mode={mode:?}, events={}",
                    events.len()
                );
                let snap = Observed {
                    round,
                    mode,
                    state,
                    events,
                };
                if self.config.auto_render {
                    let rendered = render_snapshot(&snap);
                    self.write_line(out, &rendered);
                }
                self.latest_snapshot = Some(snap);
            }
            #[allow(unreachable_patterns)]
            other => {
                debug!(target: "cartographer", "ignoring {other:?}");
            }
        }
    }

    ///Elaborazione comando utente
    pub fn handle_user_command<W: Write>(&mut self, cmd: &UserCommand, out: &mut W) -> bool {
        match cmd {
            UserCommand::Control(ctrl) => {
                self.send_control(*ctrl, out);
            }
            UserCommand::InspectShip(ship_id) => {
                let text = self.latest_snapshot.as_ref().map_or_else(
                    || "Nessuno stato ancora ricevuto dall'Admiralty.".to_owned(),
                    |snap| Self::inspect_ship(snap, *ship_id),
                );
                self.write_line(out, &text);
            }
            UserCommand::InspectIsland(island_id) => {
                let text = self.latest_snapshot.as_ref().map_or_else(
                    || "Nessuno stato ancora ricevuto dall'Admiralty.".to_owned(),
                    |snap| Self::inspect_island(snap, *island_id),
                );
                self.write_line(out, &text);
            }
            UserCommand::Redraw => {
                let text = self.latest_snapshot.as_ref().map_or_else(
                    || "Nessuno stato ancora ricevuto dall'Admiralty.".to_owned(),
                    render_snapshot,
                );
                self.write_line(out, &text);
            }
            UserCommand::Help => {
                self.write_line(
                    out,
                    "Comandi Cartographer:\n  pause | resume | step | dump | redraw | quit\n  mode <seq|sim> | deadline <ms> | expire <ship_id>\n  ship <ship_id> | island <island_id>",
                );
            }
            UserCommand::Quit => {
                info!(target: "cartographer", "Uscita richiesta dall'utente (il gioco prosegue).");
                self.write_line(
                    out,
                    "[Cartographer] Disconnessione volontaria. La partita prosegue senza osservatore.",
                );
                return false;
            }
        }
        true
    }

    ///dettagli nave
    #[must_use]
    pub fn inspect_ship(snap: &Observed, ship: ShipId) -> String {
        match snap.state.ships.get(&ship) {
            Some(info) => format!(
                "Ispezione Ship {} (Round {}):\n  Stato: {}\n  Posizione: ({}, {})\n  Scafo: {}/{}\n  Ormeggiata a: {:?}\n  Alleato: {:?}\n  Indizi posseduti ({} totali, {} full-strength): {:?}",
                ship.0,
                snap.round,
                if info.afloat { "A galla" } else { "Affondata" },
                info.position.q,
                info.position.r,
                info.hull,
                info.max_hull,
                info.moored_at,
                info.ally,
                info.clues_held.len(),
                info.full_clue,
                info.clues_held
            ),
            None => format!("Nessuna nave trovata con ID {}", ship.0),
        }
    }

    ///Dettagli isola
    #[must_use]
    pub fn inspect_island(snap: &Observed, island: IslandId) -> String {
        let cells: Vec<(i32, i32)> = snap
            .state
            .terrain
            .iter()
            .filter_map(|(&cell, &t)| {
                if t == Terrain::Island(island) {
                    Some((cell.q, cell.r))
                } else {
                    None
                }
            })
            .collect();

        let clue = snap.state.island_clues.get(&island);
        let moored_ships: Vec<u8> = snap
            .state
            .ships
            .values()
            .filter(|s| s.afloat && s.moored_at == Some(island))
            .map(|s| s.id.0)
            .collect();

        format!(
            "Ispezione Island {} (Round {}):\n  Celle footprint: {:?}\n  Indizio reale assegnato: {:?}\n  Navi attualmente ormeggiate: {:?}",
            island.0, snap.round, cells, clue, moored_ships
        )
    }

    ///loop generale
    pub fn run<W: Write>(&mut self, out: &mut W) {
        info!(target: "cartographer", "Cartographer avviato");

        if self.config.start_paused {
            self.send_control(CartographerToAdmiralty::Pause, out);
        }

        loop {
            select! {
                recv(self.from_admiralty) -> msg => {
                    if let Ok(admiralty_msg) = msg {
                        self.handle_admiralty(admiralty_msg, out);
                    } else {
                        info!(target: "cartographer", "Canale Admiralty chiuso: partita terminata.");
                        self.write_line(out, "[Cartographer] Partita terminata.");
                        break;
                    }
                }
                recv(self.user_commands) -> cmd => {
                    if let Ok(user_cmd) = cmd {
                        if !self.handle_user_command(&user_cmd, out) {
                            break;
                        }
                    } else {
                        debug!(target: "cartographer", "Canale comandi utente chiuso; proseguo in sola osservazione.");
                        while let Ok(admiralty_msg) = self.from_admiralty.recv() {
                            self.handle_admiralty(admiralty_msg, out);
                        }
                        break;
                    }
                }
            }
        }
    }

    fn send_control<W: Write>(&mut self, ctrl: CartographerToAdmiralty, out: &mut W) {
        info!(target: "cartographer", "Invio comando all'Admiralty: {ctrl:?}");
        if let Err(err) = self.to_admiralty.send(ctrl) {
            warn!(target: "cartographer", "Impossibile inviare comando ({ctrl:?}): {err}");
            self.write_line(out, "[Cartographer] Errore invio comando (Admiralty disconnessa).");
        }
    }
}

///Generazione IA prompt "come leggo dal terminale"
/// Avvia un thread dedicato alla lettura non bloccante delle righe da `stdin`.
///
/// Il `JoinHandle` restituito non va atteso con `.join()` all'uscita del Cartographer
/// perché il thread resta in attesa su `stdin` finché lo stream non viene chiuso.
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
                    warn!(target: "cartographer", "Errore lettura stdin: {err}");
                    break;
                }
            }
        }
    })
}

// Test generati dall'IA. prompt: "riscrivi questi test per questo codice"
#[cfg(test)]
mod tests {
    use super::protocol::ShipInfo;
    use super::*;
    use crossbeam_channel::unbounded;

    fn sample_spectator_view() -> SpectatorView {
        let mut terrain = BTreeMap::new();
        for q in -2..=2 {
            let r1 = (-2_i32).max(-q - 2);
            let r2 = 2_i32.min(-q + 2);
            for r in r1..=r2 {
                terrain.insert(Cell { q, r }, Terrain::Clear);
            }
        }
        terrain.insert(Cell { q: 0, r: 0 }, Terrain::Island(IslandId(1)));
        terrain.insert(Cell { q: 1, r: -1 }, Terrain::Rock);
        terrain.insert(Cell { q: -1, r: 1 }, Terrain::Cliff);

        let mut ships = BTreeMap::new();
        ships.insert(
            ShipId(0),
            ShipInfo {
                id: ShipId(0),
                position: Cell { q: 2, r: 0 },
                hull: 3,
                max_hull: 3,
                afloat: true,
                moored_at: None,
                ally: Some(ShipId(1)),
                clues_held: Vec::new(),
                full_clue: 0,
            },
        );

        let mut island_clues = BTreeMap::new();
        island_clues.insert(
            IslandId(1),
            Clue::Within {
                centre: Cell { q: 0, r: 0 },
                radius: 2,
            },
        );

        SpectatorView {
            archipelago_radius: 2,
            terrain,
            treasure: Cell { q: 0, r: 2 },
            wind: Direction::East,
            ships,
            island_clues,
            mail: Vec::new(),
        }
    }

    #[test]
    fn command_parser_handles_all_privileged_controls_and_rejects_bad_input() {
        assert_eq!(
            parse_user_command("pause"),
            Ok(UserCommand::Control(CartographerToAdmiralty::Pause))
        );
        assert_eq!(
            parse_user_command("STEP"),
            Ok(UserCommand::Control(CartographerToAdmiralty::Step))
        );
        assert_eq!(
            parse_user_command("mode sim"),
            Ok(UserCommand::Control(CartographerToAdmiralty::SetMode {
                mode: TurnMode::Simultaneous
            }))
        );
        assert_eq!(
            parse_user_command("deadline 250"),
            Ok(UserCommand::Control(CartographerToAdmiralty::SetDeadLine {
                deadline: 250
            }))
        );
        assert_eq!(
            parse_user_command("expire 3"),
            Ok(UserCommand::Control(CartographerToAdmiralty::ExpireTurn {
                ship: ShipId(3)
            }))
        );
        assert_eq!(parse_user_command("ship 2"), Ok(UserCommand::InspectShip(ShipId(2))));
        assert!(parse_user_command("   ").is_err());
        assert!(parse_user_command("mode unknown").is_err());
        assert!(parse_user_command("deadline abc").is_err());
    }

    #[test]
    fn cartographer_receives_state_renders_and_forwards_commands_deterministically() {
        let (_adm_tx, adm_rx) = unbounded();
        let (ctrl_tx, ctrl_rx) = unbounded();
        let (_user_tx, user_rx) = unbounded();

        let mut carto = Cartographer::new(
            adm_rx,
            ctrl_tx,
            user_rx,
            CartographerConfig {
                auto_render: true,
                start_paused: true,
            },
        );

        let mut output = Vec::new();
        carto.send_control(CartographerToAdmiralty::Pause, &mut output);

        carto.handle_admiralty(
            AdmiraltyToCartographer::State {
                round: 1,
                state: sample_spectator_view(),
                events: vec![Event::Held { ship: ShipId(0) }],
                mode: TurnMode::Sequential,
            },
            &mut output,
        );

        assert!(carto.handle_user_command(&UserCommand::Control(CartographerToAdmiralty::Step), &mut output));
        assert!(carto.handle_user_command(&UserCommand::InspectShip(ShipId(0)), &mut output));
        assert!(!carto.handle_user_command(&UserCommand::Quit, &mut output));

        let rendered = String::from_utf8(output).expect("valid utf8");
        assert!(rendered.contains("Round:   1"));
        assert!(rendered.contains("Mode: Sequential"));
        assert!(rendered.contains("X!"));
        assert!(rendered.contains("S0"));
        assert!(rendered.contains("Ispezione Ship 0"));

        assert_eq!(ctrl_rx.recv(), Ok(CartographerToAdmiralty::Pause));
        assert_eq!(ctrl_rx.recv(), Ok(CartographerToAdmiralty::Step));
    }
}
