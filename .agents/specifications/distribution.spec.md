# Distribution

This chapter defines how Coleslaw drafts a GitHub Release, attaches the `cslw`
CLI, and publishes that same package to crates.io. Language semantics stay in
the other chapters. Grammar embedding stays in
[embedding](./embedding.spec.md#grammar-embedding).

## Conventions

The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in all
capitals.

## Release draft

Operators install a binary. Hosts link a library. Coleslaw ships both from one
crate, `cslw`, the same shape as Uffda's published library package. There is
no second runtime crate.

- A release tag is the SemVer in the `cslw` package version, with no leading
  `v`. `VERSION` MUST contain that same SemVer.
- A push to the default branch drafts the next release. The draft tag is the
  next SemVer after the latest published stable release. `major` or `minor`
  labels on pull requests merged since that release select the bump;
  otherwise the bump is `patch`. With no stable published release, the
  baseline is `0.0.0`. Draft releases MUST NOT be version baselines. The
  workflow MUST NOT apply labels.
- The version-bump commit MUST run `semver set` so `.github/version.yml`
  rewrites `VERSION` and the `cslw` package version. That rewrite MUST NOT
  change the `kith-runtime` or `uffda-runtime` pins. The commit message MUST
  contain `[no ci]` so the draft workflow does not run again for that commit.
- Draft version resolution MUST skip SemVer values that already have a
  published release or an existing git tag.
- Publishing the draft creates the git tag. Attaching CLI assets leaves that
  draft unpublished. The draft workflow MUST dispatch `repository_dispatch`
  event `release-binaries` and MUST NOT publish the draft.

## CLI assets

- Each release MUST attach `cslw-{version}-{target}` for the host targets
  below, `SHA256SUMS`, and `install.sh`. Windows assets use a `.exe` suffix.
- Targets: `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
  `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`,
  `x86_64-apple-darwin`, `aarch64-apple-darwin`.
- `install.sh` installs the Linux asset for the host architecture after
  checking `SHA256SUMS`.
- The release build MUST compile the grammar with the released `uffda` CLI
  at tag `0.11.2`, then embed it with `uffda_runtime::embed::rust` as
  [embedding](./embedding.spec.md#grammar-embedding) specifies. It MUST NOT
  enable Uffda's `embed-languages` feature.
- `cslw --version` MUST print the package version. Release asset names use
  that same version.

## Crates publish

- The `cslw` package MUST be publishable (`publish = true`). GitHub Releases
  still ship the product binary; crates.io publishes the library a host
  links for `embed::rust`.
- `kith-runtime` MUST declare crates.io `version = "0.1.3"` and git tag
  `0.1.3`. That pin MUST NOT move past `0.1.3` in this repository's manifests.
- Direct `uffda-runtime` dependencies MUST declare crates.io
  `version = "0.11.2"` and git tag `0.11.2`, as
  [grammar embedding](./embedding.spec.md#grammar-embedding) requires. Those
  pins MUST NOT move past `0.11.2`.
- Publishing a GitHub Release MUST publish `cslw` to crates.io with trusted
  publishing. The publish build MUST run the released `uffda` CLI at tag
  `0.11.2`, because the crate build compiles the grammar. It MUST NOT enable
  `embed-languages`.
- Coleslaw has no JSR package. Publish MUST NOT publish to JSR, and MUST NOT
  restore a Deno or TypeScript package. A failed publish command MUST fail
  the workflow.

## Open questions

- Whether a later split should leave `publish = false` on a CLI-only package
  and publish a separate library crate, as Kith does with `kith-runtime`.
  This repository has one crate, so the published package is `cslw`.
