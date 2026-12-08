---
id: services-004
title: Wire an imported contract into the scene
spec_ref:
  - ".agents/specifications/services.spec.md#wiring-the-imported-contract"
  - ".agents/specifications/overview.spec.md#lower-map"
  - ".agents/specifications/application-shell.spec.md#application-and-argv"
  - ".agents/specifications/services.spec.md#native-implementation"
---

# Wire an imported contract into the scene

## Requirement

Preconditions:

- `examples/service/ping.clsw` imports
  `./example.cslw` `ExampleService` `ExampleContract` `ExampleMock`. The
  application constructs the mode with `job = JobMode`. The mode does not
  write `: Job` and does not carry `[Name]`. It constructs the service with
  `example = ExampleService()` and the job with `ping = Ping(example)`. The
  job's name is `ping`, taken from that construction. The job sends
  `send to example @Ping;`.
- `examples/service/native.rs` embeds `ExampleContract`, `ExampleService`, and
  `ExampleMock`. The contract's transitions are Kith `in` and `out`.
- `examples/service/app.clsw` still has the import and a mode and no
  application.

Expected behavior:

- The mode listing `job = JobMode` MUST pass the component `JobMode`. It
  MUST NOT be the call `JobMode()`. Interpreting the application MUST
  construct that one mode only after argv is parsed, and MUST NOT construct
  every listed mode.
- `cslw check` of `ping.clsw` MUST print `ok` and MUST NOT warn.
- Interpreting `ping.clsw` MUST place `ExampleContract` on the Kith program.
  `ExampleService` MUST fulfill that contract. The scene root MUST be
  `PingApplication`. That root MUST hold a child keyed `job` whose component
  is `JobMode`, and that mode MUST hold job `Ping` keyed `ping`. That job's
  port `example` MUST expect
  `ExampleContract` and MUST be filled with `ExampleService`.
- `ExampleMock` MUST be a component on the program and MUST NOT be a child of
  the scene.
- `cslw run examples/service/ping.clsw job ping` MUST exit 0.
- `cslw run` of `app.clsw` MUST still fail before dispatch with the
  outside-the-interpreted-scene diagnostic.

Postconditions:

- Tests: `tests/compiler.rs` and the unit test in `examples/service/native.rs`.
