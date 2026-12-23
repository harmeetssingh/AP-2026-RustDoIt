//! What the binary prints and returns, through `harness::execute`.

mod support;

use harness::GameChart;
use harness::exit;

use support::holders;

/// Runs `execute` with six holders; returns the code, stdout and stderr.
fn execute(args: &[&str]) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = harness::execute::<GameChart, _, _, _, _>(args.iter().copied(), holders, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).expect("utf-8"),
        String::from_utf8(err).expect("utf-8"),
    )
}

#[test]
fn help_prints_the_usage() {
    let (code, out, err) = execute(&["--help"]);
    assert_eq!(code, exit::OK);
    assert!(out.starts_with("usage: rustdoit-harness"));
    assert_eq!(err, "");
}

#[test]
fn a_bad_command_line_plays_nothing() {
    let (code, out, err) = execute(&["--rounds", "many"]);
    assert_eq!(code, exit::BAD_COMMAND_LINE);
    assert_eq!(out, "");
    assert!(err.contains("invalid value `many` for `--rounds`"));
    assert!(err.contains("usage:"));
}

#[test]
fn a_world_that_cannot_be_generated_is_reported() {
    let (code, out, err) = execute(&["--radius", "2"]);
    assert_eq!(code, exit::START_FAILED);
    assert_eq!(out, "");
    assert!(err.contains("generation failed"), "stderr: {err}");
}

#[test]
fn a_game_prints_its_outcome() {
    let (code, out, err) = execute(&["--rounds", "3", "--deadline", "100", "--seed", "7"]);
    assert_eq!(code, exit::OK, "stderr: {err}");
    assert!(out.starts_with("rounds played: 3\nround cap reached"), "stdout: {out}");
}

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("rustdoit-harness-{}-{name}", std::process::id()))
}

#[test]
fn a_record_is_written_to_the_given_path() {
    let path = temp_path("record.txt");
    let text = path.to_string_lossy().into_owned();
    let (code, out, err) = execute(&[
        "--rounds",
        "3",
        "--deadline",
        "100",
        "--seed",
        "7",
        "--record",
        &text,
        "--verify-replay",
    ]);
    let record = std::fs::read_to_string(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(code, exit::OK, "stderr: {err}");
    assert!(out.ends_with("replay: matches\n"), "stdout: {out}");
    let record = record.expect("the record was written");
    assert!(record.contains("seed: 7"));
    assert_eq!(record.matches("RoundRecord").count(), 3);
}

#[test]
fn a_record_that_cannot_be_written_still_prints_the_outcome() {
    let dir = temp_path("dir");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let text = dir.to_string_lossy().into_owned();
    let (code, out, err) = execute(&["--rounds", "1", "--record", &text]);
    let _ = std::fs::remove_dir(&dir);
    assert_eq!(code, exit::RECORD_FAILED);
    assert!(out.starts_with("rounds played: 1"), "stdout: {out}");
    assert!(err.contains("cannot write the record"), "stderr: {err}");
}
