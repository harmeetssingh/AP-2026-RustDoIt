//! The tests with a short 10ms deadline.
mod bench;

use bench::TestSea;
use common::shared::Round;

/// Long enough to reach the end of the match.
const LONG: Round = 200;

#[test]
fn short_deadline() {
    // Built in debug on purpose: `cargo test` without `--release`.
    let mut sea = TestSea::generate(1, 12);
    sea.deadline_ms = 10;
    assert_eq!(sea.play(LONG).late, 0, "late rounds with a 10 ms deadline");
}
