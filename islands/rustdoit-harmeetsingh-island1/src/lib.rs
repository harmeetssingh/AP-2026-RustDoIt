//! Implementazione isola 1
#![forbid(unsafe_code)]
#![warn(clippy::pedantic)]

use std::collections::{BTreeMap, BTreeSet};

///Cella
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cell {
    ///coordinata q
    pub q: i32,
    ///coordinata r
    pub r: i32,
    ///coordinata s
    pub s: i32,
}

impl Cell {
    ///Creazione di una nuova cella
    #[must_use]
    pub fn new(q: i32, r: i32, s: i32) -> Self {
        Cell { q, r, s }
    }

    ///Creazione delle celle vicine. Ordine di ritorno: alto dx, dx, basso dx, basso sx, sx, alto sx
    #[must_use]
    pub fn neighbors(self) -> [Self; 6] {
        [
            Self::new(self.q + 1, self.r - 1, self.s),
            Self::new(self.q + 1, self.r, self.s - 1),
            Self::new(self.q, self.r + 1, self.s - 1),
            Self::new(self.q - 1, self.r + 1, self.s),
            Self::new(self.q - 1, self.r, self.s + 1),
            Self::new(self.q, self.r - 1, self.s + 1),
        ]
    }

    ///Calcolo distanza tra 2 celle
    #[must_use]
    pub fn distance(self, other: Self) -> u32 {
        let dq = self.q.abs_diff(other.q);
        let dr = self.r.abs_diff(other.r);
        let ds = self.s.abs_diff(other.s);

        //Formula generata dall'IA. prompt "come si calcola la distanza esagonale"
        (dq + dr + ds) / 2
    }
}

///Assi della griglia
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    ///Asse Q
    Q,
    ///Asse R
    R,
    ///Asse S
    S,
}

//Generato dall'AI. Prompt "come gestisto l'indizio halfplane  nel senso come faccio a dire che deve tagliare in una determinato piano"
///Direzione e soglia numerica
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HalfPlaneBound {
    /// La coordinata sull'asse deve essere >= bound
    AtLeast(i32),
    /// La coordinata sull'asse deve essere <= bound
    AtMost(i32),
}

///Indizi dell'isola
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clue {
    ///entro il raggio
    Within {
        ///centro
        center: Cell,
        ///raggio
        radius: u32,
    },
    ///dopo il raggio
    Beyond {
        ///centro
        center: Cell,
        ///reggio
        radius: u32,
    },
    ///in quale semipiano
    HalfPlane {
        ///asse
        axis: Axis,
        ///soglia e direzione
        bound: HalfPlaneBound,
    },
    ///più vicino a first che second
    Nearer {
        ///primo riferimento
        first: Cell,
        ///secondo riferimento
        second: Cell,
    },
}

impl Clue {
    ///verifica se una cella rispetta l'indizio
    #[must_use]
    pub fn holds(&self, cell: Cell) -> bool {
        match *self {
            //La cella deve essere entro il raggio
            Self::Within { center, radius } => cell.distance(center) <= radius,
            //La cella deve trovarsi dopo il raggio
            Self::Beyond { center, radius } => cell.distance(center) > radius,
            //La cella si deve trovare nel semipiano corretto
            Self::HalfPlane { axis, bound } => {
                let cords = match axis {
                    Axis::Q => cell.q,
                    Axis::R => cell.r,
                    Axis::S => cell.s,
                };
                match bound {
                    HalfPlaneBound::AtLeast(x) => cords >= x,
                    HalfPlaneBound::AtMost(x) => cords <= x,
                }
            }
            //La cella si deve trovare piùù vicino a first che second
            Self::Nearer { first, second } => cell.distance(first) < cell.distance(second),
        }
    }

    //Funzione generata dall'AI. Prompt: "Non capisco come indebolire l'indizio, creami la funzione e spiegamela"
    //saturing_add() -> addizione senza mai andare in overflow. Se supero il valore massimo di quel tipo di dato invece di andare
    //in errore si ferma al valore massimo
    ///indebolimento indizio
    #[must_use]
    pub fn weaken(&self, step: u32, sea_cells: &[Cell]) -> Option<Self> {
        //Non indebolisco l'indizio
        if step == 0 {
            return Some(*self);
        }

        match *self {
            //Aumento il raggio di step passi
            Self::Within { center, radius } => Some(Self::Within {
                center,
                radius: radius.saturating_add(step),
            }),
            //Riduco il raggio di step passi
            Self::Beyond { center, radius } => Some(Self::Beyond {
                center,
                radius: radius.saturating_sub(step),
            }),
            //Aumento il piano di step passi
            Self::HalfPlane { axis, bound } => {
                //converto delta in i32 fino a MAX in modo di non far crashare il programma
                let delta = i32::try_from(step).unwrap_or(i32::MAX);
                let new_bound = match bound {
                    //Aumento di delta
                    HalfPlaneBound::AtLeast(x) => HalfPlaneBound::AtLeast(x.saturating_sub(delta)),
                    //Diminuisco di delta
                    HalfPlaneBound::AtMost(x) => HalfPlaneBound::AtMost(x.saturating_add(delta)),
                };
                Some(Self::HalfPlane { axis, bound: new_bound })
            }
            //Allontano la seconda casella dalla prima di step passi
            Self::Nearer { first, second } => {
                let current_dist = first.distance(second);
                let mut candidate_second = second;

                for _ in 0..step {
                    //Vicino che massimizza la distanza
                    let best_next = candidate_second
                        .neighbors()
                        .into_iter()
                        .max_by_key(|&n| first.distance(n));
                    //Se effettivamente la distanza aumenta con next allora mi salvo questo come nuovo secondo candidato
                    if let Some(next) = best_next
                        && first.distance(next) > first.distance(candidate_second)
                    {
                        candidate_second = next;
                    }
                }
                //L'indizio non si è indebolito
                if first.distance(candidate_second) <= current_dist {
                    return None;
                }

                let weakened = Self::Nearer {
                    first,
                    second: candidate_second,
                };
                //Controllo che l'indizio non menta. Se ogni cella c prima era valida allora lo deve essere anche dopo. Se cosi non è
                //allora il nuovo indizio non va bene
                let is_valid_superset = sea_cells.iter().all(|&c| !self.holds(c) || weakened.holds(c)); //|&c| permette di copiare direttamente &Cell in c

                if is_valid_superset { Some(weakened) } else { None }
            }
        }
    }
}

//----------------------------------------2-------------------------------------
///Errore restituito in caso di ormeggio rifiutato
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoorRejection {
    ///Nessun ormeggio disponibile
    BerthsFull,
    ///La nave è già ormeggiata
    AlreadyMooredHere,
    ///Ha gia ottenuto l'indizio massimo
    AlreadyCompleted,
}

///Identificatore nave
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ShipId(pub u8);

///Registro dei visitatori dell'isola
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisitorLog {
    ///ID barca
    pub ship: ShipId,
    ///round di arrivo
    pub moored_at_round: u32,
    ///round di allontanamento
    pub left_at_round: Option<u32>,
}

///Risposta ad un `AskClue` della nave
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IslandResponse {
    ///Turni che la nave deve ancora attendere
    Wait {
        ///turni rimanenti
        remaining: u32,
    },
    ///Consegna dell'indizio
    Clue {
        ///indizio
        clue: Clue,
        ///history dei rivali
        rivals: Vec<VisitorLog>,
    },
    ///L'isola non può offrire nulla alla nave
    Nothing,
}

///Servizi ulteriori dell'isola
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    ///Riparazione nave
    RepairHull {
        ///nave
        ship: ShipId,
        ///totale
        amount: u32,
    },
}

///Trait Isola
pub trait Island {
    ///Nome dell'isola
    fn name(&self) -> &'static str;
    ///Numero di ormeggi
    fn max_berths(&self) -> usize;
    ///Indica se una nave può ormeggiare
    fn can_moore(&self, ship: ShipId) -> bool;
    ///Ormeggia la nave oppure ritorna un errore
    /// # Errors
    fn on_moore(&mut self, ship: ShipId, round: u32) -> Result<(), MoorRejection>;
    ///Partenza di una nave
    fn on_leave(&mut self, ship: ShipId, round: u32);
    ///Turni rimanenti per riceve un indizio
    fn remaining_wait(&self, ship: ShipId) -> Option<u32>;
    ///Avanza di un round e restituisce gli effetti dei servizi
    fn on_round_tick(&mut self, round: u32) -> Vec<Service>;
    ///Gestisce la richiesta di indizio da una nave
    fn ask_clue(&mut self, ship: ShipId, round: u32, sea_cells: &[Cell]) -> IslandResponse;
}

//Registro tra singola nave e isola
#[derive(Debug, Clone, PartialEq, Eq)]
enum Record {
    //Round di arrivo
    Moored { round: u32 },
    //Richiesta di indizio e risultato
    AskedClue { round: u32, outcome: String },
    //Round di allontanamento e se è partita in anticipo
    Left { round: u32, early: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ShipHistory {
    //numero totale di visite
    visits: u32,
    //quante volte è partita in anticipo
    early_departures: u32,
    //quanti round deve aspettare
    current_wait: u32,
    //la nave è attualmente ormeggiata?
    current_moored: Option<u32>,
    //ha gia ricevuto un indizio indebolito
    received_weak: bool,
    //ha gia ricevuto l'indizio completo
    received_full: bool,
    //tutte le iterazioni
    events: Vec<Record>,
}

//IDEA GENERATA DALL'IA
/* 2 posti barca:
- Alla prima visita vende a basso prezzo (2 turni) una versione indebolita dell'indizio(se indebolibile; altrimenti chiede subito il prezzo pieno di 5 turni)
- Alla seconda visita vende l'indizio a piena potenza (5 turni) + il registro dei rivali
- Penalizza di +2 turni chi in precedenza ha abbandonato l'ormeggio prima della risposta
- Rifiuta l'ormeggio a chi ha già ottenuto l'indizio completo (`NothingMore`)*/
///Isola
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Isola1 {
    clue: Clue,
    max_berths: usize,
    weak_wait: u32,
    full_wait: u32,
    weaken: u32,
    moored: BTreeSet<ShipId>,
    history: BTreeMap<ShipId, ShipHistory>,
    visitor: Vec<VisitorLog>,
}

impl Isola1 {
    ///Creazione della nuova isola
    #[must_use]
    pub fn new(clue: Clue) -> Self {
        Self {
            clue,
            max_berths: 2,
            weak_wait: 2,
            full_wait: 5,
            weaken: 4,
            moored: BTreeSet::new(),
            history: BTreeMap::new(),
            visitor: Vec::new(),
        }
    }

    fn required_wait_for(&self, h: &ShipHistory) -> u32 {
        let desertion_penalty = h.early_departures.min(2).saturating_mul(2);
        let base = if h.received_weak {
            self.full_wait
        } else {
            self.weak_wait
        };
        base.saturating_add(desertion_penalty)
    }
}

impl Island for Isola1 {
    fn name(&self) -> &'static str {
        "Isola1"
    }

    fn max_berths(&self) -> usize {
        self.max_berths
    }

    fn can_moore(&self, ship: ShipId) -> bool {
        if self.moored.contains(&ship) || self.moored.len() >= self.max_berths {
            return false;
        }

        match self.history.get(&ship) {
            Some(h) => !h.received_full,
            None => true,
        }
    }

    fn on_moore(&mut self, ship: ShipId, round: u32) -> Result<(), MoorRejection> {
        if self.moored.contains(&ship) {
            return Err(MoorRejection::AlreadyMooredHere);
        }
        if let Some(h) = self.history.get(&ship)
            && h.received_full
        {
            return Err(MoorRejection::AlreadyCompleted);
        }
        if self.moored.len() >= self.max_berths {
            return Err(MoorRejection::BerthsFull);
        }

        self.moored.insert(ship);
        let entry = self.history.entry(ship).or_default();
        entry.visits = entry.visits.saturating_add(1);
        entry.current_wait = 0;
        entry.current_moored = Some(round);
        entry.events.push(Record::Moored { round });

        self.visitor.push(VisitorLog {
            ship,
            moored_at_round: round,
            left_at_round: None,
        });
        Ok(())
    }

    fn on_leave(&mut self, ship: ShipId, round: u32) {
        if !self.moored.remove(&ship) {
            return;
        }

        if let Some(log) = self
            .visitor
            .iter_mut()
            .rev()
            .find(|v| v.ship == ship && v.left_at_round.is_none())
        {
            log.left_at_round = Some(round);
        }

        let required = self
            .history
            .get(&ship)
            .map_or(self.weak_wait, |h| self.required_wait_for(h));

        if let Some(entry) = self.history.get_mut(&ship) {
            let early = entry.current_wait < required && !entry.received_full;
            if early {
                entry.early_departures = entry.early_departures.saturating_add(1);
            }
            entry.current_moored = None;
            entry.current_wait = 0;
            entry.events.push(Record::Left { round, early });
        }
    }

    fn remaining_wait(&self, ship: ShipId) -> Option<u32> {
        if !self.moored.contains(&ship) {
            return None;
        }
        let h = self.history.get(&ship)?;
        if h.received_full {
            return None;
        }
        let required = self.required_wait_for(h);
        Some(required.saturating_sub(h.current_wait))
    }

    fn on_round_tick(&mut self, _round: u32) -> Vec<Service> {
        for &ship in &self.moored {
            if let Some(entry) = self.history.get_mut(&ship) {
                entry.current_wait = entry.current_wait.saturating_add(1);
            }
        }
        //Vettore vuoto perchè non si offrono riparazioni
        Vec::new()
    }

    fn ask_clue(&mut self, ship: ShipId, round: u32, sea_cells: &[Cell]) -> IslandResponse {
        let Some(h) = self.history.get(&ship) else {
            return IslandResponse::Nothing;
        };

        if h.received_full {
            if let Some(entry) = self.history.get_mut(&ship) {
                entry.events.push(Record::AskedClue {
                    round,
                    outcome: String::from("nothing"),
                });
            }
            return IslandResponse::Nothing;
        }

        let required = self.required_wait_for(h);
        if h.current_wait < required {
            let remaining = required - h.current_wait;
            if let Some(entry) = self.history.get_mut(&ship) {
                entry.events.push(Record::AskedClue {
                    round,
                    outcome: String::from("wait"),
                });
            }
            return IslandResponse::Wait { remaining };
        }

        //Decide se dare l'indizio aprziale o totale
        let give_weak = !h.received_weak;
        let weak_attempt = if give_weak {
            self.clue.weaken(self.weaken, sea_cells)
        } else {
            None
        };

        // Prepara il registro dei rivali passati di qui
        let rivals: Vec<VisitorLog> = self.visitor.iter().filter(|v| v.ship != ship).copied().collect();

        let Some(entry) = self.history.get_mut(&ship) else {
            return IslandResponse::Nothing;
        };

        if let Some(weak_clue) = weak_attempt {
            entry.received_weak = true;
            // Se la nave vuole la forma piena dovrà aspettare i turni pieni
            entry.current_wait = 0;
            entry.events.push(Record::AskedClue {
                round,
                outcome: String::from("weakened_clue"),
            });
            IslandResponse::Clue {
                clue: weak_clue,
                rivals: Vec::new(),
            }
        } else {
            entry.received_full = true;
            entry.events.push(Record::AskedClue {
                round,
                outcome: String::from("full_clue"),
            });
            IslandResponse::Clue {
                clue: self.clue,
                rivals,
            }
        }
    }
}

//test generati dall'IA per essere sicuro di non sbagliare.
//Prompt: gli ho dato il codice intero e ho scritto "questo è il codice intero ora fammi una serie di test per capire se va o meno"
#[cfg(test)]
mod tests {
    use super::*;

    fn sample_sea(radius: i32) -> Vec<Cell> {
        let mut cells = Vec::new();
        for q in -radius..=radius {
            let r1 = (-radius).max(-q - radius);
            let r2 = radius.min(-q + radius);
            for r in r1..=r2 {
                let s = -q - r;
                cells.push(Cell::new(q, r, s));
            }
        }
        cells
    }

    #[test]
    fn weakening_preserves_truth_and_superset_for_all_clue_kinds() {
        let sea = sample_sea(6);
        let treasure = Cell::new(1, -2, 1);

        let clues = [
            Clue::Within {
                center: Cell::new(0, 0, 0),
                radius: 2,
            },
            Clue::Beyond {
                center: Cell::new(-2, 2, 0),
                radius: 3,
            },
            Clue::HalfPlane {
                axis: Axis::Q,
                bound: HalfPlaneBound::AtLeast(1),
            },
            Clue::Nearer {
                first: Cell::new(2, -2, 0),
                second: Cell::new(-1, 1, 0),
            },
        ];

        for clue in &clues {
            assert!(clue.holds(treasure), "Base clue must hold for treasure");
            if let Some(weak) = clue.weaken(2, &sea) {
                assert!(weak.holds(treasure), "Weakened clue must hold for treasure");
                for &cell in &sea {
                    if clue.holds(cell) {
                        assert!(weak.holds(cell), "Weakened clue must be a superset of original clue");
                    }
                }
            }
        }
    }

    #[test]
    fn isola1_progressive_pricing_and_nothing() {
        let sea = sample_sea(6);
        let full_clue = Clue::Within {
            center: Cell::new(0, 0, 0),
            radius: 3,
        };
        let mut isola = Isola1::new(full_clue);
        let ship_a = ShipId(1);
        let ship_b = ShipId(2);

        // Ship B visita prima l'isola per popolare il registro
        assert!(isola.on_moore(ship_b, 1).is_ok());
        isola.on_leave(ship_b, 2);

        // Ship A ormeggia e chiede: deve attendere 2 turni per l'indizio indebolito
        assert!(isola.on_moore(ship_a, 3).is_ok());
        assert_eq!(isola.remaining_wait(ship_a), Some(2));
        assert_eq!(isola.ask_clue(ship_a, 3, &sea), IslandResponse::Wait { remaining: 2 });

        let _ = isola.on_round_tick(4);
        let _ = isola.on_round_tick(5);
        assert_eq!(isola.remaining_wait(ship_a), Some(0));

        // Riceve la versione indebolita (raggio 3 + 4 = 7)
        match isola.ask_clue(ship_a, 5, &sea) {
            IslandResponse::Clue { clue, .. } => {
                assert_eq!(
                    clue,
                    Clue::Within {
                        center: Cell::new(0, 0, 0),
                        radius: 7
                    }
                );
            }
            other => panic!("Expected weakened clue, got {other:?}"),
        }

        // Ora per la forma piena deve aspettare altri 5 turni
        assert_eq!(isola.remaining_wait(ship_a), Some(5));
        for r in 6..=10 {
            let _ = isola.on_round_tick(r);
        }

        // Riceve la forma piena + l'avvistamento di Ship B
        match isola.ask_clue(ship_a, 10, &sea) {
            IslandResponse::Clue { clue, rivals } => {
                assert_eq!(clue, full_clue);
                assert_eq!(rivals.len(), 1);
                assert_eq!(rivals[0].ship, ship_b);
            }
            other => panic!("Expected full clue, got {other:?}"),
        }

        // Da questo momento riceve Nothing e non può più ri-ormeggiare
        assert_eq!(isola.ask_clue(ship_a, 11, &sea), IslandResponse::Nothing);
        isola.on_leave(ship_a, 11);
        assert!(!isola.can_moore(ship_a));
    }
}
