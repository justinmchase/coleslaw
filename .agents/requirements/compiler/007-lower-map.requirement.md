---
id: compiler-007
title: Lower an application, its mode, its job, and the counter's domain forms
spec_ref:
  - ".agents/specifications/overview.spec.md#lower-map"
  - ".agents/specifications/application-shell.spec.md#application-and-argv"
  - ".agents/specifications/jobs.spec.md#the-jobs-state-machine"
---

# Lower an application, its mode, its job, and the counter's domain forms

## Requirement

Preconditions:

- `examples/hello/hello.clsw` declares `HelloApplication`, job `Hello`, and
  `send to stdio @Log`.
- A second application constructs `Stdio` as `stdio = Stdio()` and the job
  as `write = WriteJob(stdio)`. The job name is `write`, taken from that
  field. The mode is `JobMode` with no `: Job` and no `[Name]`, listed as
  `job = JobMode`, passing the component and not a call. Its start state is
  `send to stdio @Write "hi";`.
- `examples/domain/counter-runtime.clsw` is the legacy counter program.

Expected behavior:

- Interpreting the hello module MUST produce one exported Kith scene whose
  root component is `HelloApplication`. That root MUST hold a child component
  `JobMode`. `JobMode` MUST hold a child component `Hello`. `Hello` MUST have
  a port `stdio` filled with `Stdio`, and the message it sends MUST use the
  command `Log` because the source says `@Log`.
- Interpreting the `@Write` application MUST produce a scene whose root holds
  a child keyed `job` of component `JobMode`, and that mode MUST hold
  `WriteJob` keyed `write`. `WriteJob` MUST have a port `stdio` filled with
  `Stdio` because the job names that binding. The command MUST be `Write`.
  `cslw run` of that application with `job write` MUST print `hi` with no
  added newline and MUST exit 0. The interpreter MUST NOT accept only `@Log`.
- `cslw run examples/hello/hello.clsw job hello` MUST still print
  `Hello World!` followed by a newline and exit 0.
- Interpreting the counter program MUST produce distinct components
  `Application`, `CounterApi`, `CounterHttp`, `CounterManager`, and
  `Counter`. The scene MUST nest `CounterApi` under `Application`,
  `CounterHttp` under `CounterApi`, `CounterManager` under `CounterHttp`,
  and `Counter` under `CounterManager`.

Postconditions:

- Tests: `tests/compiler.rs`.
