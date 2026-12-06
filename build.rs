//! Compile Coleslaw's `.uff` grammar with a published `uffda` CLI, resolve its
//! declaration closure (local modules plus JSR dependencies), link that graph,
//! and embed the **linked** [`ModuleGraph`] so `cslw` never loads, resolves, or
//! re-links grammar packages when parsing a `.clsw` file.
//!
//! `CompiledModuleGraph::compile` stays a runtime step: that type is not a
//! clean build-time embed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use uffda_runtime::codec::data::DataNode;
use uffda_runtime::resolver::graph::{MemberKind, ModuleMember};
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
    embed_linked_graph(&manifest, &artifact_root, &out_dir);
}

fn embed_linked_graph(manifest: &Path, artifact_root: &Path, out_dir: &Path) {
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

    let mut entry = None;
    for file in &local_files {
        let relative = file
            .strip_prefix(artifact_root)
            .expect("artifact under root")
            .to_str()
            .expect("utf-8 artifact path")
            .replace('\\', "/");
        let stem = relative
            .strip_suffix(".uff.ast")
            .expect(".uff.ast suffix");
        let logical = format!("{stem}.uff");
        let url = builtin.join(&logical).expect("join logical grammar path");
        let text = std::fs::read_to_string(file).expect("read local grammar artifact");
        let declaration =
            decode_artifact(&url, ".uff.ast", &text).expect("decode local grammar artifact");
        if logical.ends_with("application.uff") {
            entry = Some(url.clone());
        }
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

    let blob_path = out_dir.join("grammar.bin");
    let blob = encode_graph(&entry, &graph.modules);
    std::fs::write(&blob_path, &blob).expect("write grammar.bin");

    let mut urls: Vec<_> = graph
        .modules
        .keys()
        .map(|url| url.as_str().to_string())
        .collect();
    urls.sort();

    let languages = out_dir.join("languages.rs");
    let absolute = blob_path.canonicalize().expect("canonicalize grammar.bin");
    let mut source = String::new();
    source.push_str(&format!(
        "pub const ENTRY_URL: &str = {:?};\n",
        entry.as_str()
    ));
    source.push_str("pub const DECLARATION_URLS: &[&str] = &[\n");
    for url in &urls {
        source.push_str(&format!("    {url:?},\n"));
    }
    source.push_str("];\n");
    source.push_str(&format!(
        "pub static GRAPH_BLOB: &[u8] = include_bytes!(\"{}\");\n",
        absolute.display().to_string().replace('\\', "/")
    ));
    std::fs::write(&languages, source).expect("write languages.rs");
}

fn encode_graph(
    entry: &Url,
    modules: &std::collections::HashMap<Url, uffda_runtime::resolver::graph::ResolvedModule>,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"CSLG");
    write_u32(&mut out, 1);
    write_string(&mut out, entry.as_str());
    write_u32(&mut out, modules.len() as u32);
    let mut urls: Vec<_> = modules.keys().collect();
    urls.sort_by_key(|url| url.as_str());
    for url in urls {
        let module = &modules[url];
        write_string(&mut out, url.as_str());
        encode_docs(&mut out, &module.declaration.imports);
        encode_docs(&mut out, &module.declaration.exports);
        encode_docs(&mut out, &module.declaration.rules);
        encode_docs(&mut out, &module.declaration.funcs);
        encode_docs(&mut out, &module.declaration.decorators);
        encode_members(&mut out, &module.locals);
        encode_members(&mut out, &module.imports);
        encode_members(&mut out, &module.exports);
        match &module.default {
            Some(member) => {
                out.push(1);
                encode_member(&mut out, member);
            }
            None => out.push(0),
        }
    }
    out
}

fn encode_docs(out: &mut Vec<u8>, docs: &[uffda_runtime::codec::data::DataDocument]) {
    write_u32(out, docs.len() as u32);
    for doc in docs {
        encode_document(out, doc);
    }
}

fn encode_document(out: &mut Vec<u8>, doc: &uffda_runtime::codec::data::DataDocument) {
    write_u32(out, doc.nodes().len() as u32);
    write_u32(out, doc.root() as u32);
    for node in doc.nodes() {
        encode_node(out, node);
    }
}

fn encode_node(out: &mut Vec<u8>, node: &DataNode) {
    match node {
        DataNode::Undefined => out.push(0),
        DataNode::Null => out.push(1),
        DataNode::Boolean(value) => {
            out.push(2);
            out.push(u8::from(*value));
        }
        DataNode::Number(value) => {
            out.push(3);
            out.extend_from_slice(&value.to_le_bytes());
        }
        DataNode::String(value) => {
            out.push(4);
            write_bytes(out, &value.to_wtf8());
        }
        DataNode::Array(items) => {
            out.push(5);
            write_u32(out, items.len() as u32);
            for item in items {
                write_u32(out, *item as u32);
            }
        }
        DataNode::Object(entries) => {
            out.push(6);
            write_u32(out, entries.len() as u32);
            for (key, value) in entries {
                write_u32(out, *key as u32);
                write_u32(out, *value as u32);
            }
        }
        other => panic!("unsupported data node in Coleslaw grammar embed: {other:?}"),
    }
}

fn encode_members(out: &mut Vec<u8>, members: &BTreeMap<String, ModuleMember>) {
    write_u32(out, members.len() as u32);
    for (name, member) in members {
        write_string(out, name);
        encode_member(out, member);
    }
}

fn encode_member(out: &mut Vec<u8>, member: &ModuleMember) {
    write_string(out, member.module_url.as_str());
    out.push(match member.kind {
        MemberKind::Rule => 0,
        MemberKind::Func => 1,
        MemberKind::Decorator => 2,
    });
    write_u32(out, member.declaration_index as u32);
}

fn write_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn write_string(out: &mut Vec<u8>, value: &str) {
    write_bytes(out, value.as_bytes());
}

fn write_bytes(out: &mut Vec<u8>, value: &[u8]) {
    write_u32(out, value.len() as u32);
    out.extend_from_slice(value);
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
