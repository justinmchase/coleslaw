---
id: services-002
title: Warn when a service export omits its mock
spec_ref: ".agents/specifications/services.spec.md#exporting-a-service"
---

# Warn when a service export omits its mock

## Requirement

Preconditions:

- A module exports a name ending in `Service` or `Contract` and does not export
  a name ending in `Mock`. The conventional suffixes are `Service`, `Contract`,
  and `Mock`.
- An application may import the service, the contract, or the mock
  independently.
- No `cslw lint` command exists. The warning is part of checking and
  compiling.

Expected behavior:

- `cslw check` and `cslw compile` of a module that exports `ExampleService` and
  `ExampleContract` and does not export `ExampleMock` MUST succeed, MUST print
  `ok` or the artifact path, and MUST write a warning that names
  `ExampleService` and says the export is without a `Mock`.
- The warning MUST be `service_warnings` in `src/check.rs`, printed on the
  standard error by `cslw check` and `cslw compile`. It looks at exported
  names, not at imports.
- The same commands MUST NOT warn when that module also exports `ExampleMock`.
- An import of `ExampleService`, `ExampleContract`, `ExampleMock`, or any
  subset, with no such export, MUST NOT warn.
- The warning MUST NOT fail the command. Checking MUST NOT require a mock
  export to exist.

Postconditions:

- Tests: `tests/compiler.rs`.
