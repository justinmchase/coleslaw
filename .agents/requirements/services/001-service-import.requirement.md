---
id: services-001
title: Import one service name and do not author the triplet
spec_ref:
  - ".agents/specifications/services.spec.md#importing-a-service"
  - ".agents/specifications/application-shell.spec.md#grammar-and-compilation"
  - ".agents/specifications/overview.spec.md#services-from-implementors"
---

# Import one service name and do not author the triplet

## Requirement

Preconditions:

- An application module may contain `import service "specifier" Name;`.
- `Stdio` stays the ambient standard service. This import does not replace it.
- No file, package, contract, component, or mock exists for the specifier.

Expected behavior:

- `import service "./payments" Payments;` MUST parse as one declaration of kind
  `serviceImport`, with `moduleUrl` `./payments` and `name` `Payments`. The
  module MUST NOT contain a `contract`, `component`, or `mock` declaration.
- Exactly one name follows the specifier. `import service "./payments" Payments
  Mail;` MUST NOT parse.
- A mode MAY bind that name in `services`, such as `Payments pay;`, and MAY
  re-export the name. `cslw check` MUST print `ok`. It MUST NOT require
  `./payments` to exist, MUST NOT require an export named `Payments`, and MUST
  NOT require a mock. Checking MUST NOT start a host driver.
- The same module's `cslw run` MUST fail before dispatch with the
  outside-the-interpreted-scene diagnostic. The import does not lower a scene.
- A second import or declaration of `Payments` MUST fail checking and MUST name
  `Payments`.
- `import service "" Payments;` MUST fail checking because the specifier is
  empty.
- `import service "kith:stdio" Streams;` MUST fail checking and MUST name
  `kith:stdio`.
- `import service "./pay.ts" Payments;` MUST fail checking as a TypeScript
  module.
- `contract Pay {}`, `component Pay {}`, `mock Pay {}`, and
  `service Pay { query Get (string) -> (string); }` MUST NOT parse as a module.

Postconditions:

- Tests: `tests/compiler.rs`.
