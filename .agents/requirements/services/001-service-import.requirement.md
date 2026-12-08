---
id: services-001
title: Import a service as separate names
spec_ref:
  - ".agents/specifications/services.spec.md#importing-a-service"
  - ".agents/specifications/application-shell.spec.md#grammar-and-compilation"
  - ".agents/specifications/overview.spec.md#services-from-implementors"
---

# Import a service as separate names

## Requirement

Preconditions:

- A service is imported with the ordinary import of separate names
  `import "./example.cslw" ExampleService ExampleContract ExampleMock;`.
- `Stdio` stays the ambient standard service. This import does not replace it.
- The `.cslw` specifier names a native module. It is not a Coleslaw file, and
  it does not have to exist or export a mock.

Expected behavior:

- `import "./example.cslw" ExampleService ExampleContract ExampleMock;` MUST
  parse as one ordinary import: kind `import`, `moduleUrl` `./example.cslw`,
  and `ExampleService`, `ExampleContract`, and `ExampleMock` each among
  `names`. The module MUST NOT contain a `serviceImport`, `contract`,
  `component`, or `mock` declaration.
- `import service "./example.cslw" ExampleService;` MUST NOT parse. Coleslaw
  has no `service` keyword on an import.
- One name MUST NOT stand for the whole triplet. The import above is three
  names, not a single name that denotes the service, the contract, and the
  mock together.
- A mode MAY bind `ExampleService` in `services`, and MAY re-export that name.
  `cslw check` MUST print `ok` without a `.cslw` file on disk. It MUST NOT
  require a mock export. Checking MUST NOT start a host driver.
- The same module's `cslw run` MUST fail before dispatch with the
  outside-the-interpreted-scene diagnostic. The import does not lower a scene.
- A second import or declaration of `ExampleService` MUST fail checking and
  MUST name `ExampleService`.
- `contract Pay {}`, `component Pay {}`, `mock Pay {}`, and
  `service Pay { query Get (string) -> (string); }` MUST NOT parse as a module.

Postconditions:

- Tests: `tests/compiler.rs`.
