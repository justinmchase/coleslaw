---
id: distribution-003
title: Publishing the GitHub release publishes cslw to crates.io and not JSR
spec_ref: .agents/specifications/distribution.spec.md#crates-publish
---

# crates.io publish without JSR

## Requirement

Preconditions:

- A GitHub Release has been published, or a maintainer runs the publish
  workflow by hand.
- `kith-runtime` 0.1.3 and `uffda-runtime` 0.11.2 are the crates.io versions
  named by the manifest pins.

Expected behavior:

- `.github/workflows/publish.yml` MUST run on `release` type `published` and
  on `workflow_dispatch`.
- It MUST publish with `cargo publish -p cslw --locked` using crates.io
  trusted publishing (`id-token: write`, environment `crates-io`).
- When the event is a published release, the `cslw` package version MUST
  match the release tag with an optional leading `v` removed.
- The publish job MUST install the released `uffda` CLI at tag `0.11.2`
  via `justinmchase/uffda/.github/actions/uffda-setup@0.11.2` before
  `cargo publish`, and MUST NOT enable `embed-languages`.
- The workflow MUST NOT publish to JSR. It MUST NOT invoke `jsr publish`
  or `npx jsr`.
- A failed command in that workflow MUST fail the job. The workflow MUST
  NOT capture `status=$?` after an `if` whose failing condition has no
  `else`, because that capture reads the `if` status, which is success.

Postconditions:

- Tests: `tests/distribution.rs` (`req:distribution-003`).
