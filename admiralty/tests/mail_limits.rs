//! Mail limits : at most 3 letters, 4 Clues and 256
//! characters per letter, checked at and just past each limit. Text is counted
//! in characters, so multi-byte text gets its own cases.

mod fake;

use admiralty::protocol::{Letter, MAX_CHARS, MAX_CLUES, MAX_LETTERS, MailRefused, check_mail, mail_within_limits};
use common::clues::Clue;
use common::geometry::Cell;
use common::shared::ShipId;

const ORIGIN: Cell = Cell { q: 0, r: 0 };

fn clue() -> Clue {
    Clue::Within {
        centre: ORIGIN,
        radius: 1,
    }
}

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
