use crate::check::{checked_module, service_warnings};
use crate::error::Error;
use crate::execute;
use crate::interpret;
use crate::parse::parse_file;
use serde_json::{json, Value as Json};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Command {
    Parse {
        path: PathBuf,
    },
    Check {
        path: PathBuf,
    },
    Compile {
        path: PathBuf,
    },
    Run {
        path: PathBuf,
        arguments: Vec<String>,
    },
    Version,
}

pub struct RunResult {
    pub text: String,
    pub code: u8,
}

pub fn parse_args(args: &[String]) -> Result<Command, Error> {
    let mut args = args.iter().skip(1);
    let command = args.next().ok_or_else(|| {
        Error::new("usage: cslw <parse|check|compile|run> <file> | cslw --version")
    })?;
    match command.as_str() {
        "--version" | "-V" => Ok(Command::Version),
        "parse" | "check" | "compile" | "run" => {
            let path = args
                .next()
                .ok_or_else(|| Error::new(format!("usage: cslw {command} <file>")))?;
            let path = PathBuf::from(path);
            let arguments = args.cloned().collect::<Vec<_>>();
            Ok(match command.as_str() {
                "parse" => Command::Parse { path },
                "check" => Command::Check { path },
                "compile" => Command::Compile { path },
                "run" => Command::Run { path, arguments },
                _ => unreachable!(),
            })
        }
        "fmt" => Err(Error::new(
            "unknown command fmt; expected parse, check, compile, or run",
        )),
        other => Err(Error::new(format!(
            "unknown command {other}; expected parse, check, compile, or run"
        ))),
    }
}

pub fn run(command: Command) -> Result<RunResult, Error> {
    match command {
        Command::Version => Ok(RunResult {
            text: format!("{}\n", env!("CARGO_PKG_VERSION")),
            code: 0,
        }),
        Command::Parse { path } => {
            let tree = parse_file(&path)?;
            let text = serde_json::to_string_pretty(&tree)
                .map_err(|error| Error::new(error.to_string()))?;
            Ok(RunResult {
                text: format!("{text}\n"),
                code: 0,
            })
        }
        Command::Check { path } => {
            let module = checked_module(&path)?;
            warn_service_convention(&module);
            Ok(RunResult {
                text: "ok\n".into(),
                code: 0,
            })
        }
        Command::Compile { path } => compile_source(&path),
        Command::Run { path, arguments } => {
            let environment = std::env::vars().collect::<Vec<_>>();
            if looks_like_artifact(&path) {
                return run_artifact(&path, arguments, environment);
            }
            run_source(&path, arguments, environment)
        }
    }
}

fn warn_service_convention(module: &Json) {
    for warning in service_warnings(module) {
        eprintln!("warning: {warning}");
    }
}

/// Compile writes a versioned Coleslaw AST artifact. It does not lower to Kith.
fn compile_source(path: &Path) -> Result<RunResult, Error> {
    let module = checked_module(path)?;
    warn_service_convention(&module);
    let artifact = artifact_path(path);
    let document = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "module": module,
        "dependencies": []
    });
    let text =
        serde_json::to_string_pretty(&document).map_err(|error| Error::new(error.to_string()))?;
    std::fs::write(&artifact, format!("{text}\n"))
        .map_err(|error| Error::new(format!("cannot write {}: {error}", artifact.display())))?;
    Ok(RunResult {
        text: format!("{}\n", artifact.display()),
        code: 0,
    })
}

fn run_source(
    path: &Path,
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
) -> Result<RunResult, Error> {
    let module = checked_module(path)?;
    warn_service_convention(&module);
    run_module(&module, arguments, environment)
}

fn run_artifact(
    path: &Path,
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
) -> Result<RunResult, Error> {
    let value = read_artifact(path)?;
    run_document(&value, arguments, environment)
}

/// Interpret a checked Coleslaw module and execute the Kith scene.
///
/// This is the dynamic execute path shared by raw source, a precompiled
/// artifact, and a document from [`crate::embed::rust`].
pub fn run_module(
    module: &Json,
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
) -> Result<RunResult, Error> {
    let prepared = interpret::interpret(module)?;
    kith_runtime::interpreter::World::check(&prepared.program)
        .map_err(|error| Error::new(error.to_string()))?;
    let execution = execute::execute(prepared, module, arguments, environment)?;
    Ok(RunResult {
        text: execution.text,
        code: execution.code,
    })
}

/// Run a compiled Coleslaw artifact document.
///
/// `document` is the JSON object `cslw compile` writes, or the native value
/// from `native_declarations()`. The `version` must match this compiler. A
/// dependency with `present: false` is rejected. The `module` is then
/// interpreted and executed. Source is not parsed.
pub fn run_document(
    document: &Json,
    arguments: Vec<String>,
    environment: Vec<(String, String)>,
) -> Result<RunResult, Error> {
    let version = document.get("version").and_then(Json::as_str).unwrap_or("");
    if version != env!("CARGO_PKG_VERSION") {
        return Err(Error::new(format!(
            "incompatible artifact version {version}; expected {}",
            env!("CARGO_PKG_VERSION")
        )));
    }
    if let Some(dependencies) = document.get("dependencies").and_then(Json::as_array) {
        for dependency in dependencies {
            if dependency.get("present").and_then(Json::as_bool) == Some(false) {
                let specifier = dependency
                    .get("specifier")
                    .and_then(Json::as_str)
                    .unwrap_or("<unknown>");
                return Err(Error::new(format!("stale dependency {specifier}")));
            }
        }
    }
    let module = document.get("module").cloned().unwrap_or(Json::Null);
    if !module.is_object() {
        return Err(Error::new("artifact is missing a module"));
    }
    run_module(&module, arguments, environment)
}

fn artifact_path(source: &Path) -> PathBuf {
    let mut out = source.to_path_buf();
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("program.clsw");
    out.set_file_name(format!("{name}.ast"));
    out
}

fn looks_like_artifact(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension == "ast")
        || path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".clsw.ast"))
}

fn read_artifact(path: &Path) -> Result<Json, Error> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| Error::new(format!("cannot read {}: {error}", path.display())))?;
    decode_artifact(&text)
}

fn decode_artifact(text: &str) -> Result<Json, Error> {
    if let Ok(value) = serde_json::from_str::<Json>(text) {
        return Ok(value);
    }
    kith_runtime::codec::decode(text).map_err(|error| Error::new(error.to_string()))
}
