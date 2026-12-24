//! The Cartographer of `--watch` is built from the same world as the game.

use admiralty::protocol::StartError;
use common::conformance::GenError;
use harness::GameChart;
use harness::cli::Config;
use harness::watch::cartographer;

#[test]
fn a_cartographer_is_built_for_the_default_game() {
    assert!(cartographer::<GameChart>(&Config::default()).is_ok());
}

#[test]
fn a_world_that_cannot_be_generated_gives_no_cartographer() {
    let mut config = Config::default();
    config.params.archipelago_radius = config.params.vision_range;
    assert_eq!(
        cartographer::<GameChart>(&config)
            .err()
            .map(|e| matches!(e, StartError::Generation(GenError::VisionRangeTooHigh))),
        Some(true)
    );
}
