# Embedding Coleslaw

Coleslaw follows Uffda's compile → embed → run shape. Three run modes stay
available: raw `.clsw` source, a precompiled `.clsw.ast` artifact, and a fully
embedded artifact. Embed is an optimization. `cslw run file.clsw` always
parses source.

The normative contract is
[embedding.spec.md](../.agents/specifications/embedding.spec.md). This page is
the host recipe.

## Grammar

The published `uffda` CLI compiles `src/grammar/*.uff` to `.uff.ast`. This
crate's `build.rs` resolves the declaration closure once, then calls
`uffda_runtime::embed::rust`. Generated Rust keeps the original AST
(`DECLARATIONS` / `include_str!`) and native `ModuleDeclaration` constructors.
Link tables ride along so a later `cslw parse` does not fetch grammar packages.

Do not enable Uffda's `embed-languages` Cargo feature. That feature embeds
Uffda's product grammars, not Coleslaw's. Uffda git dependencies are pinned to
tag `0.11.1` and version `0.11.1`. Kith stays on its published pin.

## Coleslaw programs

`cslw compile hello.clsw` writes `hello.clsw.ast`. The artifact is the checked
Coleslaw module. It is not a Kith program. `cslw run hello.clsw.ast` interprets
that module and executes it.

A host embeds the same artifacts from `build.rs`:

```rust,ignore
fn main() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap())
        .join("programs.rs");
    cslw::embed::rust(cslw::embed::Rust {
        artifact_root: "artifacts".into(),
        authored_root: None,
        logical_root: "examples".into(),
        out_file: out,
    })
    .expect("embed Coleslaw AST");
}
```

Depend on `cslw` as a normal dependency and as a build-dependency. Depend on
`serde_json` as well. The generated file only needs `serde_json`.

```rust,ignore
include!(concat!(env!("OUT_DIR"), "/programs.rs"));

fn main() {
    let (_path, document) = native_declarations().into_iter().next().unwrap();
    let result = cslw::run_document(
        &document,
        vec!["job".into(), "hello".into()],
        std::env::vars().collect(),
    )
    .unwrap();
    std::process::exit(result.code.into());
}
```

`DECLARATIONS` is the original artifact text. `native_declarations()` builds
the same document without parsing JSON at the call site. `run_document` checks
`version` and `dependencies`, interprets `module`, and executes the Kith scene.

Application jobs write through Coleslaw's Stdio service, so the greeting is
process stdout. The interpreter does not know `@Log`, `@Write`, `@Err`, or
`@ReadLine`.

## What stays dynamic

Host input is still parsed with the embedded grammar when you run source.
Recovery, matching, and graph compile stay runtime work. Static hello does not
fetch the Uffda grammar at runtime; that closure is already in the binary.
