//! Entry point for `rustdoit-harness`: one game with La Ciurma in the six slots.

#![deny(unsafe_code)]
#![deny(clippy::pedantic)]

use std::process::ExitCode;

use harness::GameChart;
use harness::fleet::fleet;

fn main() -> ExitCode {
    // default to errors only so rejections show up; use RUST_LOG for more detail
    if let Err(e) = logging::init("error") {
        eprintln!("warning: logging disabled: {e}");
    }
    let code = harness::execute::<GameChart, _, _, _, _>(
        std::env::args().skip(1),
        fleet,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    ExitCode::from(code)
}
