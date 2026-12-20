//! One round in the engine, without threads: the conflict order of a round,
//! silence and double submissions, stale tokens, mail and Chart refusals,
//! sunk Ships, and the end of the game with exactly one `GameOver` per Ship.

#![allow(clippy::unnecessary_wraps, clippy::too_many_lines, clippy::decimal_bitwise_operands)]

mod fake;

use std::collections::BTreeMap;

use admiralty::conflict_order::{base_order, round_order};
use admiralty::engine::{Engine, Outgoing};
use admiralty::protocol::{Action, AdmiraltyToShip, EndReason, Letter, Outcome, Rejection, ShipToAdmiralty, TurnMode};
use admiralty::record::replay;
use common::clues::Clue;
use common::geometry::Cell;
use common::shared::{ShipId, TurnToken};
use fake::{FakeChart, params};
use proptest::prelude::*;

type E = Engine<FakeChart>;

fn engine(seed: u64, cap: u32, mode: TurnMode) -> E {
    E::start(seed, &params(cap, 50), mode).unwrap()
}

/// Opens the round for every afloat Ship with nonce = 100 + id.
fn open_all(e: &mut E) -> Vec<ShipId> {
    let order = e.begin_round();
    for &s in &order {
        assert!(e.open_for(s, 50, 100 + u64::from(s.0)).is_some());
    }
    order
}

fn submit(e: &E, s: ShipId, action: Action, outbox: Vec<Letter>) -> Option<ShipToAdmiralty> {
    Some(ShipToAdmiralty::Submit {
        round: e.round().unwrap(),
        token: TurnToken::new(100 + u64::from(s.0)),
        action,
        outbox,
    })
}

fn letter(to: u8, text: &str) -> Letter {
    Letter {
        to: ShipId(to),
        clues: Vec::new(),
        text: text.into(),
    }
}

/// Collected messages per Ship.
fn by_ship(out: Vec<Outgoing>) -> BTreeMap<ShipId, Vec<fake::Msg>> {
    let mut m: BTreeMap<ShipId, Vec<fake::Msg>> = BTreeMap::new();
    for o in out {
        if let Outgoing::Ship(s, msg) = o {
            m.entry(s).or_default().push(msg);
        }
    }
    m
}

/// The rejections carried by the `RoundResult`s in `out`.
fn rejections(out: &[Outgoing]) -> Vec<(ShipId, Rejection)> {
    out.iter()
        .filter_map(|o| match o {
            Outgoing::Ship(
                s,
                AdmiraltyToShip::RoundResult {
                    rejected: Some(reason), ..
                },
            ) => Some((*s, *reason)),
            _ => None,
        })
        .collect()
}

#[derive(Debug, Clone)]
enum Sub {
    Silent,
    Good(Action, Vec<Letter>),
    BadToken(Action),
    WrongRound(u32, Action),
}

fn arb_action() -> impl Strategy<Value = Action> {
    let cell = (any::<i32>(), any::<i32>()).prop_map(|(q, r)| Cell { q, r });
    let near = (-1i32..=1, -1i32..=1, 0i32..6).prop_map(|(dq, dr, s)| Cell { q: 10 * s + dq, r: dr });
    prop_oneof![
        4 => Just(Action::Hold),
        2 => near.prop_map(|to| Action::Move { to }),
        1 => cell.prop_map(|to| Action::Move { to }),
        2 => any::<u8>().prop_map(|t| Action::Bombard { target: ShipId(t % 8) }),
        1 => Just(Action::Declare),
        1 => Just(Action::AskClue),
        1 => Just(Action::BreakAlliance),
    ]
}

fn arb_letter() -> impl Strategy<Value = Letter> {
    (
        any::<u8>(),
        0usize..6,
        prop_oneof![Just(String::new()), "[a-zè€]{0,300}"],
    )
        .prop_map(|(to, n, text)| Letter {
            to: ShipId(to % 8),
            clues: vec![
                Clue::Beyond {
                    centre: Cell { q: 0, r: 0 },
                    radius: 1
                };
                n
            ],
            text,
        })
}

fn arb_sub() -> impl Strategy<Value = Sub> {
    prop_oneof![
        2 => Just(Sub::Silent),
        6 => (arb_action(), prop::collection::vec(arb_letter(), 0..5)).prop_map(|(a, l)| Sub::Good(a, l)),
        1 => arb_action().prop_map(Sub::BadToken),
        1 => (any::<u32>(), arb_action()).prop_map(|(r, a)| Sub::WrongRound(r, a)),
    ]
}

/// Plays a whole game with scripted submissions, checking the message contract.
fn play(seed: u64, cap: u32, modes: &[bool], script: &[[Sub; 6]]) -> Result<E, TestCaseError> {
    let mut e = engine(seed, cap, TurnMode::Simultaneous);
    let mut over_count: BTreeMap<ShipId, u32> = BTreeMap::new();
    for (i, subs) in script.iter().enumerate() {
        if e.is_over() {
            break;
        }
        e.set_mode(if modes.get(i).copied().unwrap_or(false) {
            TurnMode::Sequential
        } else {
            TurnMode::Simultaneous
        });
        let afloat_before = e.afloat();
        let order = e.begin_round();
        prop_assert_eq!(
            order.iter().copied().collect::<std::collections::BTreeSet<_>>(),
            afloat_before.iter().copied().collect()
        );
        let round = e.round().unwrap();
        let mut out = Vec::new();
        for &s in &order {
            if e.open_for(s, 10, 100 + u64::from(s.0)).is_none() {
                continue;
            }
            let sub = match &subs[usize::from(s.0)] {
                Sub::Silent => None,
                Sub::Good(a, l) => Some(ShipToAdmiralty::Submit {
                    round,
                    token: TurnToken::new(100 + u64::from(s.0)),
                    action: *a,
                    outbox: l.clone(),
                }),
                Sub::BadToken(a) => Some(ShipToAdmiralty::Submit {
                    round,
                    token: TurnToken::new(7),
                    action: *a,
                    outbox: Vec::new(),
                }),
                Sub::WrongRound(r, a) => Some(ShipToAdmiralty::Submit {
                    round: *r,
                    token: TurnToken::new(100 + u64::from(s.0)),
                    action: *a,
                    outbox: Vec::new(),
                }),
            };
            out.extend(e.submit(s, sub));
        }
        out.extend(e.finish_round());
        let m = by_ship(out);
        for (s, msgs) in &m {
            prop_assert!(
                over_count.get(s).copied().unwrap_or(0) == 0,
                "message after GameOver to {:?}",
                s
            );
            let results = msgs
                .iter()
                .filter(|x| matches!(x, AdmiraltyToShip::RoundResult { .. }))
                .count();
            let overs = msgs
                .iter()
                .filter(|x| matches!(x, AdmiraltyToShip::GameOver { .. }))
                .count();
            prop_assert!(results <= 1 && overs <= 1);
            if overs == 1 {
                prop_assert!(
                    matches!(msgs.last(), Some(AdmiraltyToShip::GameOver { .. })),
                    "GameOver is the last message"
                );
                *over_count.entry(*s).or_insert(0) += 1;
            }
            if let Some(AdmiraltyToShip::GameOver {
                reason: EndReason::Sunk,
                ..
            }) = msgs.last()
            {
                prop_assert_eq!(results, 0, "no RoundResult for a sunk Ship");
            }
            for x in msgs {
                if let AdmiraltyToShip::RoundResult { inbox, .. } = x {
                    for d in inbox {
                        prop_assert_ne!(d.from, *s);
                        prop_assert!(d.text.chars().count() <= 256);
                    }
                }
            }
        }
        for s in e.afloat() {
            prop_assert!(
                m.get(&s)
                    .is_some_and(|v| v.iter().any(|x| matches!(x, AdmiraltyToShip::RoundResult { .. }))),
                "afloat Ship {:?} got no result",
                s
            );
        }
    }
    if e.is_over() {
        prop_assert!(
            over_count.len() == 6 && over_count.values().all(|&n| n == 1),
            "every Ship gets exactly one GameOver: {:?}",
            over_count
        );
    }
    Ok(e)
}

#[test]
fn round_order_follows_decision_63_and_rotates() {
    for seed in [0u64, 7, 42, u64::MAX] {
        let mut e = engine(seed, 20, TurnMode::Simultaneous);
        for round in 1..=7 {
            let order = open_all(&mut e);
            let expected: Vec<ShipId> = round_order(base_order(seed), round, |_| true).map(ShipId).collect();
            assert_eq!(order, expected);
            for &s in &order {
                e.submit(s, None);
            }
            e.finish_round();
            let applied: Vec<ShipId> = e
                .chart()
                .log
                .iter()
                .filter(|(r, _, _)| *r == round)
                .map(|(_, s, _)| *s)
                .collect();
            assert_eq!(applied, expected, "applied in the conflict order");
        }
    }
}

#[test]
fn silence_is_hold_and_double_submit_is_ignored() {
    let mut e = engine(1, 5, TurnMode::Simultaneous);
    open_all(&mut e);
    let s = ShipId(2);
    e.submit(s, None);
    let again = submit(&e, s, Action::Declare, Vec::new());
    e.submit(s, again);
    assert_eq!(e.chart().log, vec![(1, s, Action::Hold)]);
}

#[test]
fn stale_token_and_wrong_round() {
    let mut e = engine(1, 5, TurnMode::Simultaneous);
    open_all(&mut e);
    let bad = Some(ShipToAdmiralty::Submit {
        round: 1,
        token: TurnToken::new(999),
        action: Action::Declare,
        outbox: Vec::new(),
    });
    let mut out = e.submit(ShipId(0), bad);
    let late = Some(ShipToAdmiralty::Submit {
        round: 0,
        token: TurnToken::new(101),
        action: Action::Declare,
        outbox: Vec::new(),
    });
    out.extend(e.submit(ShipId(1), late));
    assert!(rejections(&out).is_empty(), "rejections travel in the RoundResult");
    for s in ShipId::ALL {
        out.extend(e.submit(s, None));
    }
    out.extend(e.finish_round());
    assert_eq!(
        rejections(&out),
        vec![(ShipId(0), Rejection::RoundError)],
        "stale token: RoundError; a closed round is discarded, not answered"
    );
    assert!(e.chart().log.iter().all(|(_, _, a)| *a == Action::Hold));
}

#[test]
fn mail_limits_count_characters_and_reject_the_whole_submission() {
    let cases: Vec<(Vec<Letter>, bool)> = vec![
        (vec![letter(1, "a"), letter(2, "b"), letter(3, "c")], true),
        (
            vec![letter(1, "a"), letter(2, "b"), letter(3, "c"), letter(4, "d")],
            false,
        ),
        (vec![letter(1, &"è".repeat(256))], true), // 512 bytes, 256 characters
        (vec![letter(1, &"è".repeat(257))], false),
        (
            vec![Letter {
                to: ShipId(1),
                clues: vec![
                    Clue::Within {
                        centre: Cell { q: 0, r: 0 },
                        radius: 1
                    };
                    4
                ],
                text: String::new(),
            }],
            true,
        ),
        (
            vec![Letter {
                to: ShipId(1),
                clues: vec![
                    Clue::Within {
                        centre: Cell { q: 0, r: 0 },
                        radius: 1
                    };
                    5
                ],
                text: String::new(),
            }],
            false,
        ),
    ];
    for (outbox, ok) in cases {
        let mut e = engine(3, 5, TurnMode::Simultaneous);
        open_all(&mut e);
        let sub = submit(&e, ShipId(0), Action::Declare, outbox);
        e.submit(ShipId(0), sub);
        let last = e.chart().log.last().map(|l| l.2);
        let out = e.finish_round();
        if ok {
            assert!(rejections(&out).is_empty());
            assert_eq!(last, Some(Action::Declare));
        } else {
            assert_eq!(rejections(&out), vec![(ShipId(0), Rejection::MailRefused)]);
            assert_eq!(last, Some(Action::Hold), "the action goes too");
        }
    }
}

#[test]
fn mail_refusal_reasons_are_the_wg_ones() {
    use admiralty::protocol::{MailRefused, check_mail};
    let clue = Clue::Within {
        centre: Cell { q: 0, r: 0 },
        radius: 1,
    };
    assert_eq!(check_mail(&[]), Ok(()));
    assert_eq!(
        check_mail(&[letter(1, "a"), letter(1, "a"), letter(1, "a"), letter(1, "a")]),
        Err(MailRefused::TooMuchMessages)
    );
    let mut many = letter(1, "a");
    many.clues = vec![clue; 5];
    assert_eq!(check_mail(&[many]), Err(MailRefused::TooMuchClues));
    assert_eq!(
        check_mail(&[letter(1, &"x".repeat(257))]),
        Err(MailRefused::TooMuchCharacters)
    );
}

#[test]
fn chart_refusal_is_rejected_and_hold() {
    let mut e = engine(1, 5, TurnMode::Simultaneous);
    open_all(&mut e);
    let sub = submit(
        &e,
        ShipId(3),
        Action::Move {
            to: Cell {
                q: i32::MAX,
                r: i32::MIN,
            },
        },
        Vec::new(),
    );
    e.submit(ShipId(3), sub);
    let out = e.finish_round();
    assert_eq!(rejections(&out), vec![(ShipId(3), Rejection::NotANeighbour)]);
    assert_eq!(e.chart().log, vec![(1, ShipId(3), Action::Hold)]);
}

#[test]
fn a_sunk_ship_is_skipped_and_never_opened_again() {
    let mut e = engine(11, 10, TurnMode::Sequential);
    let order = e.begin_round();
    // Everybody bombards Ship 5 until it sinks; then its own turn is skipped.
    for &s in &order {
        let action = if s.0 == 5 {
            Action::Bombard { target: ShipId(0) }
        } else {
            Action::Bombard { target: ShipId(5) }
        };
        if e.open_for(s, 50, 100 + u64::from(s.0)).is_some() {
            let sub = submit(&e, s, action, Vec::new());
            e.submit(s, sub);
        }
    }
    e.finish_round();
    let log = &e.chart().log;
    let shots: Vec<usize> = log
        .iter()
        .enumerate()
        .filter(|(_, l)| l.2 == Action::Bombard { target: ShipId(5) })
        .map(|(i, _)| i)
        .collect();
    let sunk_at = shots[1]; // hull 2: the second shot sinks it
    assert!(
        log.iter().enumerate().all(|(i, l)| l.1 != ShipId(5) || i < sunk_at),
        "no action after sinking"
    );
    assert_eq!(
        shots.len(),
        2,
        "later shots at the wreck are refused by the Chart and become Hold"
    );
    let order2 = e.begin_round();
    assert!(!order2.contains(&ShipId(5)));
    assert!(e.open_for(ShipId(5), 50, 1).is_none());
}

#[test]
fn correct_declaration_stops_the_round() {
    // Find a seed where Ship 0 is not last, so something is left unapplied.
    let seed = (0..100)
        .find(|&s| round_order(base_order(s), 1, |_| true).last() != Some(0))
        .unwrap();
    let mut e = engine(seed, 10, TurnMode::Simultaneous);
    let order = open_all(&mut e);
    let mut out = Vec::new();
    for &s in &order {
        let a = if s.0 == 0 { Action::Declare } else { Action::Hold };
        let sub = submit(&e, s, a, Vec::new());
        out.extend(e.submit(s, sub));
    }
    let pos0 = order.iter().position(|s| s.0 == 0).unwrap();
    assert_eq!(e.chart().log.len(), pos0 + 1, "nothing applied after the declaration");
    out.extend(e.finish_round());
    assert_eq!(
        e.chart().advances,
        1,
        "advance_round still closes the round: its events are the only record"
    );
    assert!(e.is_over());
    let m = by_ship(out);
    for s in ShipId::ALL {
        let msgs = m.get(&s).unwrap();
        assert!(matches!(msgs[msgs.len() - 2], AdmiraltyToShip::RoundResult { .. }));
        assert!(matches!(
            msgs[msgs.len() - 1],
            AdmiraltyToShip::GameOver {
                reason: EndReason::Declared,
                outcome: Some(_),
                ..
            }
        ));
    }
    assert!(e.begin_round().is_empty());
}

#[test]
fn game_over_carries_the_wg_outcome() {
    let seed = (0..100)
        .find(|&s| round_order(base_order(s), 1, |_| true).last() != Some(0))
        .unwrap();
    let mut e = engine(seed, 10, TurnMode::Simultaneous);
    let order = open_all(&mut e);
    let mut out = Vec::new();
    for &s in &order {
        let a = if s.0 == 0 { Action::Declare } else { Action::Hold };
        let sub = submit(&e, s, a, Vec::new());
        out.extend(e.submit(s, sub));
    }
    out.extend(e.finish_round());
    for msgs in by_ship(out).into_values() {
        let Some(AdmiraltyToShip::GameOver { outcome, .. }) = msgs.last() else {
            panic!("no GameOver")
        };
        assert_eq!(
            outcome,
            &Some(Outcome::Declared {
                winner: ShipId(0),
                treasure: fake::TREASURE
            })
        );
    }
}

#[test]
fn round_cap_ends_with_one_game_over_each() {
    let mut e = engine(2, 3, TurnMode::Simultaneous);
    let mut overs = BTreeMap::new();
    for _ in 0..10 {
        let order = open_all(&mut e);
        for &s in &order {
            e.submit(s, None);
        }
        for (s, msgs) in by_ship(e.finish_round()) {
            for m in msgs {
                if let AdmiraltyToShip::GameOver { reason, .. } = m {
                    assert_eq!(reason, EndReason::RoundCap);
                    *overs.entry(s).or_insert(0) += 1;
                }
            }
        }
        if e.is_over() {
            break;
        }
    }
    assert_eq!(e.record().rounds.len(), 3);
    assert_eq!(overs.len(), 6);
    assert!(overs.values().all(|&n| n == 1));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Hostile submissions never panic, the message contract holds, and the record replays exactly.
    #[test]
    fn hostile_games_keep_the_contract_and_replay(seed: u64, cap in 1u32..12, modes in prop::collection::vec(any::<bool>(), 12),
                                                  script in prop::collection::vec(prop::array::uniform6(arb_sub()), 1..14)) {
        let e = play(seed, cap, &modes, &script)?;
        let again = replay::<FakeChart>(e.record()).unwrap();
        prop_assert_eq!(&again[..], e.history());
        // The record holds only applied actions, in order, and matches the Chart's own log.
        let applied: Vec<(u32, ShipId, Action)> = e.record().rounds.iter().flat_map(|r| r.applied.iter().map(move |a| (r.round, a.ship, a.action))).collect();
        prop_assert_eq!(applied, e.chart().log.clone());
    }

    /// Simultaneous and Sequential apply the same actions in the same order.
    #[test]
    fn modes_apply_in_the_same_order(seed: u64, script in prop::collection::vec(prop::array::uniform6(arb_sub()), 1..8)) {
        let a = play(seed, 20, &[false; 12], &script)?;
        let b = play(seed, 20, &[true; 12], &script)?;
        prop_assert_eq!(&a.chart().log, &b.chart().log);
    }
}
