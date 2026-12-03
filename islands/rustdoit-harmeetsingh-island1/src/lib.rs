//! Implementazione isola 1
#![warn(clippy::pedantic)]

///Cella
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
