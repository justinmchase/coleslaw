//! Coleslaw compiler. Parsing and checking use the embedded Uffda grammar.
//! `compile` and `run` lower one counter program to a Kith scene and dispatch it.

pub mod check;
pub mod cli;
pub mod config;
pub mod error;
pub mod execute;
pub mod lower;
pub mod parse;

pub use check::{check_file, check_source};
pub use config::{resolve_config, Input, Resolved};
pub use error::Error;
pub use lower::OUTSIDE;
pub use parse::{parse_file, parse_source};
