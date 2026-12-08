//! Coleslaw compiler. Parsing uses an embedded Uffda grammar. `compile` writes
//! a Coleslaw AST. `run` interprets that AST into a Kith scene and executes it.
//!
//! # Compile, embed, run
//!
//! Three run modes are supported. Precompile and embed are optimizations.
//! Every parse, check, interpret, and execute API stays available at runtime,
//! and `cslw run` of a raw `.clsw` file stays supported.
//!
//! 1. **From source.** `cslw run file.clsw` parses and checks the source,
//!    interprets the Coleslaw AST, and executes the Kith scene.
//! 2. **From precompiled AST.** `cslw compile` writes `file.clsw.ast` (Coleslaw
//!    AST only; it does not lower to Kith). `cslw run file.clsw.ast` loads that
//!    artifact and does not parse the source again.
//! 3. **Fully embedded.** A host `build.rs` calls [`embed::rust`] on a directory
//!    of `.clsw.ast` artifacts. The generated Rust keeps the original artifact
//!    text and native document constructors. The host passes a native document
//!    to [`run_document`], which is the same interpret-and-execute path as
//!    `cslw run` of an artifact.
//!
//! Coleslaw's own `.uff` grammar is embedded at this crate's build with
//! `uffda_runtime::embed::rust` (original `.uff.ast` plus native
//! `ModuleDeclaration` values). That call does not enable Uffda's
//! `embed-languages` feature. Parsing `.clsw` does not load grammar packages.
//!
//! Expressions stay pure and synchronous. Side effects go through components.
//! Applications import services; they do not author them. A service is native
//! and embedded in the app runtime (`examples/service/native.rs`). An
//! application lowers to a Kith scene, a mode to a component, and a job to a
//! component inside that mode. A bound imported service lowers to its contract
//! and fulfilling component. The interpreter
//! does not special-case `@Log`, `@Write`, `@Err`, or `@ReadLine`. Stdio is
//! the Coleslaw standard service.
//!
//! See `docs/embedding.md` and [`embed`].

pub mod check;
pub mod cli;
pub mod config;
pub mod embed;
pub mod embedded_grammar;
pub mod error;
pub mod execute;
pub mod interpret;
pub mod lower;
pub mod parse;
pub mod stdio;

#[path = "../examples/service/native.rs"]
pub mod native_service;

pub use check::{check_file, check_source};
pub use cli::{run_document, run_module};
pub use config::{resolve_config, Input, Resolved};
pub use error::Error;
pub use interpret::OUTSIDE;
pub use parse::{embedded_declaration_urls, embedded_entry_url, parse_file, parse_source};
