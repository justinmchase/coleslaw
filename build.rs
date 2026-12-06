//! Compile Coleslaw's `.uff` grammar with the published `uffda` CLI, link the
//! declaration closure once, and embed it with `uffda_runtime::embed::rust`.
//!
//! The generated Rust keeps each original `.uff.ast` record and a native
//! `ModuleDeclaration` constructor. Link tables are emitted beside that file so
//! parsing a `.clsw` file does not load packages, read the lockfile, apply the
//! import map, or call `Resolver::load_graph`.
//!
//! `CompiledModuleGraph::compile` stays a runtime step.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use uffda_runtime::resolver::graph::{MemberKind, ModuleMember, ResolvedModule};
use uffda_runtime::resolver::packages::{JsrPackages, Lockfile};
use uffda_runtime::resolver::{decode_artifact, Resolver};
use url::Url;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    for relative in [
        "src/grammar/application.uff",
        "src/grammar/domain.uff",
        "uffda.jsonc",
        "uffda.lock",
    ] {
        println!(
            "cargo:rerun-if-changed={}",
            manifest.join(relative).display()
        );
    }

    let ast_dir = manifest.join("bin/ast");
    if ast_dir.exists() {
        std::fs::remove_dir_all(&ast_dir).expect("clear previous Coleslaw grammar artifacts");
    }

    let output = Command::new("uffda")
        .current_dir(&manifest)
        .args([
            "compile",
            "--config",
            "uffda.jsonc",
            "src/grammar/application.uff",
            "src/grammar/domain.uff",
        ])
        .output()
        .unwrap_or_else(|error| {
            panic!("cslw build requires a released uffda CLI on PATH ({error})")
        });
    if !output.status.success() {
        panic!(
            "uffda compile failed while embedding the Coleslaw grammar\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let artifact_root = if has_ast(&ast_dir) {
        ast_dir
    } else {
        manifest.join("bin")
    };
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    embed_closure(&manifest, &artifact_root, &out_dir);
}

fn embed_closure(manifest: &Path, artifact_root: &Path, out_dir: &Path) {
    let builtin = Url::parse("file:///coleslaw/builtin/").expect("builtin root");
    let mut resolver = Resolver::new(manifest.to_path_buf(), manifest.join("bin"))
        .expect("open Coleslaw grammar resolver");

    let mut local_files = Vec::new();
    collect_ast(artifact_root, &mut local_files);
    local_files.sort();
    if local_files.is_empty() {
        panic!(
            "No compiled Coleslaw .uff.ast under {}",
            artifact_root.display()
        );
    }

    let mut originals = HashMap::new();
    let mut entry = None;
    for file in &local_files {
        let relative = file
            .strip_prefix(artifact_root)
            .expect("artifact under root")
            .to_str()
            .expect("utf-8 artifact path")
            .replace('\\', "/");
        let stem = relative.strip_suffix(".uff.ast").expect(".uff.ast suffix");
        let logical = format!("{stem}.uff");
        let url = builtin.join(&logical).expect("join logical grammar path");
        let text = std::fs::read_to_string(file).expect("read local grammar artifact");
        let declaration =
            decode_artifact(&url, ".uff.ast", &text).expect("decode local grammar artifact");
        if logical.ends_with("application.uff") {
            entry = Some(url.clone());
        }
        originals.insert(url.clone(), file.clone());
        resolver.insert_declaration(url, declaration);
    }
    let entry = entry.expect("Coleslaw application.uff artifact missing");

    let lock = Lockfile::load(manifest.join("uffda.lock")).unwrap_or_else(|_| Lockfile::memory());
    let packages = JsrPackages::standard(lock).expect("open JSR packages for grammar resolve");
    resolver.set_packages(packages);
    resolver
        .set_import_map(import_map(manifest))
        .expect("apply uffda.jsonc import map");

    let graph = resolver
        .load_graph(&entry)
        .unwrap_or_else(|error| panic!("resolve Coleslaw grammar closure: {error}"));

    let staging = out_dir.join("grammar-embed");
    std::fs::create_dir_all(&staging).expect("create grammar embed staging");

    let mut urls: Vec<_> = graph.modules.keys().cloned().collect();
    urls.sort_by(|left, right| left.as_str().cmp(right.as_str()));

    let mut staged = Vec::new();
    let mut linked = Vec::new();
    for (index, url) in urls.iter().enumerate() {
        let module = &graph.modules[url];
        let stem = format!("m{index:04}_{}", slug(url.as_str()));
        let file_name = format!("{stem}.uff.ast");
        let path = staging.join(&file_name);
        let bytes = if let Some(original) = originals.get(url) {
            std::fs::read(original).unwrap_or_else(|error| {
                panic!(
                    "read original grammar artifact {}: {error}",
                    original.display()
                )
            })
        } else if let Some(cached) = cached_dependency_artifact(url) {
            cached
        } else {
            uffda_runtime::codec::declaration::encode_declaration_documents(&module.declaration)
                .unwrap_or_else(|error| panic!("encode dependency module {url}: {error}"))
                .into_bytes()
        };
        write_if_changed(&path, &bytes);
        let logical = format!("grammar/{stem}.uff");
        staged.push(file_name);
        linked.push(Linked {
            url: url.clone(),
            logical,
            module,
        });
    }
    if let Ok(entries) = std::fs::read_dir(&staging) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !staged.iter().any(|staged| staged == &name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    uffda_runtime::embed::rust(uffda_runtime::embed::Rust {
        artifact_root: staging,
        authored_root: None,
        logical_root: "grammar".into(),
        out_file: out_dir.join("languages.rs"),
    })
    .unwrap_or_else(|error| panic!("uffda_runtime::embed::rust failed: {error}"));

    write_link(&out_dir.join("grammar_link.rs"), &entry, &linked);
}

struct Linked<'a> {
    url: Url,
    logical: String,
    module: &'a ResolvedModule,
}

fn write_link(path: &Path, entry: &Url, linked: &[Linked<'_>]) {
    let mut source = String::new();
    source.push_str("// @generated by cslw build — grammar link tables. Do not edit.\n");
    source.push_str("// Declaration bodies are languages.rs from uffda_runtime::embed::rust.\n");
    source.push_str("#[allow(dead_code)]\n");
    source.push_str("pub struct LinkMember {\n");
    source.push_str("    pub module_url: &'static str,\n");
    source.push_str("    pub kind: u8,\n");
    source.push_str("    pub declaration_index: usize,\n");
    source.push_str("}\n\n");
    source.push_str("pub struct LinkModule {\n");
    source.push_str("    pub url: &'static str,\n");
    source.push_str("    pub logical: &'static str,\n");
    source.push_str("    pub locals: &'static [(&'static str, LinkMember)],\n");
    source.push_str("    pub imports: &'static [(&'static str, LinkMember)],\n");
    source.push_str("    pub exports: &'static [(&'static str, LinkMember)],\n");
    source.push_str("    pub default_member: Option<LinkMember>,\n");
    source.push_str("}\n\n");
    source.push_str(&format!(
        "pub const ENTRY_URL: &str = {:?};\n\n",
        entry.as_str()
    ));
    source.push_str("pub static MODULES: &[LinkModule] = &[\n");
    for module in linked {
        source.push_str("    LinkModule {\n");
        source.push_str(&format!("        url: {:?},\n", module.url.as_str()));
        source.push_str(&format!("        logical: {:?},\n", module.logical));
        source.push_str(&format!(
            "        locals: {},\n",
            emit_members(&module.module.locals)
        ));
        source.push_str(&format!(
            "        imports: {},\n",
            emit_members(&module.module.imports)
        ));
        source.push_str(&format!(
            "        exports: {},\n",
            emit_members(&module.module.exports)
        ));
        source.push_str(&format!(
            "        default_member: {},\n",
            match &module.module.default {
                Some(member) => format!("Some({})", emit_member(member)),
                None => "None".into(),
            }
        ));
        source.push_str("    },\n");
    }
    source.push_str("];\n");
    write_if_changed(path, source.as_bytes());
}

fn emit_members(members: &BTreeMap<String, ModuleMember>) -> String {
    if members.is_empty() {
        return "&[]".into();
    }
    let mut source = String::from("&[\n");
    for (name, member) in members {
        source.push_str(&format!(
            "            ({name:?}, {}),\n",
            emit_member(member)
        ));
    }
    source.push_str("        ]");
    source
}

fn emit_member(member: &ModuleMember) -> String {
    format!(
        "LinkMember {{ module_url: {:?}, kind: {}, declaration_index: {} }}",
        member.module_url.as_str(),
        kind_tag(member.kind),
        member.declaration_index
    )
}

fn kind_tag(kind: MemberKind) -> u8 {
    match kind {
        MemberKind::Rule => 0,
        MemberKind::Func => 1,
        MemberKind::Decorator => 2,
    }
}

/// Original package `.uff.ast` bytes from the Uffda cache, when this URL is a
/// registry file the resolver just loaded. Falls back to re-encoding otherwise.
fn cached_dependency_artifact(url: &Url) -> Option<Vec<u8>> {
    let rest = url.as_str().strip_prefix("https://jsr.io/")?;
    let mut parts = rest.splitn(4, '/');
    let scope = parts.next()?;
    let name = parts.next()?;
    let version = parts.next()?;
    let source = parts.next()?;
    let stem = source.strip_suffix(".uff")?;
    let cache = uffda_runtime::resolver::packages::default_cache_dir().ok()?;
    let package = cache.join("jsr").join(scope).join(name).join(version);
    let out_dir = out_dir_of(&package.join("uffda.jsonc")).unwrap_or_else(|| "bin".into());
    let artifact = package
        .join(&out_dir)
        .join("ast")
        .join(format!("{stem}.uff.ast"));
    let bytes = std::fs::read(&artifact).ok()?;
    if bytes.is_empty() {
        None
    } else {
        Some(bytes)
    }
}

fn out_dir_of(project: &Path) -> Option<String> {
    let text = std::fs::read_to_string(project).ok()?;
    let value: serde_json::Value = serde_json::from_str(&strip_jsonc(&text)).ok()?;
    value
        .get("outDir")
        .and_then(|value| value.as_str())
        .map(|value| value.trim_start_matches("./").to_string())
}

fn slug(url: &str) -> String {
    let mut out = String::new();
    for ch in url.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "module".into()
    } else {
        trimmed.to_string()
    }
}

fn write_if_changed(path: &Path, bytes: &[u8]) {
    if let Ok(existing) = std::fs::read(path) {
        if existing == bytes {
            return;
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create parent for generated embed file");
    }
    std::fs::write(path, bytes).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

fn import_map(manifest: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(manifest.join("uffda.jsonc")).expect("read uffda.jsonc");
    let value: serde_json::Value =
        serde_json::from_str(&strip_jsonc(&text)).expect("parse uffda.jsonc");
    let map = value
        .get("imports")
        .and_then(|value| value.as_object())
        .expect("uffda.jsonc imports");
    let mut imports = BTreeMap::new();
    for (name, specifier) in map {
        let specifier = specifier
            .as_str()
            .unwrap_or_else(|| panic!("uffda.jsonc import {name} is not a string"));
        imports.insert(name.clone(), specifier.to_string());
    }
    imports
}

fn strip_jsonc(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            continue;
        }
        if ch == '/' && chars.peek() == Some(&'/') {
            while chars.next_if(|c| *c != '\n').is_some() {}
            continue;
        }
        out.push(ch);
    }
    out
}

fn collect_ast(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_ast(&path, files);
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with(".uff.ast"))
        {
            files.push(path);
        }
    }
}

fn has_ast(directory: &Path) -> bool {
    let mut files = Vec::new();
    collect_ast(directory, &mut files);
    !files.is_empty()
}
