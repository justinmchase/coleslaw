---
id: compiler-005
title: cslw embeds the linked grammar graph; parse does not load or resolve packages
spec_ref:
  - ".agents/specifications/overview.spec.md#project"
  - ".agents/specifications/overview.spec.md#compilation"
  - ".agents/specifications/application-shell.spec.md#delivery-scope"
---

# Embedded resolved grammar

## Requirement

Preconditions:

- The published `uffda` CLI has compiled `src/grammar/application.uff` and its
  local modules at crate build time.
- Build has resolved and linked that grammar's declaration closure, including
  JSR dependency modules, into an embedded linked `ModuleGraph` blob plus
  `ENTRY_URL` / `DECLARATION_URLS`.

Expected behavior:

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
  hot path. Runtime still compiles the embedded linked graph into a
  `CompiledModuleGraph` (that type is not a clean embed).
- Tests: `tests/compiler.rs` (`req_compiler_005_*`).
