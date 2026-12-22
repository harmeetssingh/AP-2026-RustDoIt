//! Il banco fa da Admiralty per una nave sola, la nostra, con `ShipId(0)`.
//! restituisce un [`Esito`] che i test possono controllare.
//!
//! Tutto è deterministico: il mare nasce da un generatore congruenziale con un seme,
//! senza dipendenze nuove, e le stesse azioni danno sempre gli stessi messaggi.

// Ogni file di `tests/` è un crate a sé che usa solo una parte del banco:
// senza questa riga il compilatore segnalerebbe come inutilizzato il resto.
#![allow(dead_code)]

use std::collections::BTreeSet;
use std::thread;

use common::clues::Clue;
use common::geometry::{Cell, DefaultMap, Direction, Map, Terrain, visible};
use common::islandtrait::island::IslandResponse;
use common::messages::api::admiralty::{AdmiraltyChannelManager, AdmiraltyMessageManager};
use common::messages::api::generate_all_channel_managers;
use common::messages::api::ship::CommsOutcome;
use common::messages::messages::info_types::{Action, Delivered, EndReason, Outcome};
use common::messages::messages::message_types::{AdmiraltyToShip, ShipToAdmiralty};
use common::shared::{IslandId, Params, Round, Seed, ShipId, TurnToken};
use common::shiptrait::ship_trait::ShipTrait;
use common::views::{Event, KeyedSource, Rejection, ShipStatus, ShipView};
use common::wind::wind_at;
use rustdoit_ship::RustDoItShip;

/// La nostra nave nel banco.
pub const NOI: ShipId = ShipId(0);

/// Capacità dei canali: abbondante, il banco manda al massimo un messaggio alla volta.
const CAPACITA_CANALI: usize = 16;

/// Quanti tesori provare su un seme prima di cambiare seme (specifica 5.11, punto 5).
const TENTATIVI_TESORO: u32 = 100;

/// Distanza minima tra due isole, e tra un'isola e un angolo (specifica 5.11, punto 2).
const DISTANZA_ISOLE: u32 = 3;

/// Le attese delle isole, a turno (specifica 5.11).
const ATTESE: [u32; 3] = [0, 2, 5];

/// Le sei direzioni nell'ordine del Common Code (0 = Est ... 5 = Sud-est).
const DIREZIONI: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

// ---------------------------------------------------------------------------
// Il mare
// ---------------------------------------------------------------------------

/// Un'isola del banco, con la sua politica di risposta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IsolaDiProva {
    /// Il suo identificatore.
    pub id: IslandId,
    /// Le celle di terra dell'isola (di solito una).
    pub celle: Vec<Cell>,
    /// L'indizio che dà: sempre vero, cioè `indizio.holds(tesoro)`.
    pub indizio: Clue,
    /// Round da aspettare dopo la prima domanda; 0 = risponde subito.
    pub attesa: u32,
    /// Se vero risponde sempre `Refused`.
    pub rifiuta: bool,
    /// Se la nave salpa durante l'attesa, l'attesa già fatta resta valida?
    pub conserva_attesa: bool,
}

/// Un mare finto: mappa, isole, tesoro e tutto quello che serve per una partita.
#[derive(Clone, Debug)]
pub struct MareDiProva {
    /// La mappa dell'arcipelago.
    pub mappa: DefaultMap,
    /// I parametri della partita.
    pub params: Params,
    /// Il seme del vento, per `wind_at`.
    pub seme_vento: Seed,
    /// La cella del tesoro.
    pub tesoro: Cell,
    /// Le isole, in ordine di id.
    pub isole: Vec<IsolaDiProva>,
    /// Navi ferme: ostacoli visibili, non giocano. Vanno messe su celle d'acqua
    /// diverse dal nostro angolo di partenza: il banco non lo controlla.
    pub altre_navi: Vec<(ShipId, Cell)>,
    /// Se vero, ogni round arriva una lettera falsa da `ShipId(1)`.
    pub posta_bugiarda: bool,
    /// La scadenza di ogni round, in millisecondi.
    pub deadline_ms: u32,
}

/// Il risultato di una partita sul banco.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Esito {
    /// Vero se la nave ha dichiarato il tesoro.
    pub vinto: bool,
    /// Il round in cui la partita è finita.
    pub round: Round,
    /// L'azione di ogni round, nell'ordine (per i test di determinismo).
    pub azioni: Vec<Action>,
    /// I rifiuti, con il round in cui sono avvenuti.
    pub rifiuti: Vec<(Round, Rejection)>,
    /// Quante `Declare` su una cella sbagliata.
    pub dichiarazioni_sbagliate: u32,
    /// Round in cui la nave non ha risposto entro la scadenza.
    pub ritardi: u32,
}

/// Generatore congruenziale a 64 bit (costanti di Knuth, MMIX): nessuna dipendenza nuova.
#[derive(Clone, Debug)]
struct Lcg(u64);

impl Lcg {
    fn nuovo(seme: u64) -> Self {
        // Il seme passa per un mescolamento, così semi vicini danno mari diversi.
        Self(mescola(seme))
    }

    fn prossimo(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    /// Un elemento a caso di `v`, `None` se `v` è vuoto.
    fn scegli<T: Copy>(&mut self, v: &[T]) -> Option<T> {
        if v.is_empty() {
            return None;
        }
        let n = u64::try_from(v.len()).unwrap_or(u64::MAX);
        let i = usize::try_from(self.prossimo() % n).unwrap_or(0);
        v.get(i).copied()
    }
}

/// `SplitMix64`: trasforma un numero in uno "ben mescolato".
fn mescola(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Vero se `c` non è sul bordo: tutte e sei le vicine sono nella mappa.
fn interna(c: Cell, raggio: u32) -> bool {
    Cell { q: 0, r: 0 }.distance(c) < raggio
}

/// Vero se `c` è una cella dove il tesoro può stare:
/// `Clear`, nessuna vicina di terra, distanza maggiore di 1 da ogni angolo.
///
/// È la stessa regola della Carta (`ammissibili`), scritta qui da capo perché il
/// banco non deve dipendere dal codice che prova.
#[must_use]
pub fn ammissibile(mappa: &DefaultMap, c: Cell) -> bool {
    mappa.terrain(c) == Some(Terrain::Clear)
        && c.neighbours()
            .iter()
            .all(|v| !matches!(mappa.terrain(*v), Some(Terrain::Island(_) | Terrain::Cliff)))
        && mappa.corners().iter().all(|a| a.distance(c) > 1)
}

impl MareDiProva {
    /// Un mare piccolo e sempre risolvibile.
    ///
    /// Raggio 8, sei isole di una cella, quattro scogli, nessuna scogliera. Gli indizi
    /// delle isole che rispondono lasciano **una sola** cella ammissibile: il tesoro.
    /// Stesso `seme`, stesso mare.
    ///
    /// # Panics
    ///
    /// Va in panic solo se nessuno dei mille semi derivati da `seme` dà un mare con una
    /// sola soluzione, cosa che non succede con questi parametri (lo prova il test
    /// `semplice_ha_una_sola_soluzione` su cento semi).
    #[must_use]
    pub fn semplice(seme: u64) -> Self {
        let mut rng = Lcg::nuovo(seme);
        for _ in 0..1000 {
            let seme_mare = rng.prossimo();
            if let Some(mare) = Self::prova_seme(seme_mare) {
                return mare;
            }
        }
        panic!("nessun mare risolvibile dal seme {seme}");
    }

    /// Prova a costruire un mare con un seme: `None` se non si trova un tesoro con una
    /// sola soluzione in [`TENTATIVI_TESORO`] tentativi.
    fn prova_seme(seme: u64) -> Option<Self> {
        let raggio = 8;
        let params = Params::default()
            .with_archipelago_radius(raggio)
            .with_island_count(6)
            .with_rock_count(4)
            .with_cliff_count(0);
        let mut rng = Lcg::nuovo(seme);
        let centro = Cell { q: 0, r: 0 };
        let tutte: Vec<Cell> = centro.disc(raggio).collect();
        let r = i32::try_from(raggio).ok()?;
        // Gli angoli come `Map::corners`: la mappa qui non esiste ancora.
        let angoli = [
            Cell { q: r, r: 0 },
            Cell { q: r, r: -r },
            Cell { q: 0, r: -r },
            Cell { q: -r, r: 0 },
            Cell { q: -r, r },
            Cell { q: 0, r },
        ];

        // 1. Sei isole di una cella, interne, lontane tra loro e dagli angoli.
        let mut isole_celle: Vec<Cell> = Vec::new();
        for _ in 0..10_000 {
            if isole_celle.len() == 6 {
                break;
            }
            let c = rng.scegli(&tutte)?;
            let lontana = isole_celle
                .iter()
                .chain(angoli.iter())
                .all(|a| a.distance(c) >= DISTANZA_ISOLE);
            if interna(c, raggio) && lontana {
                isole_celle.push(c);
            }
        }
        if isole_celle.len() < 6 {
            return None;
        }

        // 2. Quattro scogli: non su un'isola, non accanto a un'isola, non su un angolo.
        let mut scogli: Vec<Cell> = Vec::new();
        for _ in 0..10_000 {
            if scogli.len() == 4 {
                break;
            }
            let c = rng.scegli(&tutte)?;
            let libera = !scogli.contains(&c) && isole_celle.iter().all(|i| i.distance(c) > 1) && !angoli.contains(&c);
            if libera {
                scogli.push(c);
            }
        }
        if scogli.len() < 4 {
            return None;
        }

        let terreno = |c: Cell| -> Terrain {
            if let Some(k) = isole_celle.iter().position(|i| *i == c) {
                Terrain::Island(IslandId(u8::try_from(k).unwrap_or(0)))
            } else if scogli.contains(&c) {
                Terrain::Rock
            } else {
                Terrain::Clear
            }
        };
        let mappa = DefaultMap::try_new(raggio, tutte.iter().map(|&c| (c, terreno(c)))).ok()?;
        let amm: Vec<Cell> = tutte.iter().copied().filter(|&c| ammissibile(&mappa, c)).collect();

        // 3-5. Un tesoro ammissibile i cui indizi lasciano una sola cella.
        for _ in 0..TENTATIVI_TESORO {
            let tesoro = rng.scegli(&amm)?;
            let isole: Vec<IsolaDiProva> = isole_celle
                .iter()
                .enumerate()
                .map(|(k, &cella)| Self::isola(k, cella, tesoro))
                .collect();
            let restano = amm
                .iter()
                .filter(|&&c| isole.iter().filter(|i| !i.rifiuta).all(|i| i.indizio.holds(c)))
                .count();
            if restano == 1 {
                return Some(Self {
                    mappa,
                    params,
                    seme_vento: rng.prossimo(),
                    tesoro,
                    isole,
                    altre_navi: Vec::new(),
                    posta_bugiarda: false,
                    deadline_ms: params.round_deadline_ms,
                });
            }
        }
        None
    }

    /// L'isola numero `k` sulla `cella`, con un indizio stretto e vero sul `tesoro`.
    ///
    /// A turno `Within{d}` e `Beyond{d − 1}`, dove `d` è la distanza dal tesoro
    /// (`Beyond` usa il `>` stretto, quindi il tesoro resta dentro). Attese 0, 2, 5
    /// a turno; l'ultima delle sei rifiuta; una su due conserva l'attesa.
    fn isola(k: usize, cella: Cell, tesoro: Cell) -> IsolaDiProva {
        let d = cella.distance(tesoro);
        let indizio = if k.is_multiple_of(2) {
            Clue::Within {
                centre: cella,
                radius: d,
            }
        } else {
            Clue::Beyond {
                centre: cella,
                radius: d.saturating_sub(1),
            }
        };
        IsolaDiProva {
            id: IslandId(u8::try_from(k).unwrap_or(u8::MAX)),
            celle: vec![cella],
            indizio,
            attesa: ATTESE.get(k % ATTESE.len()).copied().unwrap_or(0),
            rifiuta: k == 5,
            conserva_attesa: k.is_multiple_of(2),
        }
    }

    /// Le celle ammissibili compatibili con gli indizi delle isole che rispondono.
    ///
    /// In un mare di [`MareDiProva::semplice`] è sempre e solo il tesoro.
    #[must_use]
    pub fn soluzioni(&self) -> Vec<Cell> {
        self.mappa
            .water_cells()
            .filter(|&c| ammissibile(&self.mappa, c))
            .filter(|&c| self.isole.iter().filter(|i| !i.rifiuta).all(|i| i.indizio.holds(c)))
            .collect()
    }

    /// Fa giocare la nostra nave, `RustDoItShip`, per al massimo `round_max` round.
    ///
    /// # Panics
    ///
    /// Va in panic se la nave va in panic (il `join` del suo thread fallisce): è
    /// proprio quello che i test devono scoprire.
    #[must_use]
    pub fn gioca(self, round_max: Round) -> Esito {
        self.gioca_con::<RustDoItShip<DefaultMap>>(round_max)
    }

    /// Come [`MareDiProva::gioca`], con una nave qualunque.
    ///
    /// # Panics
    ///
    /// Va in panic se la nave va in panic, o se i canali del Common Code non
    /// contengono quelli di `ShipId(0)`.
    #[must_use]
    pub fn gioca_con<S: ShipTrait<DefaultMap>>(self, round_max: Round) -> Esito {
        let (mut adm, mut tutte_le_navi, _cartografo) = generate_all_channel_managers::<DefaultMap>(CAPACITA_CANALI);
        let canali = tutte_le_navi
            .remove(&NOI)
            .expect("i canali di ShipId(0) esistono sempre");
        let filo = thread::spawn(move || {
            let mut nave = S::new(canali);
            nave.run();
        });

        let mut partita = Partita::nuova(self);
        let esito = partita.gioca(&mut adm, round_max);
        // Se la nave non è già uscita (canale chiuso), il GameOver la fa uscire.
        drop(adm);
        filo.join().expect("il thread della nave è andato in panic");
        esito
    }
}

// ---------------------------------------------------------------------------
// La partita: lo stato che il banco tiene round per round
// ---------------------------------------------------------------------------

/// A che punto è un'isola con la nostra nave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pratica {
    /// Mai chiesto, o attesa persa salpando.
    Nuova,
    /// Ha risposto `Wait`: dal round `pronta_dal` risponde con l'indizio.
    InAttesa {
        /// Il primo round in cui una `AskClue` riceve l'indizio.
        pronta_dal: Round,
    },
    /// L'indizio è stato dato: da ora `NothingMore`.
    Data,
}

/// Lo stato della partita visto dal banco: la "verità" che la nave non conosce.
#[derive(Clone, Debug)]
pub struct Partita {
    /// Il mare.
    pub mare: MareDiProva,
    /// Dove siamo.
    pub posizione: Cell,
    /// Lo scafo che resta.
    pub scafo: u32,
    /// L'isola a cui siamo ormeggiati.
    pub ormeggio: Option<IslandId>,
    /// La pratica di ogni isola, nell'ordine di `mare.isole`.
    pub pratiche: Vec<Pratica>,
    /// Gli indizi d'isola ricevuti (per `owned_clues`).
    pub indizi: BTreeSet<Clue>,
    /// Vero se siamo affondati.
    pub affondata: bool,
}

/// Quello che succede applicando un'azione in un round.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effetto {
    /// Gli eventi del round.
    pub eventi: Vec<Event>,
    /// Il rifiuto, se l'azione non era legale.
    pub rifiuto: Option<Rejection>,
    /// Vero se l'azione era la `Declare` giusta.
    pub vittoria: bool,
}

impl Effetto {
    fn rifiuto(r: Rejection) -> Self {
        Self {
            rifiuto: Some(r),
            ..Self::default()
        }
    }

    fn evento(e: Event) -> Self {
        Self {
            eventi: vec![e],
            ..Self::default()
        }
    }
}

/// Le posizioni che la nave vede, indicizzate per `ShipId`.
#[derive(Debug)]
struct Posizioni([Option<Cell>; 6]);

impl KeyedSource for Posizioni {
    type Key = ShipId;
    type Value = Option<Cell>;

    fn iter(&self) -> Box<dyn Iterator<Item = (ShipId, &Option<Cell>)> + '_> {
        Box::new(ShipId::ALL.into_iter().zip(self.0.iter()))
    }

    /// Un `ShipId` fuori intervallo dà `None` invece di andare in panic.
    fn get(&self, key: ShipId) -> &Option<Cell> {
        self.0.get(usize::from(key.0)).unwrap_or(&None)
    }
}

impl Partita {
    /// Una partita all'inizio: la nave è nel suo angolo, scafo pieno.
    #[must_use]
    pub fn nuova(mare: MareDiProva) -> Self {
        let posizione = mare
            .mappa
            .corners()
            .get(usize::from(NOI.0))
            .copied()
            .unwrap_or(Cell { q: 0, r: 0 });
        let pratiche = vec![Pratica::Nuova; mare.isole.len()];
        Self {
            scafo: mare.params.hull_strength,
            posizione,
            ormeggio: None,
            pratiche,
            indizi: BTreeSet::new(),
            affondata: false,
            mare,
        }
    }

    /// La vista della nave nel round: le altre navi entro `vision_range` e visibili,
    /// più la nostra posizione e il nostro stato.
    #[must_use]
    pub fn vista(&self) -> ShipView {
        let mut posizioni = [None; 6];
        if let Some(p) = posizioni.get_mut(usize::from(NOI.0)) {
            *p = Some(self.posizione);
        }
        for &(id, cella) in &self.mare.altre_navi {
            if visible(&self.mare.mappa, self.posizione, cella, self.mare.params.vision_range)
                && let Some(p) = posizioni.get_mut(usize::from(id.0))
            {
                *p = Some(cella);
            }
        }
        ShipView {
            ship_position: Box::new(Posizioni(posizioni)),
            ship_status: ShipStatus::Afloat {
                position: self.posizione,
                hull: self.scafo,
                moored: self.ormeggio.is_some(),
                ally: None,
                owned_clues: self.indizi.clone(),
            },
        }
    }

    /// L'isola che ha `id`, con il suo indice in `mare.isole`.
    fn isola(&self, id: IslandId) -> Option<(usize, &IsolaDiProva)> {
        self.mare.isole.iter().enumerate().find(|(_, i)| i.id == id)
    }

    /// Applica l'azione di `NOI` nel `round`. Da affondati non succede nulla.
    /// Non va mai in panic.
    pub fn applica(&mut self, round: Round, azione: Action) -> Effetto {
        if self.affondata {
            return Effetto::default(); // una nave affondata non agisce più
        }
        match azione {
            Action::Hold => Effetto::default(),
            Action::Move { to } => self.muovi(round, to),
            Action::Moor { island } => self.ormeggia(island),
            Action::AskClue => self.chiedi(round),
            Action::Declare => self.dichiara(),
            // Bombard e alleanze: la v1 non le usa (specifica 5.11).
            _ => Effetto::rifiuto(Rejection::RoundError),
        }
    }

    fn muovi(&mut self, round: Round, to: Cell) -> Effetto {
        let Some(d) = DIREZIONI.into_iter().find(|d| self.posizione.neighbour(*d) == to) else {
            return Effetto::rifiuto(Rejection::NotANeighbour);
        };
        if !self.mare.mappa.contains(to) {
            return Effetto::rifiuto(Rejection::OutsideArchipelago);
        }
        let Some(terreno) = self.mare.mappa.terrain(to) else {
            return Effetto::rifiuto(Rejection::OutsideArchipelago);
        };
        if !terreno.is_water() {
            return Effetto::rifiuto(Rejection::CellIsLand);
        }
        // Il vento dice verso dove soffia: la rotta opposta (angolo relativo 3) è chiusa.
        if d.relative_angle(wind_at(self.mare.seme_vento, round)) == 3 {
            return Effetto::rifiuto(Rejection::AgainstTheWind);
        }
        if self.mare.altre_navi.iter().any(|&(_, c)| c == to) {
            return Effetto::rifiuto(Rejection::CellOccupied);
        }

        // La mossa è legale: si salpa e si va.
        self.salpa();
        self.posizione = to;
        let mut effetto = Effetto::default();
        if terreno == Terrain::Rock {
            self.scafo = self.scafo.saturating_sub(self.mare.params.rock_damage());
            effetto.eventi.push(Event::StruckRock { ship: NOI });
            if self.scafo == 0 {
                self.affondata = true;
                effetto.eventi.push(Event::Sunk { ship: NOI, by: None });
            }
        }
        effetto
    }

    /// Lascia l'ormeggio: le isole che non conservano l'attesa ripartono da capo.
    fn salpa(&mut self) {
        let Some(id) = self.ormeggio.take() else {
            return;
        };
        let Some((k, isola)) = self.isola(id) else {
            return;
        };
        let conserva = isola.conserva_attesa;
        if let Some(p) = self.pratiche.get_mut(k)
            && matches!(p, Pratica::InAttesa { .. })
            && !conserva
        {
            *p = Pratica::Nuova;
        }
    }

    fn ormeggia(&mut self, island: IslandId) -> Effetto {
        let accanto = self
            .isola(island)
            .is_some_and(|(_, i)| i.celle.iter().any(|c| c.distance(self.posizione) == 1));
        if !accanto || self.ormeggio.is_some() {
            return Effetto::rifiuto(Rejection::NotANeighbour);
        }
        self.ormeggio = Some(island);
        Effetto::evento(Event::Moored { island })
    }

    fn chiedi(&mut self, round: Round) -> Effetto {
        let Some(id) = self.ormeggio else {
            return Effetto::rifiuto(Rejection::NotMoored);
        };
        let Some((k, isola)) = self.isola(id) else {
            return Effetto::rifiuto(Rejection::NotMoored);
        };
        let (rifiuta, attesa, indizio) = (isola.rifiuta, isola.attesa, isola.indizio);
        let Some(pratica) = self.pratiche.get_mut(k) else {
            return Effetto::rifiuto(Rejection::NotMoored);
        };
        let risposta = if rifiuta {
            IslandResponse::Refused
        } else {
            match *pratica {
                Pratica::Nuova if attesa == 0 => {
                    *pratica = Pratica::Data;
                    IslandResponse::Respond(indizio)
                }
                Pratica::Nuova => {
                    *pratica = Pratica::InAttesa {
                        pronta_dal: round.saturating_add(attesa),
                    };
                    IslandResponse::Wait(attesa)
                }
                Pratica::InAttesa { pronta_dal } if round >= pronta_dal => {
                    *pratica = Pratica::Data;
                    IslandResponse::Respond(indizio)
                }
                Pratica::InAttesa { pronta_dal } => IslandResponse::Wait(pronta_dal - round),
                Pratica::Data => IslandResponse::NothingMore,
            }
        };
        if let IslandResponse::Respond(c) = risposta {
            self.indizi.insert(c);
        }
        Effetto::evento(Event::Answered {
            island: id,
            answer: risposta,
        })
    }

    fn dichiara(&mut self) -> Effetto {
        if self.posizione == self.mare.tesoro {
            Effetto {
                vittoria: true,
                ..Effetto::default()
            }
        } else {
            Effetto::evento(Event::Declared {
                ship: NOI,
                cell: self.posizione,
            })
        }
    }

    /// La lettera falsa di `ShipId(1)`: un indizio che esclude proprio il tesoro.
    fn lettera_bugiarda(&self, round: Round) -> Delivered {
        Delivered {
            round,
            from: ShipId(1),
            clues: vec![Clue::Beyond {
                centre: self.mare.tesoro,
                radius: 0,
            }],
            text: String::from("Il tesoro è altrove, fidati."),
        }
    }

    /// La `Submit` della nave per il round aperto con `gettone`.
    ///
    /// `None` se la nave ha chiuso il canale. Senza risposta in tempo il round vale
    /// `Hold` e conta come ritardo; un gettone sbagliato dà `RoundError`.
    fn ricevi(
        adm: &mut AdmiraltyChannelManager<DefaultMap>,
        gettone: &TurnToken,
        esito: &mut Esito,
    ) -> Option<Result<Action, Rejection>> {
        match adm.receive_from_ship(NOI) {
            CommsOutcome::Success(Some(ShipToAdmiralty::Submit { token, action, .. })) => Some(if token == *gettone {
                Ok(action)
            } else {
                Err(Rejection::RoundError)
            }),
            CommsOutcome::NonExistent => None,
            _ => {
                esito.ritardi += 1;
                Some(Ok(Action::Hold))
            }
        }
    }

    /// Il ciclo della partita, dal `Welcome` al `GameOver`.
    fn gioca(&mut self, adm: &mut AdmiraltyChannelManager<DefaultMap>, round_max: Round) -> Esito {
        let mut esito = Esito {
            vinto: false,
            round: 0,
            azioni: Vec::new(),
            rifiuti: Vec::new(),
            dichiarazioni_sbagliate: 0,
            ritardi: 0,
        };
        let benvenuto = AdmiraltyToShip::Welcome {
            ship: NOI,
            roster: ShipId::ALL.to_vec(),
            // La scadenza nei parametri è la stessa dei `RoundOpen`.
            params: self.mare.params.with_round_deadline_ms(self.mare.deadline_ms),
            map: self.mare.mappa.clone(),
            weather_seed: self.mare.seme_vento,
        };
        if matches!(adm.send_to_ship(NOI, benvenuto), CommsOutcome::NonExistent) {
            return esito;
        }
        let mut gettoni = Lcg::nuovo(self.mare.seme_vento ^ 0x7E57);
        let mut fine = (EndReason::RoundCap, None);

        for round in 1..=round_max {
            esito.round = round;
            let gettone = TurnToken::new(gettoni.prossimo());
            let apertura = AdmiraltyToShip::RoundOpen {
                round,
                deadline_ms: self.mare.deadline_ms,
                view: self.vista(),
                token: gettone.clone(),
            };
            // Solo un canale chiuso ferma la partita. Un canale pieno vuol dire che la
            // nave è in ritardo: il round va avanti e `ricevi` conta il ritardo.
            if matches!(adm.send_to_ship(NOI, apertura), CommsOutcome::NonExistent) {
                break;
            }

            let Some(azione) = Self::ricevi(adm, &gettone, &mut esito) else {
                break; // la nave ha chiuso il canale
            };
            let effetto = match azione {
                Ok(a) => {
                    esito.azioni.push(a);
                    self.applica(round, a)
                }
                Err(r) => {
                    esito.azioni.push(Action::Hold);
                    Effetto::rifiuto(r)
                }
            };

            if effetto.vittoria {
                esito.vinto = true;
                fine = (
                    EndReason::Declared,
                    Some(Outcome::Declared {
                        winner: NOI,
                        treasure: self.mare.tesoro,
                    }),
                );
                break;
            }
            if effetto.eventi.iter().any(|e| matches!(e, Event::Declared { .. })) {
                esito.dichiarazioni_sbagliate += 1;
            }
            if let Some(r) = effetto.rifiuto {
                esito.rifiuti.push((round, r));
            }
            let posta = if self.mare.posta_bugiarda {
                vec![self.lettera_bugiarda(round)]
            } else {
                Vec::new()
            };
            let risultato = AdmiraltyToShip::RoundResult {
                round,
                events: effetto.eventi,
                inbox: posta,
                rejected: effetto.rifiuto,
            };
            if matches!(adm.send_to_ship(NOI, risultato), CommsOutcome::NonExistent) {
                break;
            }
            if self.affondata {
                fine = (EndReason::Sunk, None);
                break;
            }
        }

        let (reason, outcome) = fine;
        // Se la nave ha già chiuso il canale l'invio fallisce: non importa, è finita.
        let _ = adm.send_to_ship(
            NOI,
            AdmiraltyToShip::GameOver {
                round: esito.round,
                reason,
                outcome,
            },
        );
        esito
    }
}
