//! Embed compiled Coleslaw AST into a host Rust crate at build time.
//!
//! This is the **embed** step of compile → embed → run. It is an optimization
//! beside run-from-source and run-from-precompiled-AST. Those paths stay.
//! See the [crate root](crate) and `docs/embedding.md`.
//!
//! # When to use this
//!
//! 1. **Compile:** `cslw compile <file.clsw>` writes a versioned `.clsw.ast`
//!    artifact (Coleslaw AST, not a Kith program).
//! 2. **Embed:** in the host `build.rs`, depend on `cslw` as a build-dependency
//!    and call [`rust`].
//! 3. **Run:** `include!` the generated file and pass the native document to
//!    [`crate::run_document`]. That interprets the Coleslaw module into a Kith
//!    scene and executes it. The same function runs a precompiled artifact.
//!    `cslw run file.clsw` still parses raw source.
//!
//! # What the generated Rust contains
//!
//! - **`DECLARATIONS`**: original `.clsw.ast` text via `include_str!`
//!   (logical `.clsw` path → artifact text).
//! - **`native_declarations()`** / **`native_declaration_N()`**: the artifact
//!   document as `serde_json::Value`, built without `serde_json::from_str`.
//!
//! The document's `module` field is the Coleslaw AST. [`crate::run_document`]
//! checks `version` and `dependencies`, then interprets and executes that
//! module. Application jobs write through the Coleslaw Stdio service to the
//! process standard streams. `RunResult.text` is empty for that path.
//!
//! # Example (`build.rs`)
//!
//! ```rust,ignore
//! fn main() {
//!     let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap())
//!         .join("programs.rs");
//!     cslw::embed::rust(cslw::embed::Rust {
//!         artifact_root: "artifacts".into(), // directory of `.clsw.ast`
//!         authored_root: None,
//!         logical_root: "examples".into(),
//!         out_file: out,
//!     })
//!     .expect("embed Coleslaw AST");
//! }
//! ```
//!
//! Then in the host:
//!
//! ```rust,ignore
//! include!(concat!(env!("OUT_DIR"), "/programs.rs"));
//!
//! let (logical, document) = native_declarations().into_iter().next().unwrap();
//! let result = cslw::run_document(&document, vec!["job".into(), "hello".into()], vec![])?;
//! let _ = (logical, result);
//! ```

use serde_json::Value as Json;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Inputs for [`rust`]: compiled `.clsw.ast` on disk → host Rust source.
///
/// Point [`Self::artifact_root`] at the directory of artifacts `cslw compile`
/// wrote (files ending in `.clsw.ast` only). [`Self::out_file`] is usually
/// `OUT_DIR/programs.rs` for a later `include!`.
pub struct Rust {
    /// Directory tree of `*.clsw.ast` files (`cslw compile` output).
    pub artifact_root: PathBuf,
    /// When set, every `.clsw` under this tree must have a matching artifact
    /// and every artifact must correspond to an authored `.clsw`.
    pub authored_root: Option<PathBuf>,
    /// Logical path prefix without a trailing slash, e.g. `examples`.
    pub logical_root: String,
    /// Destination `.rs` path (typically under `OUT_DIR`).
    pub out_file: PathBuf,
}

/// Failure embedding a Coleslaw AST artifact into Rust source.
#[derive(Debug)]
pub enum Error {
    /// Filesystem failure while reading artifacts or writing the output file.
    Io(io::Error),
    /// Missing artifacts, invalid JSON, or a document that is not a module artifact.
    Message(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Message(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Write Rust source that embeds compiled `.clsw.ast` artifacts and native documents.
///
/// # Preconditions
///
/// - [`Rust::artifact_root`] contains one or more **`.clsw.ast`** artifacts from
///   **`cslw compile`**. Each artifact is a JSON object with a `module` object.
/// - This does not replace compile-to-disk.
///
/// # Output
///
/// On success, [`Rust::out_file`] contains `DECLARATIONS` (original artifact
/// text) and `native_declarations()` (native `serde_json::Value` constructors).
pub fn rust(request: Rust) -> Result<(), Error> {
    println!("cargo:rerun-if-changed={}", request.artifact_root.display());
    let files = files_with_suffix(&request.artifact_root, ".clsw.ast").map_err(|error| {
        Error::Message(format!(
            "Cannot embed compiled Coleslaw artifacts from {}: {error}. Run `cslw compile` first.",
            request.artifact_root.display()
        ))
    })?;
    if files.is_empty() {
        return Err(Error::Message(format!(
            "No compiled `.clsw.ast` artifacts under {}. JSON is not an embedding fallback.",
            request.artifact_root.display()
        )));
    }

    if let Some(authored_root) = &request.authored_root {
        println!("cargo:rerun-if-changed={}", authored_root.display());
        let authored = files_with_suffix(authored_root, ".clsw")?;
        for source in &authored {
            let relative = source.strip_prefix(authored_root).map_err(|_| {
                Error::Message(format!(
                    "authored path {} escapes {}",
                    source.display(),
                    authored_root.display()
                ))
            })?;
            let expected = artifact_for_source(&request.artifact_root, relative);
            if !files.contains(&expected) {
                return Err(Error::Message(format!(
                    "Incomplete Coleslaw artifacts: {} is missing.",
                    expected.display()
                )));
            }
        }
        if files.len() != authored.len() {
            return Err(Error::Message(
                "Compiled artifact tree contains stale entries not present in authored sources"
                    .into(),
            ));
        }
    }

    let logical_root = request.logical_root.trim_end_matches('/');
    let mut modules = Vec::new();
    for file in &files {
        let relative = file
            .strip_prefix(&request.artifact_root)
            .map_err(|_| {
                Error::Message(format!(
                    "artifact {} escapes {}",
                    file.display(),
                    request.artifact_root.display()
                ))
            })?
            .to_str()
            .ok_or_else(|| Error::Message("Non-UTF-8 Coleslaw artifact path".into()))?
            .replace('\\', "/");
        let stem = relative.strip_suffix(".ast").ok_or_else(|| {
            Error::Message(format!("{} is not a .clsw.ast artifact", file.display()))
        })?;
        let logical = if logical_root.is_empty() {
            stem.to_string()
        } else {
            format!("{logical_root}/{stem}")
        };
        let text = fs::read_to_string(file)?;
        let document: Json = serde_json::from_str(&text).map_err(|error| {
            Error::Message(format!(
                "{}: invalid JSON artifact: {error}",
                file.display()
            ))
        })?;
        let module = document.get("module").ok_or_else(|| {
            Error::Message(format!("{}: artifact is missing a module", file.display()))
        })?;
        if !module.is_object() {
            return Err(Error::Message(format!(
                "{}: artifact module must be an object",
                file.display()
            )));
        }
        let absolute = file.canonicalize()?;
        let absolute = absolute
            .to_str()
            .ok_or_else(|| Error::Message("Non-UTF-8 artifact path".into()))?
            .replace('\\', "/");
        modules.push(ModuleEmit {
            logical,
            absolute,
            document,
        });
    }

    let mut source = String::new();
    source.push_str("// @generated by cslw::embed::rust — do not edit.\n");
    source.push_str("#[allow(clippy::all, dead_code, unused_imports)]\n");
    source.push_str("/// Original `.clsw.ast` artifact text (logical path, JSON).\n");
    source.push_str("pub const DECLARATIONS: &[(&str, &str)] = &[\n");
    for module in &modules {
        source.push_str(&format!(
            "    ({:?}, include_str!({:?})),\n",
            module.logical, module.absolute
        ));
    }
    source.push_str("];\n\n");
    source.push_str("/// Native Coleslaw artifact documents for each embedded AST.\n");
    source.push_str("pub fn native_declarations() -> Vec<(&'static str, serde_json::Value)> {\n");
    source.push_str("    vec![\n");
    for (index, module) in modules.iter().enumerate() {
        source.push_str(&format!(
            "        ({:?}, native_declaration_{index}()),\n",
            module.logical
        ));
    }
    source.push_str("    ]\n}\n\n");
    for (index, module) in modules.iter().enumerate() {
        source.push_str(&format!(
            "fn native_declaration_{index}() -> serde_json::Value {{\n    {}\n}}\n\n",
            emit_value(&module.document)
        ));
    }

    if let Some(parent) = request.out_file.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&request.out_file, source)?;
    Ok(())
}

struct ModuleEmit {
    logical: String,
    absolute: String,
    document: Json,
}

fn emit_value(value: &Json) -> String {
    match value {
        Json::Null => "serde_json::Value::Null".into(),
        Json::Bool(value) => format!("serde_json::Value::Bool({value})"),
        Json::Number(value) => emit_number(value),
        Json::String(value) => {
            format!("serde_json::Value::String(String::from({value:?}))")
        }
        Json::Array(items) => {
            let inner = items.iter().map(emit_value).collect::<Vec<_>>().join(", ");
            format!("serde_json::Value::Array(vec![{inner}])")
        }
        Json::Object(entries) => {
            let mut source = String::from(
                "serde_json::Value::Object({ let mut object = serde_json::Map::new(); ",
            );
            for (key, value) in entries {
                source.push_str(&format!(
                    "object.insert({key:?}.to_string(), {}); ",
                    emit_value(value)
                ));
            }
            source.push_str("object })");
            source
        }
    }
}

fn emit_number(value: &serde_json::Number) -> String {
    if let Some(value) = value.as_i64() {
        format!("serde_json::Value::Number(serde_json::Number::from({value}i64))")
    } else if let Some(value) = value.as_u64() {
        format!("serde_json::Value::Number(serde_json::Number::from({value}u64))")
    } else {
        let value = value.as_f64().unwrap_or(f64::NAN);
        format!(
            "serde_json::Value::Number(serde_json::Number::from_f64({value:?}).expect(\"embedded number\"))"
        )
    }
}

fn artifact_for_source(artifact_root: &Path, relative_source: &Path) -> PathBuf {
    let mut expected = artifact_root.join(relative_source);
    let name = expected
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    expected.set_file_name(format!("{name}.ast"));
    expected
}

fn files_with_suffix(directory: &Path, suffix: &str) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if !directory.exists() {
        return Ok(files);
    }
    let mut pending = vec![directory.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                pending.push(entry.path());
            } else if file_type.is_file() && entry.file_name().to_string_lossy().ends_with(suffix) {
                // `.clsw` sources also end in a suffix we might scan separately.
                // `.clsw.ast` ends with `.clsw` only when the suffix is `.clsw`
                // and the name does not continue. Require the suffix to be the
                // file's ending, which `ends_with` already does. Skip `.clsw.ast`
                // when scanning authored `.clsw` sources.
                if suffix == ".clsw" && entry.file_name().to_string_lossy().ends_with(".clsw.ast") {
                    continue;
                }
                files.push(entry.path());
            }
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "cslw-embed-{name}-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    // req:compiler-006
    fn req_compiler_006_embed_rust_keeps_original_ast_and_native_document() {
        let root = scratch("ast");
        let artifacts = root.join("artifacts");
        fs::create_dir_all(&artifacts).unwrap();
        let document = json!({
            "version": "0.1.0",
            "module": { "kind": "module", "name": "Hello" },
            "dependencies": []
        });
        let text = format!("{document}\n");
        fs::write(artifacts.join("hello.clsw.ast"), &text).unwrap();
        let out = root.join("programs.rs");
        rust(Rust {
            artifact_root: artifacts,
            authored_root: None,
            logical_root: "examples".into(),
            out_file: out.clone(),
        })
        .unwrap();
        let generated = fs::read_to_string(&out).unwrap();
        assert!(generated.contains("pub const DECLARATIONS"));
        assert!(generated.contains("include_str!"));
        assert!(generated.contains("examples/hello.clsw"));
        assert!(generated.contains("fn native_declarations()"));
        assert!(generated.contains("fn native_declaration_0()"));
        assert!(generated.contains("serde_json::Value::Object"));
        assert!(generated.contains("Hello"));
        assert!(
            !generated.contains("serde_json::from_str"),
            "native constructors must not parse JSON at the call site:\n{generated}"
        );
        assert!(!generated.contains(".kith"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    // req:compiler-006
    fn req_compiler_006_embed_rust_rejects_empty_and_json_only_trees() {
        let root = scratch("empty");
        let err = rust(Rust {
            artifact_root: root.clone(),
            authored_root: None,
            logical_root: String::new(),
            out_file: root.join("out.rs"),
        })
        .unwrap_err()
        .to_string();
        assert!(err.contains(".clsw.ast"), "{err}");
        fs::write(root.join("hello.clsw.ast.json"), "{}").unwrap();
        let err = rust(Rust {
            artifact_root: root.clone(),
            authored_root: None,
            logical_root: String::new(),
            out_file: root.join("out.rs"),
        })
        .unwrap_err()
        .to_string();
        assert!(err.contains(".clsw.ast"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    // req:compiler-006
    fn req_compiler_006_embed_rust_rejects_a_stale_authored_tree() {
        let root = scratch("stale");
        let artifacts = root.join("artifacts");
        let sources = root.join("src");
        fs::create_dir_all(&artifacts).unwrap();
        fs::create_dir_all(&sources).unwrap();
        fs::write(sources.join("hello.clsw"), "export application Hello {}\n").unwrap();
        fs::write(sources.join("other.clsw"), "export application Other {}\n").unwrap();
        let document =
            "{\"version\":\"0.1.0\",\"module\":{\"kind\":\"module\"},\"dependencies\":[]}\n";
        fs::write(artifacts.join("hello.clsw.ast"), document).unwrap();
        let err = rust(Rust {
            artifact_root: artifacts,
            authored_root: Some(sources),
            logical_root: String::new(),
            out_file: root.join("out.rs"),
        })
        .unwrap_err()
        .to_string();
        assert!(err.contains("missing") || err.contains("stale"), "{err}");
        let _ = fs::remove_dir_all(&root);
    }
}
