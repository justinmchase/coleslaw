---
id: compiler-004
title: Run the hello Application through Coleslaw AST interpretation
spec_ref:
  - ".agents/specifications/application-shell.spec.md#application-and-argv"
  - ".agents/specifications/application-shell.spec.md#cli-and-artifacts"
  - ".agents/specifications/overview.spec.md#compilation"
  - ".agents/specifications/jobs.spec.md#arguments"
  - ".agents/specifications/jobs.spec.md#the-jobs-state-machine"
  - ".agents/specifications/patterns-as-types.spec.md#insensitive-patterns"
  - ".agents/specifications/services.spec.md#stdio-packaging"
---

# Run the hello Application through Coleslaw AST interpretation

## Requirement

Preconditions:

- The source is `examples/hello/hello.clsw`.
- It declares an `application`, a Job mode `[Name "job"]`, a job
  `[Name "hello"]`, optional Args `name`/`n` and `punctuation`/`p`, shape
  `Punctuation` with `Insensitive<>` arms, and binds ambient `Stdio` (no
  `kith:stdio` import).
- Greet sends `send to stdio @Log "Hello {name}{mark}";`.

Expected behavior:

- `cslw check` MUST print `ok` and MUST NOT start a host driver.
- `cslw compile` MUST write `hello.clsw.ast` whose `version` equals this
  compiler's version. The artifact MUST contain the checked Coleslaw `module`
  and MUST NOT embed a Kith `program`.
- `cslw run examples/hello/hello.clsw job hello` MUST interpret that
  application AST into a Kith scene, print `Hello World!` followed by a
  newline on stdout, and exit 0. The Coleslaw source MUST NOT use
  `utf8_encode`, `format` with `{0}`, or `import "kith:stdio"` for that
  greeting.
- `cslw run … job hello --name Justin` MUST print `Hello Justin!\n`.
- `cslw run … job hello -n Justin -p Question` MUST print `Hello Justin?\n`.
- `cslw run … job hello -p ExclamationQuestion` MUST print `Hello World!?\n`.
- `cslw run` of the artifact MUST behave the same as `run` of the source for
  one greeting.
- An unknown mode or job MUST exit nonzero and MUST NOT print a greeting.
- `punctuation` flag values MUST match through `Insensitive<>`
  (`question` equals `Question`).

Postconditions:

- Tests: `tests/compiler.rs`.
