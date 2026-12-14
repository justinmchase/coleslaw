# Coleslaw agent instructions

Coleslaw is a constrained language for business applications. It is a Rust
project on [Uffda](https://github.com/justinmchase/uffda) (`uffda-runtime`) and
[Kith](https://github.com/justinmchase/kith) (`kith-runtime`). It does not
reimplement those libraries.

Deno, JSR TypeScript packages, and TypeScript host factories are removed. Do
not restore them, and do not add a second compiler. The `cslw` crate is the
compiler and the CLI. GitHub Releases ship that binary. crates.io publishes
the same package. There is no JSR package.

## Specifications

This repository follows the specs method, as declared in `.agents/SPECS`
(<https://github.com/justinmchase/specs>).

- Authority, highest first: specifications (`.agents/specifications/`),
  requirements (`.agents/requirements/`), tests, implementation. Never change a
  lower layer to contradict a higher one; if a request conflicts with the
  specification or a requirement, ask before proceeding.
- A behavior change updates the specification or requirement that covers it in
  the same change as the code.
- Tests cite the requirements they verify with `req:{id}`.
- Before writing specifications or requirements, use the `specs` and
  `requirements` skills. Without the plugin installed, read them at
  <https://raw.githubusercontent.com/justinmchase/specs/v1/skills/specs/SKILL.md>
  and
  <https://raw.githubusercontent.com/justinmchase/specs/v1/skills/requirements/SKILL.md>.

## Releases

- Never create, push, or move git tags manually. Tags are created by the release
  process (Draft Release + Release Binaries) and GitHub release tags are
  immutable, so a stray tag permanently burns that version.
- Never mark a release as a pre-release unless its version carries a `-pre.N`
  suffix (for example `0.3.0-pre.1`). Demoting a normal version such as `0.2.7`
  to a pre-release is not allowed.
- To change the next version, use Draft Release's `major` / `minor` / `patch`
  PR labels rather than editing tags or version files by hand.
- Do not publish to crates.io or JSR by hand. Publishing the GitHub draft
  triggers crates.io publish. This repository has no JSR package.
