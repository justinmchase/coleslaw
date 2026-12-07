# Services

This chapter defines services: capabilities an application imports and does not
author. A shareable service is a triplet — a contract, a component, and a mock —
provided outside the application. It covers that import, the two kinds of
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
  stdin, stdout, and stderr. Job modes bind it in a `services` section, for
  example `Stdio stdio;`, and jobs send to that binding.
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

A shareable service is a triplet. The contract is the in/out protocol. The
component fulfills that contract. The mock stands in for the component under
test. Those three are authored outside the application, in a native module or
in a package built and tested on its own. Application source imports the
service. It does not author the triplet.

```text
import service "specifier" Payments;
```

- An application MUST import a service with `import service`, one quoted
  specifier, and exactly one name. That name denotes the whole triplet.
- The application MUST NOT import the contract, the component, and the mock as
  separate names. Application source MUST NOT declare `contract`, `component`,
  or `mock`, and MUST NOT declare a service body: no operations and no
  technology.
- A mode binds that imported name in its `services` section, such as
  `Payments pay;`. The binding names the service. It does not supply a body.
- `Stdio` is the ambient standard triplet under
  [stdio packaging](#stdio-packaging). An application binds `Stdio` without
  `import service`. An application MUST NOT import `kith:stdio`, including
  `import service "kith:stdio" …`.
- The specifier MUST be a non-empty quoted string. It MUST NOT name a
  TypeScript module. The imported name MUST be unique in the module, as every
  imported name is (see [modules](./modules.spec.md#imports-and-exports)).
- Checking this import MUST NOT require the specifier to resolve to a module
  export, and MUST NOT require a package to export a contract, a component, or
  a mock. How a package publishes the triplet is open (see
  [open questions](#open-questions)).

## The imported contract

The contract belongs to the imported triplet. Application source does not
declare it.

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

- The component and the mock are the other two parts of the imported triplet.
  Application source MUST NOT contain either body.
- An implementor MUST be able to provide an implementation of any imported
  service, for any technology, configured from the program's config. That
  implementation is the triplet's component, or a Rust host driver registered
  the way Kith's built-ins are. It is not application source.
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
- **Service packages.** How a shareable package publishes the triplet, which
  names it exports, and whether a checker requires the mock beside the
  contract. The import form does not decide this, and checking MUST NOT invent
  that rule.
