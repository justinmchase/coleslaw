# Coleslaw

A constrained language for business applications. Its grammar is Uffda. It
runs on Kith. Components, scenes, and message dispatch stay Kith's. Coleslaw
adds domain declarations and the rules about which messages those declarations
may send.

Coleslaw is a Rust project on `uffda-runtime` and `kith-runtime`. It does not
reimplement those libraries. The published `uffda` CLI compiles the `.uff`
grammar, and the `cslw` binary embeds that grammar with
`uffda_runtime::embed::rust`. Hosts embed compiled `.clsw` the same way. See
[docs/embedding.md](./docs/embedding.md). `parse` and `check` are
implemented. `compile` and `run` execute
[counter-runtime.clsw](./examples/domain/counter-runtime.clsw) as one Kith
scene. Any other program fails with a diagnostic and writes nothing. Deno,
JSR TypeScript packages, and TypeScript host factories are not part of the
project.

## What is in this tree

Source files use `.clsw`. Projects use [clsw.jsonc](./clsw.jsonc) and
[clsw.lock](./clsw.lock). The grammar is
[src/grammar/application.uff](./src/grammar/application.uff) and
[src/grammar/domain.uff](./src/grammar/domain.uff). `clsw.jsonc` names Uffda's
grammar packages the way the published `uffda` CLI names them. That import map
is not a TypeScript dependency.

`cslw` commands are `parse`, `check`, `compile`, `run`, and `--version`. `fmt`
stays deferred. There is no `cslw lint` command. `parse` prints a syntax tree.
`check` resolves and checks
without constructing actors or starting host drivers. `compile` of the counter
program writes `counter-runtime.clsw.ast` and does not listen. `run` of that
program, or of the artifact, dispatches the scene: config comes from Process,
the counter lives in Store, the time comes from Clock, and one HTTP route is
served by Server. The command takes its identity from the path, so the scene
does not call `(id)`. The program has no deadline, so the scene does not
construct Timer. A program outside that scene fails with `this program is
outside the lowered counter scene`. Invalid input and runtime failure exit
nonzero.

## Services

An application imports a service. It does not implement one. A service cannot
be written in Coleslaw. The implementation is native Rust embedded in the app
runtime. The import names the service, its contract, and its mock separately:

```text
import "./example.cslw" ExampleService ExampleContract ExampleMock;
```

[examples/service/native.rs](./examples/service/native.rs) is that native
module. [examples/service/app.clsw](./examples/service/app.clsw) only imports
it. An application may import the service, the contract, or the mock with no
warning. A module that exports a `Service` or `Contract` name and does not
export a `Mock` name gets a convention warning from `cslw check` and
`cslw compile` (`service_warnings` in `src/check.rs`). The command still
succeeds, and a mock export is not required. "Triplet" is that naming
convention, not a checker rule.

## Settings and explicit composition

The [Types specification](./.agents/specifications/types.spec.md) defines the
value and identity model. It is a design contract, not implemented syntax yet.
[counter.clsw](./examples/domain/counter.clsw) is that design.
[counter-runtime.clsw](./examples/domain/counter-runtime.clsw) is the program
`compile` and `run` execute. Its state is the current Store document for that
process. It is not an event log, and it does not outlive the process.

```text
export config Settings {
  mode: ("job");
  jobName: (string);
}

export mode Batch: Job {
  jobs {
    ExampleJob example;
  }
}

export program Application {
  config Settings settings;
  arguments {
    0: settings.mode;
    1: settings.jobName;
  }
  mode settings.mode {
    "job" => Batch(settings.jobName);
  }
}
```

`ExampleJob` is a Kith component or a Rust host driver. It is not a
TypeScript module.

Config supports nested settings, Uffda patterns, and `secret` settings with
redacted diagnostics. Precedence is named flags, positional bindings,
environment input, then pattern defaults. Resolve selector settings first;
credentials needed only by unselected modes are not required.

The [config specification](./.agents/specifications/config.spec.md) treats
config as an object pattern: map source names to setting paths, merge raw
strings by precedence, then match and project them into canonical config
values. Patterns perform parsing and coercion, not the source-merging layer.
For example:

```text
githubAppId: Number? -> (toint (default _ 372035));
```

Here `Number` matches numeric text (`string & [Digit+]`); `toint` produces the
integer. Invalid supplied text must fail, not fall back to a default. The
[deploy approval config design](./examples/design/deploy-approval-config.clsw)
shows the full declaration, with credentials marked `secret` for redaction.
Unwrapped setting patterns and these common text-pattern names are specified
design syntax. The current grammar still uses the parenthesized form.

Reusable shapes and explicitly shaped mode parameters are specified:

```text
export shape JobName = (string);
export mode Batch(jobName: (JobName)): Job {
  jobs {
    ExampleJob example;
  }
}
```

Selection arguments match the ordered parameter shapes before construction.
The
[Job specification](./.agents/specifications/jobs.spec.md#explicit-job-selection-mappings)
also defines explicit dispatch, which the grammar does not implement yet:

```text
export context CounterContext {
  counter: Counter;
  manager: CounterManager(counter);
  export increment: IncrementJob(manager);
  export decrement: DecrementJob(manager);

  export mode JobMode(name: String): Job {
    jobs(name) {
      "inc" -> this.increment;
      "dec" -> this.decrement;
    }
  }
}
```

`this` is the running mode's owning context instance. Exactly one pattern must
match. Only the selected job's graph is reached.

Modes select resolvable kind descriptors: Web, Worker, Job, Events, or an
explicitly imported custom kind. Services, repositories, managers, and entry
points are explicitly composed. Only reached dependencies are constructed,
shared dependencies once. A service implementation is a Kith component or a
Rust host driver. Checking does not start it.

## Domain example

[counter.clsw](./examples/domain/counter.clsw) shows the specified design:
`identity id: UUID;`, `field count: NonNegativeInteger = 0;`, reusable `rule`
patterns, command input and metadata blocks, and a named event projection.
The identity is supplied, not minted inside a handler.

That design syntax is not executable. The runtime example preserves the
earlier context, aggregate, manager, and controller source. A controller
causes one manager operation; the manager causes one aggregate command. Each
of those steps is a message send. Patterns and expressions are Uffda's, and
Coleslaw does not ship a private evaluator.

The shell example at [examples/shell/app.clsw](./examples/shell/app.clsw) shows
config, a short mode label, and one selected job. The job is a host driver,
not a file in this repository.

## Embedding

`cslw` runs from raw `.clsw` source, from a `.clsw.ast` artifact, or from AST
embedded by `cslw::embed::rust`. The recipe is
[docs/embedding.md](./docs/embedding.md).

## Install

GitHub Releases ship the `cslw` binary. A host links the same
[`cslw`](https://crates.io/crates/cslw) package from crates.io for
`cslw::embed::rust`. There is no JSR package.

Linux (x86_64 or aarch64):

```sh
curl -fsSL https://github.com/justinmchase/coleslaw/releases/latest/download/install.sh | bash
cslw --version
```

Installs `cslw` to `~/.local/bin` by default. Other platforms use the
`cslw-setup` GitHub Action.

### Maintainers: publish a release

Release tags are bare SemVer (for example `0.1.0`). The **Draft Release**
workflow uses GitHub's built-in release notes generator. PR creators choose
version labels: `major` takes precedence over `minor`; otherwise the next
release is a patch. Labels are considered across merged PRs since the latest
stable published release tag. With no stable release, the baseline is
`0.0.0`. The workflow does not label PRs.

1. Merge to `main` so **Draft Release** updates the draft, bumps `VERSION`
   and the `cslw` package version, and dispatches `release-binaries`.
2. Confirm `cslw-*`, `SHA256SUMS`, and `install.sh` on the draft (re-run
   **Release Binaries** from Actions if needed). Do not publish until those
   assets are attached.
3. Publish the draft. That creates the git tag, becomes the latest install
   target, and triggers crates.io publish of `cslw`. It does not publish to
   JSR.

## Specifications

Specifications are authoritative. See the
[specification index](./.agents/specifications/README.md). The
[implementation plan](./docs/implementation-plan.md) records the removed Deno
slice. Do not treat it as the current build plan.

The application-shell requirements state the `cslw` contract. `tests/compiler.rs`
cites them.
