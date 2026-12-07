---
id: services-003
title: Implement a service in the native runtime
spec_ref:
  - ".agents/specifications/services.spec.md#native-implementation"
  - ".agents/specifications/embedding.spec.md#run-modes"
---

# Implement a service in the native runtime

## Requirement

Preconditions:

- A service cannot be implemented in Coleslaw.
- The example native module is `examples/service/native.rs`. The application
  that only imports it is `examples/service/app.clsw`.

Expected behavior:

- `examples/service/native.rs` MUST implement `ExampleContract`,
  `ExampleService`, and `ExampleMock` in Rust and MUST embed those values on
  the Kith program. It MUST NOT be a `.clsw` service body.
- `examples/service/app.clsw` MUST import
  `./example.cslw` `ExampleService` `ExampleContract` `ExampleMock` and MUST
  NOT declare `contract`, `component`, `mock`, or a service body.
- `cslw check` of that application MUST print `ok` and MUST NOT warn, even
  though `example.cslw` is not a Coleslaw file and is not on disk.
- Embedding the native module MUST NOT parse `.cslw` as Coleslaw.

Postconditions:

- Tests: `tests/compiler.rs` and the unit test in `examples/service/native.rs`.
