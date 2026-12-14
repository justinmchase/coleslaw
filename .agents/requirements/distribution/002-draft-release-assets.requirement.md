---
id: distribution-002
title: Draft Release attaches cslw binaries and leaves the draft unpublished
spec_ref:
  - .agents/specifications/distribution.spec.md#release-draft
  - .agents/specifications/distribution.spec.md#cli-assets
---

# Draft release CLI assets

## Requirement

Preconditions:

- A push to `main` is not the version-bump commit (its message does not
  contain `[no ci]`).

Expected behavior:

- `.github/workflows/release-drafter.yml` MUST run on pushes to `main`, skip
  `[no ci]` commits, resolve the next SemVer with the semver CLI from merged
  pull-request labels (`major`, then `minor`, otherwise `patch`), and run
  `semver set`.
- The version-bump step MUST refresh the lockfile with `cargo update -p cslw`
  and MUST NOT run `cargo update` for `kith-runtime` or `uffda-runtime`.
- The draft body MUST keep `draft: true` and `prerelease: false`. The
  workflow MUST dispatch `repository_dispatch` event `release-binaries` and
  MUST NOT publish the draft.
- `.github/workflows/release-binaries.yml` MUST accept `repository_dispatch`
  type `release-binaries`, `workflow_dispatch`, and a bare SemVer tag push.
  It MUST build `cslw` for `x86_64-unknown-linux-gnu`,
  `aarch64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`,
  `aarch64-pc-windows-msvc`, `x86_64-apple-darwin`, and
  `aarch64-apple-darwin`.
- Asset names MUST use `cslw-{version}-{target}` and `.exe` on Windows. The
  workflow MUST attach `SHA256SUMS` and `install.sh` with `gh release upload`.
- The build MUST use `justinmchase/uffda/.github/actions/uffda-setup@0.11.2`
  at version `0.11.2` and MUST NOT pass `--features embed-languages` or
  otherwise enable `embed-languages`.
- `scripts/install.sh` MUST download the Linux `cslw` asset for `x86_64` or
  `aarch64` and MUST verify it against `SHA256SUMS`.
- `.github/actions/cslw-setup/action.yml` MUST install that asset onto `PATH`
  after checking `SHA256SUMS`.

Postconditions:

- Tests: `tests/distribution.rs` (`req:distribution-002`).
