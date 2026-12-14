---
id: distribution-001
title: VERSION matches the cslw package and the crate stays publishable
spec_ref:
  - .agents/specifications/distribution.spec.md#release-draft
  - .agents/specifications/distribution.spec.md#crates-publish
---

# Version files and the publishable crate

## Requirement

Preconditions:

- The repository has one Cargo package, `cslw`, at the repository root.

Expected behavior:

- `VERSION` MUST contain the same SemVer as the `cslw` package `version`.
- The package MUST set `publish = true`.
- `.github/version.yml` MUST rewrite `VERSION` and the package `version` line
  at the start of a line in `Cargo.toml`. It MUST NOT list a hook whose file
  is a dependency manifest other than that package manifest, and its
  `Cargo.toml` pattern MUST be anchored at line start so inline
  `kith-runtime` and `uffda-runtime` versions are not rewritten.
- `kith-runtime` MUST declare `version = "0.1.3"` and `tag = "0.1.3"`.
- Each direct `uffda-runtime` dependency MUST declare `version = "0.11.2"`
  and `tag = "0.11.2"`.
- The package MUST NOT enable `embed-languages`.
- The packaged crate MUST include `build.rs`, the `.uff` grammar sources,
  `uffda.jsonc`, and `uffda.lock`.

Postconditions:

- Tests: `tests/distribution.rs` (`req:distribution-001`).
