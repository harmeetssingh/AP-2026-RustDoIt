use common::clues::{Axis, Bound, Clue};
use common:geometry::{Cell, Direction, Terrain};
use common::shared::{IslandId, Round, ShipId};
use crossbeam_channel::{Receiver, Sender, select};
use log::{debug, info, warn};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::thread;




pub mod protocol{

    ///messaggi scambiati tra le navi
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub struct Delivered{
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
    pub struct ShipInfo{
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
    pub struct SpectatorView{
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
        pub island_clues: BTreeMap<IslandId, Clue>
        ///messaggi scambiati in un round
        pub mail: Vec<(ShipId, Delivered)>,
    }

    ///Eventi principali
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub enum Event{
        ///spostamento di una nave
        Moved{
            ///nave
            ship: ShipId,
            ///cella di partenza
            from: Cell,
            ///cella di arrivo
            to: Cell
        },
        ///urto ad uno scoglio
        HitRock{
            ///nave
            ship: ShipId,
            ///cella dello scoglio
            at: Cell,
            ///danno
            damage: u32,
        }
        ///attracco
        Moored{
            ///nave
            ship: ShipId,
            ///isola
            island: IslandId,
        }
        ///consegna indizio da un'isola
        ClueGranted{
            ///nave
            ship: ShipId,
            ///isola
            island: IslandId,
        }
        ///battaglia tra navi
        Bombarded{
            ///attaccante
            attacker: ShipId
            ///bersaglio
            target: ShipId,
            ///colpo a segno
            hit: bool,
            ///danno
            damage: u32,
        }
        ///nave affondata
        Sunk{
            ///nave
            ship: ShipId,
            ///eventuale colpo di grazia
            killer: Option<ShipId>,
        }
        ///creazione alleanza
        AllianceCreated{
            ///nave1
            a: ShipId,
            ///nave2
            b: ShipId,
        }
        ///rottura alleanza
        AllianceBroken{
            ///nave1
            a: ShipId,
            ///nave 2
            b: ShipId,
        }
        ///dichiarazione del tesoro
        Declared{
            ///nave
            ship: ShipId,
            ///cella
            at: Celll,
            ///corretto
            correct: bool
        }
        ///nessuna azione
        Held{
            ///nave
            ship: ShipId,
        }
    }

    ///modalita
    pub enum TurnMode{
        ///uno alla volta
        Sequential,
        ///tutti insieme
        Simultaneous,
    }

    pub enum CartographerToAdmiralty{
        ///pause dell'avanzamento automatico dei round
        Pause,
        ///ripresa
        Resume,
        ///avanza di un round
        Step,
        ///cambia modalità tra sequenziale e simultanea
        SetMode{
            ///modalità
            mode: TurnMode,
        }
        ///nuovo timeout
        SetDeadLine{
            ///deadline
            deadline: u32,
        }
        ///termina round forzata
        ExpireTurn{
            ///nave
            ship: ShipId,
        }
        ///stato completo
        Dump,
    }
}


///comandi utente
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UserCommand{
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
pub enum UserCommandError{
    ///riga vuota
    Empty,
    ///comando non riconosciuto
    UnknownCommand(String),
    ///parametro mancance
    MissingArgument(&'static str),
    ///errore di conversione
    InvalidArgument(&'static str),
}

impl std::fmt::Display for UserCommandError{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result{
        match self{
            Self::Empty => write!(f, "comando vuoto"),
            Self::UnknownCommand(cmd) => write!(f, "comando {cmd} sconosciuto. Digita Help per scoprire tutti i comandi che puoi usare")
            Self::MissingArgument(arg) => write!(f, "argomento mancante: {arg}"),
            Self::InvalidArgument(arg) => write!(f, "argomento {arg} non valido")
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
            Ok(UserCommand::Control(CartographerToAdmiralty::SetDeadline { deadline_ms }))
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