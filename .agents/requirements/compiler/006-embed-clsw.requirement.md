---
id: compiler-006
title: "Three run modes: source, precompiled AST, and embedded Coleslaw"
spec_ref:
  - ".agents/specifications/embedding.spec.md#run-modes"
  - ".agents/specifications/embedding.spec.md#coleslaw-embedding"
  - ".agents/specifications/application-shell.spec.md#cli-and-artifacts"
  - ".agents/specifications/overview.spec.md#compilation"
---

# Embed compiled Coleslaw AST

## Requirement

Preconditions:

- `cslw compile` has written a `.clsw.ast` artifact for
  `examples/hello/hello.clsw`. The artifact holds the checked Coleslaw module
  and does not hold a Kith program.
- A host calls `cslw::embed::rust` on a directory of those artifacts.

Expected behavior:

- `cslw::embed::rust` MUST write Rust that includes `DECLARATIONS` via
  `include_str!` and `native_declarations()` / `native_declaration_N()`.
  The native constructor MUST build the artifact document without
  `serde_json::from_str`.
- An empty artifact directory, or a directory that has no `.clsw.ast` files,
  MUST fail. A JSON file MUST NOT be accepted in place of `.clsw.ast`.
- When an authored `.clsw` tree is supplied, a missing or stale artifact MUST
  fail.
- `cslw run` of `hello.clsw` with arguments `job hello` MUST print
  `Hello World!` followed by a newline, MUST write nothing to stderr, and MUST
  exit 0. This source path MUST still parse the `.clsw` file.
- `cslw run` of the compiled `hello.clsw.ast` with the same arguments MUST
  print the same greeting, MUST write nothing to stderr, and MUST exit 0.
- The native document produced by the generated constructor MUST equal the
  compiled artifact. Running that document MUST be the artifact path above
  (same module, same greeting).

Postconditions:

- Embed does not replace source or artifact execution.
- Tests: `src/embed.rs` (`req_compiler_006_*`), `tests/compiler.rs`
  (`req_compiler_006_three_modes_run_hello`).
