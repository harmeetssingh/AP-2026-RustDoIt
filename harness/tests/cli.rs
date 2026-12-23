//! The command line: defaults, overrides and rejections, without playing anything.

use common::shared::TurnMode;
use harness::cli::{CliError, Command, Config, DEFAULT_SEED, parse};

fn run(args: &[&str]) -> Config {
    match parse(args.iter().copied()) {
        Ok(Command::Run(config)) => config,
        other => panic!("expected a configuration, got {other:?}"),
    }
}

#[test]
fn no_arguments_give_the_defaults() {
    assert_eq!(run(&[]), Config::default());
    assert_eq!(run(&[]).seed, DEFAULT_SEED);
    assert_eq!(run(&[]).mode, TurnMode::Simultaneous);
}

#[test]
fn every_option_overrides_its_default() {
    let config = run(&[
        "--seed",
        "7",
        "--mode",
        "Sequential",
        "--rounds",
        "3",
        "--deadline",
        "100",
        "--radius",
        "9",
        "--islands",
        "5",
    ]);
    assert_eq!(config.seed, 7);
    assert_eq!(config.mode, TurnMode::Sequential);
    assert_eq!(config.params.round_cap, 3);
    assert_eq!(config.params.round_deadline_ms, 100);
    assert_eq!(config.params.archipelago_radius, 9);
    assert_eq!(config.params.island_count, 5);
}

#[test]
fn seeds_may_be_hexadecimal_and_use_underscores() {
    assert_eq!(run(&["--seed", "0x52757374446F4974"]).seed, DEFAULT_SEED);
    assert_eq!(run(&["--seed", "0X2A"]).seed, 42);
    assert_eq!(run(&["--seed", "1_000"]).seed, 1000);
}

#[test]
fn help_wins_over_everything_else() {
    assert_eq!(parse(["--help"]), Ok(Command::Help));
    assert_eq!(parse(["--rounds", "many", "-h"]), Ok(Command::Help));
}

#[test]
fn rejects_unknown_missing_bad_and_repeated_options() {
    assert_eq!(parse(["--speed", "3"]), Err(CliError::UnknownFlag("--speed".into())));
    assert_eq!(parse(["--seed"]), Err(CliError::MissingValue("--seed")));
    assert_eq!(
        parse(["--rounds", "many"]),
        Err(CliError::BadValue {
            flag: "--rounds",
            value: "many".into()
        })
    );
    assert!(parse(["--mode", "fast"]).is_err());
    assert_eq!(
        parse(["--rounds", "1", "--rounds", "2"]),
        Err(CliError::DuplicateFlag("--rounds"))
    );
}
