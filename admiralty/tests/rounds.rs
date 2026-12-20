//! One round in the engine, without threads: the conflict order of a round,
//! silence and double submissions, stale tokens, mail and Chart refusals,
//! sunk Ships, and the end of the game with exactly one `GameOver` per Ship.
//!
//! The engine is driven by hand, the way the transport drives it:
//! `begin_round` → `open_for` each Ship → `submit` each Ship → `finish_round`.
//! Tokens are not random here: Ship `s` always gets nonce `100 + s`, so a
//! test can build a valid submission without reading the `RoundOpen`.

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

/// A new game on the fake Chart, with a 50 ms deadline (unused without threads).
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

/// A valid submission for `s` in the open round (right round, right token).
fn submit(e: &E, s: ShipId, action: Action, outbox: Vec<Letter>) -> Option<ShipToAdmiralty> {
    Some(ShipToAdmiralty::Submit {
        round: e.round().unwrap(),
        token: TurnToken::new(100 + u64::from(s.0)),
        action,
        outbox,
    })
}

/// A letter to `ShipId(to)` with no Clues.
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

/// The rejections carried by the `RoundResult`s in `out` (the WG puts them
/// inside the result, there is no separate "Rejected" message).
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

/// What a Ship does in one round of a property test.
#[derive(Debug, Clone)]
enum Sub {
    Silent,
    Good(Action, Vec<Letter>),
    BadToken(Action),
    WrongRound(u32, Action),
}

/// Any action, legal or not: mostly holds and short moves (so some are legal),
/// but also moves anywhere, bombards at ids up to 7 (6 and 7 do not exist)
/// and actions the fake Chart always refuses.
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

/// Any letter: to ids up to 7, 0–5 Clues, 0–300 characters (some multi-byte),
/// so every mail limit is sometimes broken.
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

/// Silence, a good submission, a forged token or a random round number.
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
            match msgs.last() {
                Some(AdmiraltyToShip::GameOver {
                    reason: EndReason::Sunk,
                    outcome,
                    ..
                }) => {
                    prop_assert_eq!(results, 0, "no RoundResult for a sunk Ship");
                    prop_assert!(outcome.is_none(), "a Ship that sinks mid-game is told no outcome");
                }
                // The game ended for a Ship still afloat: it first gets the
                // results of the last round, then the `GameOver` with the outcome.
                Some(AdmiraltyToShip::GameOver { outcome, .. }) => {
                    prop_assert_eq!(results, 1, "the last round's result comes before GameOver");
                    prop_assert!(outcome.is_some(), "the end of the game carries the outcome");
                }
                _ => {}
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

/// `begin_round` returns the WG order of each round, and the Chart applies
/// the actions exactly in that order.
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

/// No answer is `Hold`; an answer after the turn is over changes nothing.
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

/// A wrong token is answered with `RoundError` in the `RoundResult`; a wrong
/// round (past or future) is discarded without an answer. Both play `Hold`.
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
    // A round that is not open yet is discarded the same way.
    let early = Some(ShipToAdmiralty::Submit {
        round: 2,
        token: TurnToken::new(102),
        action: Action::Declare,
        outbox: vec![letter(3, "from the future")],
    });
    out.extend(e.submit(ShipId(2), early));
    assert_eq!(rejections(&out), vec![], "rejections travel in the RoundResult");
    for s in ShipId::ALL {
        out.extend(e.submit(s, None));
    }
    out.extend(e.finish_round());
    assert_eq!(
        rejections(&out),
        vec![(ShipId(0), Rejection::RoundError)],
        "stale token: RoundError; a wrong round is discarded, not answered"
    );
    assert!(e.chart().log.iter().all(|(_, _, a)| *a == Action::Hold));
    assert!(e.chart().declared.is_none());
    assert!(
        by_ship(out).values().flatten().all(|m| match m {
            AdmiraltyToShip::RoundResult { inbox, .. } => inbox.is_empty(),
            _ => true,
        }),
        "the letters of a discarded submission are not delivered"
    );
}

#[test]
fn only_the_first_submission_counts() {
    // Two valid submissions from the same Ship: the second is ignored, even
    // though its token and round are right.
    let mut e = engine(1, 5, TurnMode::Simultaneous);
    open_all(&mut e);
    let s = ShipId(4);
    let first = submit(&e, s, Action::Hold, vec![letter(1, "first")]);
    let second = submit(&e, s, Action::Bombard { target: ShipId(1) }, vec![letter(1, "second")]);
    assert!(e.submit(s, first).is_empty());
    assert!(e.submit(s, second).is_empty());
    assert_eq!(e.chart().log, vec![(1, s, Action::Hold)]);
    let m = by_ship(e.finish_round());
    let Some(AdmiraltyToShip::RoundResult { inbox, .. }) = m[&ShipId(1)].first() else {
        panic!("Ship 1 got no RoundResult")
    };
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].text, "first");
}

#[test]
fn a_ship_that_is_not_open_cannot_submit() {
    // Ship 3 is never opened (no token): its valid-looking submission is a
    // stale token, and a submission for a Ship outside the six is ignored.
    let mut e = engine(1, 5, TurnMode::Sequential);
    let order = e.begin_round();
    let forged = Some(ShipToAdmiralty::Submit {
        round: 1,
        token: TurnToken::new(103),
        action: Action::Declare,
        outbox: Vec::new(),
    });
    let mut out = e.submit(ShipId(3), forged.clone());
    out.extend(e.submit(ShipId(9), forged));
    for &s in &order {
        out.extend(e.submit(s, None));
    }
    out.extend(e.finish_round());
    assert_eq!(rejections(&out), vec![(ShipId(3), Rejection::RoundError)]);
    assert!(e.chart().log.iter().all(|l| l.1.0 < 6 && l.2 == Action::Hold));
    assert!(!by_ship(out).contains_key(&ShipId(9)));
}

/// Over a mail limit, the whole submission is refused: the action becomes
/// `Hold` and none of the letters is delivered (Protocol, "Mail").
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
        let sent = outbox.len();
        let sub = submit(&e, ShipId(0), Action::Declare, outbox);
        e.submit(ShipId(0), sub);
        let last = e.chart().log.last().map(|l| l.2);
        let out = e.finish_round();
        // How many letters from Ship 0 reached anybody.
        let delivered = out
            .iter()
            .filter_map(|o| match o {
                Outgoing::Ship(_, AdmiraltyToShip::RoundResult { inbox, .. }) => Some(inbox),
                _ => None,
            })
            .flatten()
            .filter(|d| d.from == ShipId(0))
            .count();
        if ok {
            assert_eq!(rejections(&out), vec![]);
            assert_eq!(last, Some(Action::Declare));
            assert_eq!(delivered, sent, "every letter within the limits is delivered");
        } else {
            assert_eq!(rejections(&out), vec![(ShipId(0), Rejection::MailRefused)]);
            assert_eq!(last, Some(Action::Hold), "the action goes too");
            assert_eq!(delivered, 0, "and so do all the letters, not only the bad one");
        }
    }
}

/// The reasons are the WG `MailRefused` ones (more cases in `mail_limits.rs`).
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

/// When the Chart refuses an action, its reason goes in the `RoundResult` and
/// the Ship plays `Hold`.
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

/// A Ship that sinks gets its `GameOver(Sunk)` at once, plays nothing more
/// this round, and is never opened again.
#[test]
fn a_sunk_ship_is_skipped_and_never_opened_again() {
    let mut e = engine(11, 10, TurnMode::Sequential);
    let order = e.begin_round();
    // Everybody bombards Ship 5 until it sinks; then its own turn is skipped.
    let mut out = Vec::new();
    let mut sunk_now = None;
    for &s in &order {
        let action = if s.0 == 5 {
            Action::Bombard { target: ShipId(0) }
        } else {
            Action::Bombard { target: ShipId(5) }
        };
        if e.open_for(s, 50, 100 + u64::from(s.0)).is_some() {
            let sub = submit(&e, s, action, Vec::new());
            let now = e.submit(s, sub);
            // The `GameOver` comes back from the very `submit` that sank it.
            if !now.is_empty() {
                assert!(sunk_now.is_none(), "only one sinking");
                sunk_now = Some(s);
            }
            out.extend(now);
        }
    }
    out.extend(e.finish_round());
    assert!(sunk_now.is_some(), "Ship 5 sank during somebody's submit");
    let m = by_ship(out);
    assert!(
        matches!(
            m[&ShipId(5)][..],
            [AdmiraltyToShip::GameOver {
                round: 1,
                reason: EndReason::Sunk,
                outcome: None,
            }]
        ),
        "Ship 5 gets one GameOver(Sunk), no outcome and no RoundResult: {:?}",
        m[&ShipId(5)]
    );
    for s in ShipId::ALL.into_iter().filter(|s| s.0 != 5) {
        assert!(
            matches!(m[&s][..], [AdmiraltyToShip::RoundResult { .. }]),
            "ship {} gets its RoundResult and no GameOver",
            s.0
        );
    }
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
    // The shooters after the sinking were refused by the Chart.
    let late: Vec<ShipId> = order
        .iter()
        .copied()
        .skip_while(|s| Some(*s) != sunk_now)
        .skip(1)
        .filter(|s| s.0 != 5)
        .collect();
    let got: Vec<(ShipId, Rejection)> = m
        .iter()
        .filter_map(|(s, msgs)| match msgs.first() {
            Some(AdmiraltyToShip::RoundResult {
                rejected: Some(reason), ..
            }) => Some((*s, *reason)),
            _ => None,
        })
        .collect();
    let mut late = late;
    late.sort();
    assert_eq!(
        got,
        late.into_iter()
            .map(|s| (s, Rejection::TargetHasSunk))
            .collect::<Vec<_>>()
    );
    let order2 = e.begin_round();
    assert!(!order2.contains(&ShipId(5)));
    assert!(e.open_for(ShipId(5), 50, 1).is_none());
    // A submission from the wreck is ignored and sends nothing.
    assert!(
        e.submit(ShipId(5), submit(&e, ShipId(5), Action::Hold, Vec::new()))
            .is_empty()
    );
}

#[test]
fn letters_carry_the_real_sender_and_undeliverable_ones_are_dropped() {
    let clue = Clue::Within {
        centre: Cell { q: 0, r: 0 },
        radius: 2,
    };
    let mut e = engine(5, 10, TurnMode::Simultaneous);
    let order = open_all(&mut e);
    for &s in &order {
        let outbox = match s.0 {
            // To Ship 2 with a Clue, to itself, and to an id that does not exist.
            1 => vec![
                Letter {
                    to: ShipId(2),
                    clues: vec![clue],
                    text: "go north".into(),
                },
                letter(1, "to myself"),
                letter(7, "to nobody"),
            ],
            3 => vec![letter(2, "hello")],
            _ => Vec::new(),
        };
        let sub = submit(&e, s, Action::Hold, outbox);
        e.submit(s, sub);
    }
    let m = by_ship(e.finish_round());
    let inbox_of = |s: u8| match m[&ShipId(s)].first() {
        Some(AdmiraltyToShip::RoundResult { inbox, .. }) => inbox.clone(),
        _ => panic!("ship {s} got no RoundResult"),
    };
    let to2 = inbox_of(2);
    assert_eq!(to2.len(), 2);
    assert!(to2.iter().all(|d| d.round == 1));
    // Letters arrive in conflict order of their senders; the sender is the
    // real one, stamped by the Admiralty, never written by the Ship.
    let mut senders: Vec<(u8, &str)> = to2.iter().map(|d| (d.from.0, d.text.as_str())).collect();
    senders.sort_unstable();
    assert_eq!(senders, [(1, "go north"), (3, "hello")]);
    assert_eq!(inbox_of(1), vec![], "a letter to oneself is dropped");
    // Only the delivered Clue reaches `Chart::learn`, for its recipient.
    assert_eq!(e.chart().learned, vec![(2, ShipId(2), vec![clue])]);
}

#[test]
fn a_letter_to_a_ship_sunk_this_round_is_dropped() {
    let mut e = engine(12, 10, TurnMode::Simultaneous);
    let order = open_all(&mut e);
    for &s in &order {
        let (action, outbox) = match s.0 {
            0 | 1 => (Action::Bombard { target: ShipId(4) }, Vec::new()),
            2 => (
                Action::Hold,
                vec![Letter {
                    to: ShipId(4),
                    clues: vec![Clue::Beyond {
                        centre: Cell { q: 0, r: 0 },
                        radius: 1,
                    }],
                    text: "too late".into(),
                }],
            ),
            _ => (Action::Hold, Vec::new()),
        };
        let sub = submit(&e, s, action, outbox);
        e.submit(s, sub);
    }
    let out = e.finish_round();
    assert!(e.chart().sunk.contains_key(&ShipId(4)), "Ship 4 sank this round");
    assert_eq!(e.chart().learned, vec![], "no Clue is learned by a wreck");
    for o in &out {
        if let Outgoing::Ship(_, AdmiraltyToShip::RoundResult { inbox, .. }) = o {
            assert_eq!(*inbox, vec![]);
        }
        if let Outgoing::Cartographer(admiralty::protocol::AdmiraltyToCartographer::State { letters, .. }) = o {
            assert_eq!(*letters, vec![], "the Cartographer is not told of a dropped letter");
        }
    }
}

/// After a correct declaration no more action is applied (Protocol,
/// "Conflict order"), but `advance_round` still closes the round.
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
    assert_eq!(e.begin_round(), vec![]);
}

/// The final `GameOver` carries the Chart's outcome.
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

/// At the round cap every Ship gets exactly one `GameOver(RoundCap)`.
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

#[test]
fn nothing_is_sent_after_the_game_is_over() {
    // Once over, the engine opens no round and every call produces nothing,
    // so no Ship can ever get a message after its `GameOver`.
    let mut e = engine(2, 1, TurnMode::Simultaneous);
    let order = open_all(&mut e);
    for &s in &order {
        e.submit(s, None);
    }
    e.finish_round();
    assert!(e.is_over());
    assert_eq!(e.begin_round(), vec![]);
    assert_eq!(e.round(), None);
    for s in ShipId::ALL {
        assert!(e.open_for(s, 50, 1).is_none());
        assert!(e.submit(s, None).is_empty());
    }
    assert!(e.finish_round().is_empty());
    assert_eq!(e.record().rounds.len(), 1, "no extra round is recorded");
}

#[test]
fn a_generation_error_is_reported_not_panicked() {
    // The fake refuses `round_cap == 0`.
    let err = E::start(1, &params(0, 50), TurnMode::Simultaneous).unwrap_err();
    assert!(matches!(err, admiralty::protocol::StartError::Generation(_)), "{err:?}");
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
        // Each round is recorded with the mode it was played in.
        for (i, r) in e.record().rounds.iter().enumerate() {
            let sequential = modes.get(i).copied().unwrap_or(false);
            prop_assert_eq!(r.mode, if sequential { TurnMode::Sequential } else { TurnMode::Simultaneous });
        }
        // The record holds only applied actions, in order, and matches the Chart's own log.
        let applied: Vec<(u32, ShipId, Action)> = e.record().rounds.iter().flat_map(|r| r.applied.iter().map(move |a| (r.round, a.ship, a.action))).collect();
        prop_assert_eq!(applied, e.chart().log.clone());
    }

    /// Simultaneous and Sequential apply the same actions in the same order.
    ///
    /// In the engine the mode only changes what is recorded: the difference
    /// between the modes (who is opened when) lives in the transport, which
    /// `broken_ships.rs` runs in both modes. This test guards the engine
    /// against ever starting to depend on the mode.
    #[test]
    fn modes_apply_in_the_same_order(seed: u64, script in prop::collection::vec(prop::array::uniform6(arb_sub()), 1..8)) {
        let a = play(seed, 20, &[false; 12], &script)?;
        let b = play(seed, 20, &[true; 12], &script)?;
        prop_assert_eq!(&a.chart().log, &b.chart().log);
    }
}
