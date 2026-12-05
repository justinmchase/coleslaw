---
id: compiler-004
title: Run the hello Application as a Kith scene
spec_ref:
  - ".agents/specifications/application-shell.spec.md#application-and-argv"
  - ".agents/specifications/application-shell.spec.md#cli-and-artifacts"
  - ".agents/specifications/jobs.spec.md#arguments"
  - ".agents/specifications/jobs.spec.md#the-jobs-state-machine"
  - ".agents/specifications/patterns-as-types.spec.md#insensitive-patterns"
  - ".agents/specifications/services.spec.md#stdio-packaging"
---

# Run the hello Application as a Kith scene

## Requirement

Preconditions:

- The source is `examples/hello/hello.clsw`.
- It declares `HelloApplication`, Job mode `[Name "job"]`, job Hello
  `[Name "hello"]`, optional Args `name`/`n` and `punctuation`/`p`, shape
  `Punctuation` with `Insensitive<>` arms, and imports `kith:stdio` Stdout.
- Greet sends Stdout a Push of `Hello {name}{mark}\n`.

Expected behavior:

- `cslw check` MUST print `ok` and MUST NOT start a host driver.
- `cslw compile` MUST write `hello.clsw.ast` whose `version` equals this
  compiler's version. The embedded program MUST name host components
  `Process` and `Stdout`, and MUST import `utf8_encode`.
- `cslw run examples/hello/hello.clsw job hello` MUST print `Hello World!`
  followed by a newline on stdout and exit 0.
- `cslw run … job hello --name Justin` MUST print `Hello Justin!\n`.
- `cslw run … job hello -n Justin -p Question` MUST print `Hello Justin?\n`.
- `cslw run … job hello -p ExclamationQuestion` MUST print `Hello World!?\n`.
- An unknown mode or job MUST exit nonzero and MUST NOT print a greeting.
- `punctuation` flag values MUST match case-insensitively
  (`question` equals `Question`).

Postconditions:

- Tests: `tests/compiler.rs`.
