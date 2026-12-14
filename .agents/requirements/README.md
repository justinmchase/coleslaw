# Coleslaw requirements

Testable requirements derived from the chapters in
[`../specifications/`](../specifications/README.md), one per file under a topic
folder. Each cites the section it refines in `spec_ref`. Citing tests live in
`tests/compiler.rs` for the requirements that compiler covers, including the
lowered counter scene, and in `tests/distribution.rs` for release packaging.

## Compiler

- [Commands](./compiler/001-commands.requirement.md)
- [Send and field checks](./compiler/002-send-and-fields.requirement.md)
- [Counter scene](./compiler/003-counter-scene.requirement.md)
- [Hello scene](./compiler/004-hello-scene.requirement.md)
- [Embedded resolved grammar](./compiler/005-embedded-resolved-grammar.requirement.md)
- [Embed compiled Coleslaw AST](./compiler/006-embed-clsw.requirement.md)
- [Lower map](./compiler/007-lower-map.requirement.md)

## Application shell

- [Grammar](./application-shell/001-grammar.requirement.md)
- [Imports](./application-shell/002-imports.requirement.md)
- [Config](./application-shell/003-config.requirement.md)
- [Selection](./application-shell/004-selection.requirement.md)
- [Composition](./application-shell/005-composition.requirement.md)
- [Lifecycle](./application-shell/006-lifecycle.requirement.md)
- [CLI and artifacts](./application-shell/007-cli.requirement.md)
- [Host descriptors](./application-shell/008-host.requirement.md)
- [Aggregate kernel](./application-shell/009-domain-kernel.requirement.md)
- [Domain-to-HTTP slice](./application-shell/010-domain-http.requirement.md)
- [Explicit context composition](./application-shell/011-explicit-context-composition.requirement.md)

## Distribution

- [Version files and the publishable crate](./distribution/001-version-and-crate.requirement.md)
- [Draft release CLI assets](./distribution/002-draft-release-assets.requirement.md)
- [crates.io publish without JSR](./distribution/003-crates-publish.requirement.md)

## Services

- [Service import](./services/001-service-import.requirement.md)
- [Warn when a service export omits its mock](./services/002-service-mock-warning.requirement.md)
- [Native service](./services/003-native-service.requirement.md)
- [Wire an imported contract](./services/004-wired-contract.requirement.md)
