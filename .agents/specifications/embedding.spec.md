# Embedding

This chapter states how Coleslaw compiles to disk and how a Rust host may
embed those artifacts. It covers the three run modes. Grammar engines,
patterns, and matching stay Uffda's. Components, scenes, and dispatch stay
Kith's. See [overview](./overview.spec.md#compilation) and
[application shell](./application-shell.spec.md#cli-and-artifacts).

## Conventions

The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in all
capitals.

## Run modes

Three run modes MUST stay available. Precompile and embed are optimizations.
They MUST NOT replace running from source. Every public parse, check,
interpret, and execute API MUST stay available at runtime.

- **From source.** `cslw run` of a `.clsw` file MUST parse and check that
  source, interpret the Coleslaw AST into a Kith scene, and execute it.
- **From precompiled AST.** `cslw compile` MUST write a versioned Coleslaw AST
  artifact and MUST NOT lower it to Kith. `cslw run` of that artifact MUST load
  the Coleslaw module, interpret it, and execute it, and MUST NOT parse the
  `.clsw` source again.
- **Fully embedded.** A host build MAY embed compiled `.clsw.ast` artifacts.
  Running an embedded module MUST use the same interpret and execute path as an
  artifact. Embedding MUST NOT remove the other two modes.

Expressions MUST stay pure and synchronous. Side effects MUST go through
components. An application imports a service with the ordinary import
`import "./example.cslw" ExampleService ExampleContract ExampleMock;` and MUST
NOT author the service. A service cannot be implemented in Coleslaw. Its
contract, component, and mock are native and embedded in the app runtime. The
example is [examples/service/native.rs](../../examples/service/native.rs); the
application only imports it. The interpreter MUST NOT special-case
standard-library commands, including `@Log`,
`@Write`, `@Err`, and `@ReadLine`. Stdio stays the Coleslaw standard service
triplet described in [services](./services.spec.md#stdio-packaging).

## Grammar embedding

The published `uffda` CLI MUST compile Coleslaw's `.uff` grammar to `.uff.ast`
on disk. The `cslw` build MUST embed that grammar by calling
`uffda_runtime::embed::rust`. It MUST NOT enable Uffda's `embed-languages`
Cargo feature. That feature ships Uffda's product grammars; it does not embed
Coleslaw.

The embedded set MUST be the resolved declaration closure, including dependency
modules. Generated Rust MUST keep each original `.uff.ast` record and a native
`ModuleDeclaration` constructor that does not decode the codec at the call
site. Parsing a `.clsw` file MUST NOT load grammar packages, read the grammar
lockfile, apply the grammar import map, or call `Resolver::load_graph` for
that closure. Linking the closure is build work. Runtime MAY compile the
embedded declarations into a `CompiledModuleGraph` when parsing source.

Direct Uffda git dependencies of this crate MUST pin tag `0.11.2` and version
`0.11.2`.

## Coleslaw embedding

`cslw compile` is the compile-to-disk step for a Coleslaw program. The `cslw`
library MUST expose `embed::rust` for a host `build.rs`. The function MUST read
a directory of `.clsw.ast` artifacts and write Rust a host can `include!`.

That Rust MUST include the original artifact text and native constructors for
the artifact documents. Those constructors MUST NOT decode JSON at the call
site. A missing artifact tree, a non-`.clsw.ast` tree, or an artifact that is
not a Coleslaw module document MUST fail. JSON files MUST NOT be an embedding
fallback.

A host MUST be able to run a native document the same way `cslw run` runs a
precompiled artifact: reject an incompatible `version`, reject a dependency
that is not present, interpret the `module`, and execute the Kith scene.
