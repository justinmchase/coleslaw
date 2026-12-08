# Services

This chapter defines services: capabilities an application imports and does not
author. A shareable service is conventionally a triplet — a contract, a
component, and a mock — provided outside the application, as three imported
names. A service cannot be implemented in Coleslaw. It covers that import, the
two kinds of
operation, who may call each, and what happens when an operation fails. Time,
new identities, and seeded randomness are Kith edges, not services this chapter
provides. Terms are defined in the [glossary](./glossary.spec.md).

## Conventions

The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in all
capitals.

## Stdio packaging

Process standard streams are Coleslaw's standard `Stdio` service: the full
service triplet (contract, component, and mock). It is ambient in the language.
Programs MUST NOT import `kith:stdio` (or `Stdout` / `Stdin` / `Stderr` from
Kith) for this edge.

- The service is named `Stdio`. One component exposes separate ports for
  stdin, stdout, and stderr. It is ambient, so an application does not import
  it, but the mode still constructs the binding it uses, for example
  `stdio = Stdio()`, and the job names that binding. The interpreter MUST NOT
  invent a `stdio` port the source does not bind.
- Jobs write and read with:

  ```text
  send to stdio @Log "hi";
  send to stdio @Err "whoops";
  send to stdio @ReadLine;
  ```

  `@Log` writes the text plus a newline on stdout. `@Write` writes the text
  on stdout without a newline. `@Err` writes the text plus a newline on
  stderr. `@ReadLine` reads a line from stdin. Text is the normal encoding;
  Coleslaw source MUST NOT call `utf8_encode` for these sends. Expressions
  MUST NOT touch stdio.
- The mock of the triplet stands in for `Stdio` under test. The live
  component is what `cslw run` binds for a Job mode.

## Importing a service

A shareable service is conventionally a triplet. The contract is the in/out
protocol. The component fulfills that contract. The mock stands in for the
component under test. Each of those is its own import. "Triplet" names that
convention. It is not a checker rule, and a module is not required to export
a mock.

A service cannot be implemented in Coleslaw. The implementation is native and
is embedded in the app runtime, as
[native implementation](#native-implementation) specifies. Application source
only imports it.

```text
import "./example.cslw" ExampleService ExampleContract ExampleMock;
```

- That import is the ordinary import of separate names. `ExampleService`,
  `ExampleContract`, and `ExampleMock` are each their own import. Coleslaw
  MUST NOT add a `service` keyword, MUST NOT give a service a second import
  form, and MUST NOT treat one imported name as the whole triplet.
- The specifier of a native service module ends in `.cslw`. That is not a
  Coleslaw source file (those use `.clsw`). Checking MUST NOT parse a `.cslw`
  module as Coleslaw, MUST NOT require the file to exist, and MUST NOT require
  it to export any name, including a mock.
- A `.clsw` import still follows the ordinary export rules in
  [modules](./modules.spec.md#imports-and-exports). Each imported name MUST be
  unique in the importing module.
- An application MAY import the service, the contract, the mock, or any subset
  of those names. That import MUST NOT warn. Checking MUST NOT require the
  import to include a mock.
- Application source MUST NOT declare `contract`, `component`, or `mock`, and
  MUST NOT declare a service body: no operations and no technology.
- A mode constructs the imported service in its `services` section, such as
  `example = ExampleService()`. The binding names the service. It does not
  supply a body.
- `Stdio` is the ambient standard service under
  [stdio packaging](#stdio-packaging). An application binds `Stdio` without
  importing it. An application MUST NOT import `kith:stdio`.

## Exporting a service

The creator of a service exports the names an application imports. The mock is
there so an application can import it for tests. Checking warns the creator
who ships the service or the contract and leaves the mock out. It does not
warn an application that only imports those names.

- When a module's exports include a name ending in `Service` or `Contract` and
  include no name ending in `Mock`, `cslw check` and `cslw compile` MUST warn
  and MUST still succeed. The warning is `service_warnings` in `src/check.rs`,
  printed on the standard error. There is no `cslw lint` command. The warning
  looks only at names that module exports.
- The warning MUST NOT look at imports. Importing the service, the contract,
  the mock, or any subset MUST NOT warn.
- The warning MUST NOT fail the command, and it MUST NOT require a mock export
  to exist. A module that exports neither a service nor a contract is not
  warned for lacking a mock.

## Native implementation

A service cannot be implemented in Coleslaw. The contract, the component, and
the mock are native and are embedded into the app runtime. The application
only imports them.

[examples/service/native.rs](../../examples/service/native.rs) is that native
module for `./example.cslw`. It builds `ExampleContract`, `ExampleService`, and
`ExampleMock` as Kith values and embeds them on the program the runtime runs.
[examples/service/app.clsw](../../examples/service/app.clsw) is the application.
It contains only the import above and a mode binding. It does not contain a
service body.

- The native module MUST be Rust embedded in the app runtime, the way
  [Stdio](#stdio-packaging) is embedded, not a `.clsw` file of service-layer
  code and not a TypeScript module.
- The application MUST NOT author the contract, the component, or the mock.
- Embedding the native module MUST NOT require the runtime to parse `.cslw` as
  Coleslaw, and MUST NOT require a mock export to be present for checking to
  succeed.

## Wiring the imported contract

When `cslw run` interprets an application whose mode binds an imported
service, the mode constructs that service as `example = ExampleService()` and
constructs the job with it, as in `ping = Ping(example)`. `example` is that
service. That binding is a port on the job component. The mode component
holds the job. The Kith program MUST include the service's native contract,
and the scene MUST fill the job's port with the component that fulfills it.

- The port expects the contract. The child is the component the mode
  constructs. `example = ExampleService()` is filled with `ExampleService`.
  It is not filled with `ExampleMock`.
- The mock is embedded with the native module. `cslw run` MUST NOT construct
  the mock unless the mode binds the mock's own name.
- The job's send MUST pass through as a message on that port. The interpreter
  MUST NOT interpret the command.
- The embedded contract uses Kith's `in` and `out` transitions.
  `ExampleContract` accepts `Ping`, and an `out` of that phase allows the
  component's reply. Checking still does not parse `.cslw`.
- A module that imports a service and declares a mode, but no application,
  MUST NOT lower a scene.

## The imported contract

The contract is its own imported name. Application source does not declare it.

- The contract names the service's operations.
- An operation MUST have a name unique within its service, a kind, either query
  or effect, a shape for its input, and a shape for its output.
- The contract MUST NOT name a technology. Which database, broker, or provider
  fulfills it is outside the application.
- An outcome the domain cares about, such as a declined payment or a missing
  record, MUST be part of the operation's output shape, usually as one of its
  alternatives. It is a result, not a failure.
- A query returning collections MUST declare a bounded read endpoint with
  declared offset pages or cursor batches, selected nested collections, and
  opt-in filters and sorting under [queries](./queries.spec.md). The service
  edge MUST validate those bounds; a manager MUST NOT fetch an unlimited result
  and slice it afterwards.

## Queries and effects

The two kinds separate asking the world from changing it, so that a change to
the world only ever follows a change to the program.

- A query asks: it returns information and MUST NOT change anything the program
  or the world can observe. A query MAY return a different result each time it
  is called; that is variation at the program's edge.
- An effect changes the world outside the program, such as sending an email or
  charging a card.
- Managers and internal-event reactors MAY call queries. External-event reactors
  MUST NOT call queries directly; they invoke managers only.
- Only reactors handling internal events MAY call effects. Such a reactor reacts
  to events that have already been saved, so an effect never happens for a
  change the program then refuses. External-event reactors invoke managers only
  (see [reactors](./reactors.spec.md#external-events)).
- Nothing else MAY call a service operation: not controllers, consumers, or
  jobs, which go through managers, and not aggregates, projections, monitors,
  expressions, or config.
- The runtime MAY call a query of a service for a controller's authentication
  step (see [controllers](./controllers.spec.md#authentication)); the controller
  itself never calls it.
- Runtime services, such as the state store, are called only by the runtime and
  are outside these rules (see [runtime](./runtime.spec.md)).
- A service MUST NOT call back into the program.

## Effects and repeats

Events are delivered to reactors at least once, so a reactor may call the same
effect again for the same event.

- When a reactor calls an effect, the runtime MUST make the event that caused
  the call available to the implementation, identified by its aggregate's kind
  and identity and its version. It MUST also provide the reactor's context and
  name, the calling state, and its visit count, counting from one. Together
  these identify one effect step, distinguishing a repeat from another call for
  the same event.
- An effect's implementation SHOULD give the same result when called again for
  the same effect step, without repeating the change, for example by passing
  that step's identification to a provider as an idempotency key.

## Implementations

- The component and the mock are their own imported names. Application source
  MUST NOT contain either body. Both are native, as
  [native implementation](#native-implementation) specifies.
- An implementor MUST be able to provide an implementation of any imported
  service, for any technology, configured from the program's config. That
  implementation is the native component embedded in the app runtime, or a
  Rust host driver registered the way Kith's built-ins are. It is not
  application source, and it is not Coleslaw.
- Which implementation a process uses MUST be chosen by its config, so the same
  program can use, for example, an in-memory implementation locally and a
  database in production. The mode binds the imported service name. It does not
  spell the technology. The host driver is a Kith child or a registered Rust
  host driver, not a TypeScript import (see
  [startup](./startup.spec.md#services)).
- A service MUST be constructed only when the selected mode reaches it (see the
  overview's [modes](./overview.spec.md#modes)).
- Values crossing a service boundary MUST match the operation's shapes, in both
  directions. A value that does not is a failure of the call (see
  [failure](#failure)).
- An operation's shapes MAY accept values that are not data, such as a handle
  from a host library (see
  [patterns as types](./patterns-as-types.spec.md#services-are-the-edge)).

## Provided services

A command needs the current time and, where it asks for one, a new identity.
Pure expressions cannot produce either. Coleslaw does not provide a clock, an
identity service, or a random service, and it does not reimplement Kith's.

- **Clock.** The current time is Kith's `Clock` in `kith:time`. `"Now"` replies
  with an instant. `"Zone"` replies with the frozen process zone. A command
  receives time from that child. A checker scripts the replies. A program MUST
  NOT obtain the time any other way. There is no second clock and no wall read
  inside an expression.
- **Identity.** A new identity is Kith's `id` function, called where the
  command needs one. An aggregate MUST NOT mint one inside its handler. New
  identities MAY also be obtained by explicit Type construction or runtime
  repository allocation at the creation boundary (see
  [Types](./types.spec.md#construction)). These mechanisms MUST NOT run within
  aggregate decisions or conflict retries and MUST NOT grant other domain code
  unrestricted service access.
- **Random.** Seeded randomness is Kith's `Random` component, which a checker
  can fix. `Crypto` stays the `"Random" n` byte reply. `(rand Lo Hi)` stays
  Kith's range draw. Coleslaw MUST NOT reimplement any of them.
- **Timer.** A deadline is Kith's `Timer` or one `send after`. Coleslaw does
  not define a second timer. See the [index](./README.md#not-chapters).

## Failure

An operation fails when it cannot give a result its output shape accepts: the
provider is unreachable, it times out, or a value crossing the boundary does not
match its shape.

- A failed call is not a business outcome. Whatever made the call MUST fail with
  an error naming the service, the operation, and why.
- A manager whose query fails ends as failed (see
  [managers](./managers.spec.md#results)). A reactor whose call fails has not
  handled the event, which is delivered again.
- The runtime MUST NOT retry a failed call as another step of the same
  invocation. Repeats of domain operations come from redelivery to consumers or
  reactors. A later relay or delivery attempt MAY call a runtime service again
  for a pending record; it is not a retry of a domain step.

## Open questions

- **Streams and long results.** Whether a query may return a sequence too long
  to hold at once, such as every record in a table, and how a manager consumes
  it.
