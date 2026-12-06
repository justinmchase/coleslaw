---
id: compiler-005
title: cslw embeds grammar AST and native declarations; parse does not resolve packages
spec_ref:
  - ".agents/specifications/embedding.spec.md#grammar-embedding"
  - ".agents/specifications/overview.spec.md#project"
  - ".agents/specifications/overview.spec.md#compilation"
  - ".agents/specifications/application-shell.spec.md#delivery-scope"
---

# Embedded grammar AST

## Requirement

Preconditions:

- The published `uffda` 0.11.1 CLI has compiled `src/grammar/application.uff`
  and its local modules at crate build time.
- Build has resolved that grammar's declaration closure, including dependency
  modules, and called `uffda_runtime::embed::rust` on those `.uff.ast` records.
- Direct Uffda git dependencies pin tag `0.11.1` and version `0.11.1`.
  Uffda's `embed-languages` feature is not enabled.

Expected behavior:

- The generated embed MUST come from `uffda_runtime::embed::rust` and MUST
  include `DECLARATIONS` with `include_str!` plus `native_declarations()` /
  `native_declaration_N()` built with `DataDocument::from_nodes`. Native
  constructors MUST NOT call declaration-codec decode.
- The built `cslw` binary MUST expose a non-empty embedded declaration URL
  table and an `ENTRY_URL` for the Coleslaw language module.
- That table MUST include the Coleslaw application module and at least one
  dependency module URL (a `jsr:` or `https://` declaration identity from the
  resolved closure), so the grammar is not only the two local `.uff` files.
- `cslw parse` of a valid `.clsw` file MUST succeed without configuring a JSR
  package resolver, reading `uffda.lock`, applying `uffda.jsonc` imports, or
  calling `Resolver::load_graph` for the Coleslaw grammar at process runtime.
- `cslw run examples/hello/hello.clsw job hello` MUST still print
  `Hello World!` followed by a newline and exit 0.

Postconditions:

- Grammar package load, resolve, and link are build-time work, not the parse
  hot path. Runtime still compiles the embedded declarations into a
  `CompiledModuleGraph`.
- Tests: `src/embedded_grammar.rs`
  (`req_compiler_005_embed_rust_keeps_ast_and_native_declarations`),
  `tests/compiler.rs` (`req_compiler_005_*`).
