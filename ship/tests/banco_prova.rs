//! Il banco di prova si prova : i mari, le regole e il ciclo
//! della partita, prima di usarlo per provare la nave.
#[path = "mod.rs"]
mod banco;

use banco::{MareDiProva, NOI, Partita, Pratica, ammissibile};
use common::geometry::{Cell, DefaultMap, Direction, Map};
use common::islandtrait::island::IslandResponse;
use common::messages::api::ship::{CommsOutcome, ShipChannelManager, ShipMessageManager};
use common::messages::messages::info_types::Action;
use common::messages::messages::message_types::{AdmiraltyToShip, ShipToAdmiralty};
use common::shiptrait::ship_trait::ShipTrait;
use common::views::{Event, Rejection};
use common::wind::wind_at;

const DIREZIONI: [Direction; 6] = [
    Direction::East,
    Direction::NorthEast,
    Direction::NorthWest,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
];

/// Una nave finta che risponde `Hold` a ogni round e si ferma al `GameOver`.
struct SempreHold {
    canali: ShipChannelManager<DefaultMap>,
}

impl ShipTrait<DefaultMap> for SempreHold {
    fn new(channels: ShipChannelManager<DefaultMap>) -> Self {
        Self { canali: channels }
    }

    fn run(&mut self) {
        loop {
            match self.canali.receive_from_admiralty() {
                CommsOutcome::Success(Some(AdmiraltyToShip::RoundOpen { round, token, .. })) => {
                    let _ = self.canali.send_to_admiralty(ShipToAdmiralty::Submit {
                        round,
                        token,
                        action: Action::Hold,
                        outbox: Vec::new(),
                    });
                }
                CommsOutcome::Success(Some(AdmiraltyToShip::GameOver { .. })) | CommsOutcome::NonExistent => {
                    return;
                }
                _ => {}
            }
        }
    }
}

// --- I mari -----------------------------------------------------------------

/// Test: ogni mare semplice ha davvero una sola cella possibile, il tesoro.
#[test]
fn semplice_ha_una_sola_soluzione() {
    for seme in 1..=100 {
        let mare = MareDiProva::semplice(seme);
        assert_eq!(mare.soluzioni(), vec![mare.tesoro], "seme {seme}");
        assert!(ammissibile(&mare.mappa, mare.tesoro), "seme {seme}");
        assert_eq!(mare.isole.len(), 6, "seme {seme}");
        for isola in &mare.isole {
            assert!(isola.indizio.holds(mare.tesoro), "indizio falso, seme {seme}");
        }
    }
}

#[test]
fn semplice_e_deterministico() {
    let a = MareDiProva::semplice(42);
    let b = MareDiProva::semplice(42);
    assert_eq!(a.tesoro, b.tesoro);
    assert_eq!(a.seme_vento, b.seme_vento);
    assert_eq!(a.isole, b.isole);
    assert_eq!(a.mappa, b.mappa);
}

#[test]
fn semplice_rispetta_i_parametri() {
    let mare = MareDiProva::semplice(7);
    assert_eq!(mare.params.archipelago_radius, 8);
    assert_eq!(mare.params.island_count, 6);
    let scogli = mare
        .mappa
        .water_cells()
        .filter(|&c| mare.mappa.terrain(c) == Some(common::geometry::Terrain::Rock))
        .count();
    assert_eq!(scogli, 4);
    // Attese 0, 2, 5 a turno; una isola su sei rifiuta.
    let attese: Vec<u32> = mare.isole.iter().map(|i| i.attesa).collect();
    assert_eq!(attese, vec![0, 2, 5, 0, 2, 5]);
    assert_eq!(mare.isole.iter().filter(|i| i.rifiuta).count(), 1);
}

// --- Le regole --------------------------------------------------------------

/// Test: un `Move` controvento viene rifiutato con `AgainstTheWind`.
#[test]
fn move_controvento_rifiutato() {
    let mare = MareDiProva::semplice(3);
    let mut partita = Partita::nuova(mare);
    let partenza = partita.posizione;
    // Cerca un round in cui la rotta chiusa porta in acqua.
    let (round, to) = (1..=60)
        .find_map(|round| {
            let vento = wind_at(partita.mare.seme_vento, round);
            let chiusa = DIREZIONI.into_iter().find(|d| d.relative_angle(vento) == 3)?;
            let to = partenza.neighbour(chiusa);
            partita.mare.mappa.is_water(to).then_some((round, to))
        })
        .expect("in 60 round il vento chiude una rotta verso l'acqua");
    let effetto = partita.applica(round, Action::Move { to });
    assert_eq!(effetto.rifiuto, Some(Rejection::AgainstTheWind));
    assert_eq!(partita.posizione, partenza, "una mossa rifiutata non sposta la nave");
}

#[test]
fn move_legale_sposta_la_nave() {
    let mut partita = Partita::nuova(MareDiProva::semplice(3));
    let partenza = partita.posizione;
    let vento = wind_at(partita.mare.seme_vento, 1);
    let to = DIREZIONI
        .into_iter()
        .filter(|d| d.relative_angle(vento) != 3)
        .map(|d| partenza.neighbour(d))
        .find(|&c| partita.mare.mappa.terrain(c) == Some(common::geometry::Terrain::Clear))
        .expect("dall'angolo c'è sempre una vicina libera e aperta");
    let effetto = partita.applica(1, Action::Move { to });
    assert_eq!(effetto.rifiuto, None);
    assert_eq!(partita.posizione, to);
}

#[test]
fn move_non_vicino_e_fuori_mappa() {
    let mut partita = Partita::nuova(MareDiProva::semplice(3));
    let lontana = Cell { q: 0, r: 0 };
    assert_eq!(
        partita.applica(1, Action::Move { to: lontana }).rifiuto,
        Some(Rejection::NotANeighbour)
    );
    // Dall'angolo est (8, 0), la vicina a est (9, 0) è fuori dal mare.
    assert_eq!(
        partita
            .applica(
                1,
                Action::Move {
                    to: Cell { q: 9, r: 0 }
                }
            )
            .rifiuto,
        Some(Rejection::OutsideArchipelago)
    );
}

/// Porta la nave su un attracco dell'isola `k` e la ormeggia.
fn ormeggia(partita: &mut Partita, k: usize) {
    let isola = partita.mare.isole[k].clone();
    partita.posizione = isola.celle[0].neighbour(Direction::East);
    let effetto = partita.applica(1, Action::Moor { island: isola.id });
    assert_eq!(effetto.eventi, vec![Event::Moored { island: isola.id }]);
}

#[test]
fn askclue_senza_ormeggio_rifiutata() {
    let mut partita = Partita::nuova(MareDiProva::semplice(5));
    assert_eq!(partita.applica(1, Action::AskClue).rifiuto, Some(Rejection::NotMoored));
}

#[test]
fn isola_fa_aspettare_poi_risponde_poi_basta() {
    let mut partita = Partita::nuova(MareDiProva::semplice(5));
    // L'isola 1 ha attesa 2.
    ormeggia(&mut partita, 1);
    let id = partita.mare.isole[1].id;
    let indizio = partita.mare.isole[1].indizio;
    let risposta = |e: banco::Effetto| match e.eventi.as_slice() {
        [Event::Answered { answer, .. }] => answer.clone(),
        altro => panic!("attesa una risposta, arrivato {altro:?}"),
    };
    assert_eq!(risposta(partita.applica(10, Action::AskClue)), IslandResponse::Wait(2));
    assert_eq!(risposta(partita.applica(11, Action::AskClue)), IslandResponse::Wait(1));
    assert_eq!(
        risposta(partita.applica(12, Action::AskClue)),
        IslandResponse::Respond(indizio)
    );
    assert_eq!(
        risposta(partita.applica(13, Action::AskClue)),
        IslandResponse::NothingMore
    );
    assert!(partita.indizi.contains(&indizio));
    assert_eq!(partita.ormeggio, Some(id));
}

#[test]
fn salpare_azzera_l_attesa_solo_se_l_isola_non_la_conserva() {
    // Isola 1 (dispari): non conserva l'attesa. Isola 2 (pari): la conserva.
    let mare = MareDiProva::semplice(5);
    for k in [1_usize, 2] {
        let mut partita = Partita::nuova(mare.clone());
        ormeggia(&mut partita, k);
        partita.applica(10, Action::AskClue);
        assert!(matches!(partita.pratiche[k], Pratica::InAttesa { .. }));
        // Salpa con una mossa legale qualunque.
        let qui = partita.posizione;
        let (round, to) = (11..=80)
            .find_map(|round| {
                let vento = wind_at(partita.mare.seme_vento, round);
                DIREZIONI
                    .into_iter()
                    .filter(|d| d.relative_angle(vento) != 3)
                    .map(|d| qui.neighbour(d))
                    .find(|&c| partita.mare.mappa.terrain(c) == Some(common::geometry::Terrain::Clear))
                    .map(|c| (round, c))
            })
            .expect("una mossa legale esiste");
        assert_eq!(partita.applica(round, Action::Move { to }).rifiuto, None);
        assert_eq!(partita.ormeggio, None, "un Move toglie l'ormeggio");
        let atteso_nuova = !partita.mare.isole[k].conserva_attesa;
        assert_eq!(partita.pratiche[k] == Pratica::Nuova, atteso_nuova, "isola {k}");
    }
}

#[test]
fn isola_che_rifiuta() {
    let mut partita = Partita::nuova(MareDiProva::semplice(5));
    ormeggia(&mut partita, 5);
    let effetto = partita.applica(1, Action::AskClue);
    assert!(matches!(
        effetto.eventi.as_slice(),
        [Event::Answered {
            answer: IslandResponse::Refused,
            ..
        }]
    ));
}

#[test]
fn declare_giusta_e_sbagliata() {
    let mut partita = Partita::nuova(MareDiProva::semplice(9));
    let sbagliata = partita.posizione;
    assert_eq!(
        partita.applica(1, Action::Declare).eventi,
        vec![Event::Declared {
            ship: NOI,
            cell: sbagliata
        }]
    );
    partita.posizione = partita.mare.tesoro;
    assert!(partita.applica(2, Action::Declare).vittoria);
}

#[test]
fn bombard_e_alleanze_non_previste() {
    let mut partita = Partita::nuova(MareDiProva::semplice(9));
    let effetto = partita.applica(
        1,
        Action::Bombard {
            target: common::shared::ShipId(1),
        },
    );
    assert_eq!(effetto.rifiuto, Some(Rejection::RoundError));
}

// --- Il ciclo della partita -------------------------------------------------

/// Test: una nave che fa sempre `Hold` arriva a `round_max` senza panic.
#[test]
fn nave_sempre_hold_arriva_a_round_max() {
    let esito = MareDiProva::semplice(1).gioca_con::<SempreHold>(20);
    assert!(!esito.vinto);
    assert_eq!(esito.round, 20);
    assert_eq!(esito.azioni, vec![Action::Hold; 20]);
    assert!(esito.rifiuti.is_empty());
    assert_eq!(esito.ritardi, 0);
}

#[test]
fn la_nostra_nave_gioca_sul_banco_senza_panic() {
    let mut mare = MareDiProva::semplice(2);
    mare.posta_bugiarda = true;
    let esito = mare.gioca(30);
    assert_eq!(esito.round, 30);
    assert_eq!(esito.azioni.len(), 30);
    assert_eq!(esito.ritardi, 0);
}

// --- Scogli, navi ferme e vista ---------------------------------------------

/// Una mossa legale (vicina, con il vento giusto) verso `to`, se esiste un round
/// tra `da` e `da + 60` in cui il vento la permette.
fn round_aperto(partita: &Partita, da: u32, to: Cell) -> Option<u32> {
    let d = DIREZIONI.into_iter().find(|d| partita.posizione.neighbour(*d) == to)?;
    (da..da + 60).find(|&r| d.relative_angle(wind_at(partita.mare.seme_vento, r)) != 3)
}

#[test]
fn due_scogli_affondano_la_nave() {
    let mut partita = Partita::nuova(MareDiProva::semplice(4));
    // Scafo 3, danno 2: il primo scoglio lascia 1, il secondo affonda.
    let scoglio = partita
        .mare
        .mappa
        .water_cells()
        .find(|&c| partita.mare.mappa.terrain(c) == Some(common::geometry::Terrain::Rock))
        .expect("ci sono quattro scogli");
    let accanto = DIREZIONI
        .into_iter()
        .map(|d| scoglio.neighbour(d))
        .find(|&c| partita.mare.mappa.terrain(c) == Some(common::geometry::Terrain::Clear))
        .expect("uno scoglio ha una vicina libera");

    partita.posizione = accanto;
    let r = round_aperto(&partita, 1, scoglio).expect("il vento gira");
    let effetto = partita.applica(r, Action::Move { to: scoglio });
    assert_eq!(effetto.eventi, vec![Event::StruckRock { ship: NOI }]);
    assert_eq!(partita.scafo, 1);

    let r = round_aperto(&partita, r + 1, accanto).expect("il vento gira");
    assert_eq!(partita.applica(r, Action::Move { to: accanto }).rifiuto, None);
    let r = round_aperto(&partita, r + 1, scoglio).expect("il vento gira");
    let effetto = partita.applica(r, Action::Move { to: scoglio });
    assert_eq!(
        effetto.eventi,
        vec![Event::StruckRock { ship: NOI }, Event::Sunk { ship: NOI, by: None }]
    );
    assert!(partita.affondata);
    // Da affondati nessuna azione ha effetto.
    assert_eq!(partita.applica(r + 1, Action::Declare), banco::Effetto::default());
}

#[test]
fn cella_occupata_e_vista() {
    let mut mare = MareDiProva::semplice(6);
    let partenza = Partita::nuova(mare.clone()).posizione;
    // Una nave ferma accanto a noi e una lontanissima, fuori vista.
    let vento = wind_at(mare.seme_vento, 1);
    let vicina = DIREZIONI
        .into_iter()
        .filter(|d| d.relative_angle(vento) != 3)
        .map(|d| partenza.neighbour(d))
        .find(|&c| mare.mappa.terrain(c) == Some(common::geometry::Terrain::Clear))
        .expect("una vicina libera e aperta");
    let lontana = Cell { q: -8, r: 0 }; // l'angolo opposto: distanza 16 > vision_range
    mare.altre_navi = vec![
        (common::shared::ShipId(1), vicina),
        (common::shared::ShipId(2), lontana),
    ];
    let mut partita = Partita::nuova(mare);

    let vista = partita.vista();
    assert_eq!(*vista.ship_position.get(NOI), Some(partenza));
    assert_eq!(*vista.ship_position.get(common::shared::ShipId(1)), Some(vicina));
    assert_eq!(*vista.ship_position.get(common::shared::ShipId(2)), None);

    assert_eq!(
        partita.applica(1, Action::Move { to: vicina }).rifiuto,
        Some(Rejection::CellOccupied)
    );
}
