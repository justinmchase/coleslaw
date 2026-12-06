//! Coleslaw compiler. Parsing and checking use the embedded Uffda grammar.
//! `compile` writes a Coleslaw AST. `run` interprets that AST into a Kith
//! scene and executes it.

pub mod check;
pub mod cli;
pub mod config;
pub mod embedded_grammar;
pub mod error;
pub mod execute;
pub mod interpret;
pub mod lower;
pub mod parse;
pub mod stdio;

pub use check::{check_file, check_source};
pub use config::{resolve_config, Input, Resolved};
pub use error::Error;
pub use interpret::OUTSIDE;
pub use parse::{
    embedded_declaration_urls, embedded_entry_url, parse_file, parse_source,
};
