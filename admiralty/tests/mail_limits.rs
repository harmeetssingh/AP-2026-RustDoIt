//! Mail limit: at most 3 letters, 4 Clues and 256
//! characters per letter, checked at and just past each limit. Text is counted
//! in characters (Unicode scalar values), not bytes, so multi-byte text gets
//! its own cases. When several limits are broken, the reason reported is the
//! first one found: letters, then, letter by letter, Clues and characters.
//!
//! Only `check_mail` is tested here; what the engine does with a refused
//! outbox (the whole submission goes) is in `rounds.rs`.

use admiralty::protocol::{Letter, MAX_CHARS, MAX_CLUES, MAX_LETTERS, MailRefused, check_mail, mail_within_limits};
use common::clues::Clue;
use common::geometry::Cell;
use common::shared::ShipId;

const ORIGIN: Cell = Cell { q: 0, r: 0 };

/// Any Clue: the limits only count them.
fn clue() -> Clue {
    Clue::Within {
        centre: ORIGIN,
        radius: 1,
    }
}

/// A letter to Ship 1 with `clues` Clues and the given text.
fn letter(clues: usize, text: &str) -> Letter {
    Letter {
        to: ShipId(1),
        clues: vec![clue(); clues],
        text: text.to_owned(),
    }
}

#[test]
fn limits_are_three_letters_four_clues_256_chars() {
    assert_eq!((MAX_LETTERS, MAX_CLUES, MAX_CHARS), (3, 4, 256));
}

#[test]
fn empty_outbox_and_empty_letter_are_allowed() {
    assert!(mail_within_limits(&[]));
    assert!(mail_within_limits(&[letter(0, "")]));
}

#[test]
fn every_limit_at_once_is_allowed() {
    let full = vec![letter(MAX_CLUES, &"a".repeat(MAX_CHARS)); MAX_LETTERS];
    assert_eq!(check_mail(&full), Ok(()));
}

#[test]
fn one_letter_too_many_is_too_much_messages() {
    assert_eq!(
        check_mail(&vec![letter(0, ""); MAX_LETTERS + 1]),
        Err(MailRefused::TooMuchMessages)
    );
}

#[test]
fn one_clue_too_many_is_too_much_clues() {
    assert_eq!(check_mail(&[letter(MAX_CLUES + 1, "")]), Err(MailRefused::TooMuchClues));
}

#[test]
fn one_char_too_many_is_too_much_characters() {
    assert_eq!(
        check_mail(&[letter(0, &"a".repeat(MAX_CHARS + 1))]),
        Err(MailRefused::TooMuchCharacters)
    );
}

#[test]
fn multi_byte_chars_count_once() {
    assert!(mail_within_limits(&[letter(0, &"è".repeat(MAX_CHARS))]));
    assert!(!mail_within_limits(&[letter(0, &"è".repeat(MAX_CHARS + 1))]));
    assert!(mail_within_limits(&[letter(0, &"🦀".repeat(MAX_CHARS))]));
}

// "é" written as "e" + combining accent is two `char`s: the limit counts
// `char`s, not what a human sees as one letter.
#[test]
fn combining_marks_count_as_separate_chars() {
    let pair = "e\u{301}";
    assert!(mail_within_limits(&[letter(0, &pair.repeat(MAX_CHARS / 2))]));
    assert!(!mail_within_limits(&[letter(0, &pair.repeat(MAX_CHARS / 2 + 1))]));
}

#[test]
fn a_bad_last_letter_is_still_found() {
    let outbox = [letter(0, ""), letter(0, ""), letter(0, &"a".repeat(MAX_CHARS + 1))];
    assert_eq!(check_mail(&outbox), Err(MailRefused::TooMuchCharacters));
}

#[test]
fn too_many_letters_wins_over_a_bad_letter() {
    let outbox = vec![letter(MAX_CLUES + 1, ""); MAX_LETTERS + 1];
    assert_eq!(check_mail(&outbox), Err(MailRefused::TooMuchMessages));
}

#[test]
fn in_one_letter_clues_are_checked_before_characters() {
    assert_eq!(
        check_mail(&[letter(MAX_CLUES + 1, &"a".repeat(MAX_CHARS + 1))]),
        Err(MailRefused::TooMuchClues)
    );
}

#[test]
fn the_first_bad_letter_gives_the_reason() {
    // Letter 1 has too many characters, letter 2 too many Clues: the first wins.
    let outbox = [letter(0, &"a".repeat(MAX_CHARS + 1)), letter(MAX_CLUES + 1, "")];
    assert_eq!(check_mail(&outbox), Err(MailRefused::TooMuchCharacters));
    let outbox = [letter(MAX_CLUES + 1, ""), letter(0, &"a".repeat(MAX_CHARS + 1))];
    assert_eq!(check_mail(&outbox), Err(MailRefused::TooMuchClues));
}

#[test]
fn a_huge_outbox_or_text_is_refused_without_trouble() {
    // Hostile input: a megabyte of text, or a thousand letters.
    assert_eq!(
        check_mail(&[letter(0, &"x".repeat(1 << 20))]),
        Err(MailRefused::TooMuchCharacters)
    );
    assert_eq!(
        check_mail(&vec![letter(0, ""); 1_000]),
        Err(MailRefused::TooMuchMessages)
    );
}

#[test]
fn the_recipient_is_not_a_mail_limit() {
    // A letter to oneself or to an id that does not exist passes the limits:
    // it is dropped later, at delivery (see `rounds.rs`), not refused here.
    let mut odd = letter(0, "hi");
    odd.to = ShipId(200);
    let mut own = letter(0, "hi");
    own.to = ShipId(0);
    assert_eq!(check_mail(&[odd, own]), Ok(()));
}

#[test]
fn mail_within_limits_agrees_with_check_mail() {
    let cases = [
        vec![],
        vec![letter(MAX_CLUES, "ok")],
        vec![letter(MAX_CLUES + 1, "")],
        vec![letter(0, &"a".repeat(MAX_CHARS + 1))],
        vec![letter(0, ""); MAX_LETTERS + 1],
    ];
    for outbox in cases {
        assert_eq!(mail_within_limits(&outbox), check_mail(&outbox).is_ok());
    }
}
