//! Game configuration and the command line that sets it. Parsing does no I/O.

use std::fmt;
use std::path::PathBuf;

use common::shared::{Params, Seed, TurnMode};

/// The default game seed: the ASCII bytes of `RustDoIt`, fixed so bare runs are reproducible.
pub const DEFAULT_SEED: Seed = 0x5275_7374_446F_4974;

/// The help text, printed for `--help` and after a bad command line.
pub const USAGE: &str = "\
usage: rustdoit-harness [options]

--seed <n>        game seed, decimal or 0x-hex (default 0x52757374446F4974, \"RustDoIt\")
--mode <m>        sequential | simultaneous (default simultaneous)
--rounds <n>      round cap (default 200)
--deadline <ms>   round deadline in milliseconds (default 500)
--radius <n>      archipelago radius (default 12)
--islands <n>     number of Islands, hence of Clues (default 8)
--record <path>   write the game record there (it holds the seed)
--verify-replay   replay the game on a fresh Chart and compare the reports
--watch           show the game in the Cartographer (commands on stdin, `help` lists them)
--help            print this message";

/// The settings of one game. Its defaults are the WG defaults of [`Params`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Config {
    /// The game seed: the same seed and settings give the same game.
    pub seed: Seed,
    /// How Ships act within a round.
    pub mode: TurnMode,
    /// The size and length of the game.
    pub params: Params,
    /// Whether to replay the finished game from its record and compare.
    pub verify_replay: bool,
    /// Where to write the game record, if anywhere.
    pub record: Option<PathBuf>,
    /// Whether to show the game in the Cartographer.
    pub watch: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            seed: DEFAULT_SEED,
            mode: TurnMode::Simultaneous,
            params: Params::default(),
            verify_replay: false,
            record: None,
            watch: false,
        }
    }
}

/// What the command line asks for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    /// Play one game with this configuration.
    Run(Config),
    /// Print [`USAGE`] and stop.
    Help,
}

/// Why a command line was rejected.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CliError {
    /// An argument that is not a known option.
    UnknownFlag(String),
    /// An option at the end of the line, without its value.
    MissingValue(&'static str),
    /// A value that the option does not accept.
    BadValue {
        /// The option.
        flag: &'static str,
        /// The rejected value.
        value: String,
    },
    /// An option given twice.
    DuplicateFlag(&'static str),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::UnknownFlag(flag) => write!(f, "unknown option `{flag}`"),
            CliError::MissingValue(flag) => write!(f, "`{flag}` needs a value"),
            CliError::BadValue { flag, value } => write!(f, "invalid value `{value}` for `{flag}`"),
            CliError::DuplicateFlag(flag) => write!(f, "`{flag}` given twice"),
        }
    }
}

impl std::error::Error for CliError {}

// (option, takes a value)
const FLAGS: [(&str, bool); 9] = [
    ("--seed", true),
    ("--mode", true),
    ("--rounds", true),
    ("--deadline", true),
    ("--radius", true),
    ("--islands", true),
    ("--record", true),
    ("--verify-replay", false),
    ("--watch", false),
];

/// Parses the arguments after the program name.
///
/// `--help` or `-h` anywhere wins over every other argument, even a bad one.
/// Otherwise the line is read left to right and stops at the first problem.
///
/// # Errors
/// Returns the first [`CliError`] found: an unknown option, a missing or
/// invalid value, or an option given twice.
pub fn parse<I, S>(args: I) -> Result<Command, CliError>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let args: Vec<String> = args.into_iter().map(Into::into).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        return Ok(Command::Help);
    }
    let mut config = Config::default();
    let mut seen: Vec<&'static str> = Vec::new();
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let Some(&(flag, takes_value)) = FLAGS.iter().find(|(name, _)| *name == arg) else {
            return Err(CliError::UnknownFlag(arg));
        };
        if seen.contains(&flag) {
            return Err(CliError::DuplicateFlag(flag));
        }
        seen.push(flag);
        if !takes_value {
            match flag {
                "--watch" => config.watch = true,
                _ => config.verify_replay = true,
            }
            continue;
        }
        let value = it.next().ok_or(CliError::MissingValue(flag))?;
        let bad = || CliError::BadValue {
            flag,
            value: value.clone(),
        };
        match flag {
            "--seed" => config.seed = parse_seed(&value).ok_or_else(bad)?,
            "--mode" => config.mode = parse_mode(&value).ok_or_else(bad)?,
            "--rounds" => config.params.round_cap = value.parse().map_err(|_| bad())?,
            "--deadline" => config.params.round_deadline_ms = value.parse().map_err(|_| bad())?,
            "--radius" => config.params.archipelago_radius = value.parse().map_err(|_| bad())?,
            "--islands" => config.params.island_count = value.parse().map_err(|_| bad())?,
            "--record" => config.record = Some(PathBuf::from(value)),
            // "--verify-replay" takes no value and was handled above
            _ => {}
        }
    }
    Ok(Command::Run(config))
}

// decimal, or hexadecimal with a 0x prefix; underscores are ignored
fn parse_seed(text: &str) -> Option<Seed> {
    let clean: String = text.chars().filter(|c| *c != '_').collect();
    match clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
        Some(hex) => Seed::from_str_radix(hex, 16).ok(),
        None => clean.parse().ok(),
    }
}

fn parse_mode(text: &str) -> Option<TurnMode> {
    match text.to_ascii_lowercase().as_str() {
        "sequential" => Some(TurnMode::Sequential),
        "simultaneous" => Some(TurnMode::Simultaneous),
        _ => None,
    }
}
