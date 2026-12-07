---
id: services-002
title: Warn when a service import omits its mock
spec_ref: ".agents/specifications/services.spec.md#importing-a-service"
---

# Warn when a service import omits its mock

## Requirement

Preconditions:

- An ordinary import names a service or a contract and does not name a mock.
  The conventional suffixes are `Service`, `Contract`, and `Mock`.
- No `cslw lint` command exists. The warning is part of checking and
  compiling.

Expected behavior:

- `cslw check` and `cslw compile` of an import such as
  `import "./example.cslw" ExampleService ExampleContract;` MUST succeed, MUST
  print `ok` or the artifact path, and MUST write a warning that names
  `ExampleService` and says the import is without a `Mock`.
- The warning MUST be `service_warnings` in `src/check.rs`, printed on the
  standard error by `cslw check` and `cslw compile`.
- The same commands MUST NOT warn when that import also names
  `ExampleMock`.
- The warning MUST NOT fail the command. Checking MUST NOT require a mock
  export to exist, and MUST NOT open the `.cslw` module to look for one.

Postconditions:

- Tests: `tests/compiler.rs`.
