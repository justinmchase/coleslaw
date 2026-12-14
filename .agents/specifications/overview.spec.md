# Overview

This chapter states what Coleslaw is for, the principles every other chapter
follows, the layers a program is made of and what each may cause, and how
programs run. Terms are defined in the [glossary](./glossary.spec.md).

## Conventions

The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in all
capitals.

## Purpose

Coleslaw is a language for writing business applications: the web, CRUD, and
line-of-business systems whose value lies in their domain rules rather than in
their infrastructure. A Coleslaw program declares a domain (its aggregates),
the business operations over it (its managers), the ways the outside world
reaches it (its controllers, consumers, and jobs), its internal queues and
reactions to events, its configuration, and the modes it can run in. One
process runs that program in one mode, as a Kith scene.

Coleslaw is built with Uffda: its grammar is a Uffda language, and it uses Uffda
patterns as its types and Uffda expressions as its expression language.

## Project

Coleslaw is a Rust project. Its compiler and checker depend on `uffda-runtime`
and `kith-runtime`. Uffda supplies the grammar engine, patterns, expressions,
and matching. Kith supplies components, scenes, and message dispatch.

- Coleslaw MUST NOT reimplement, vendor, or replace those libraries.
- The published `uffda` CLI MUST compile the `.uff` grammar. The `cslw` build
  MUST embed that grammar's resolved declaration closure with
  `uffda_runtime::embed::rust`, as
  [grammar embedding](./embedding.spec.md#grammar-embedding) states, so process
  start does not load packages, read a lockfile, re-resolve imports, or
  re-link that graph. It MUST NOT shell out to `uffda` to parse a `.clsw`
  file, and it MUST NOT enable Uffda's `embed-languages` feature.
- Draft GitHub Releases and crates.io publish of this package follow
  [distribution](./distribution.spec.md).
- Coleslaw MUST NOT depend on Deno, load a TypeScript package, or use a
  TypeScript module as a host factory. It MUST NOT keep a second compiler.
- A service implementation MUST be a Kith component or a Rust host driver
  registered the way Kith's built-ins are.

## Principles

- **A constrained universe.** Each layer can express only what belongs to it.
  The language, not convention, keeps business logic out of controllers and
  infrastructure out of aggregates.
- **State machines are the only logic.** Choosing what happens (which events are
  emitted, whether a command is rejected, which state comes next) MUST be done
  by a handler in a state machine. No other construct chooses what happens.
- **Patterns may choose values.** A pattern's alternatives MAY choose a value
  anywhere: a default that depends on another setting, a fallback for a missing
  value, or which shape an input has. Choosing a value computes it and has no
  effect, so it is not logic in the sense above.
- **The ubiquitous language.** Declarations are named in the domain's terms, and
  Coleslaw's own keywords are the vocabulary of domain-driven design, with the
  meanings the glossary gives them.
- **Patterns are types.** Every shape (a field, a payload, a parameter) is a
  Uffda pattern, and checking a value against a shape means matching the
  pattern.
- **Expressions are pure.** Expressions compute values and have no side effects.
  Program effects are explicit: aggregates emit events; managers and internal
  reactors send commands or enqueue messages; and managers and reactors call
  services.
- **Composition, not inheritance.** Reuse and extension MUST be by composition:
  importing a declaration and using it, wrapping it, or listing it in something
  larger, such as a context gathering members or a mode gathering entry points.
  No declaration MAY inherit from, override, or reach into another. Where a
  component is meant to be extended, it MUST say so with an explicit point of
  composition, such as a service another module implements or an extension the
  runtime accepts, rather than leaving its parts open to be replaced.
- **One source of truth.** A Coleslaw program is the only definition of its
  domain. Compiled forms are build outputs, never edited and never treated as
  sources. Programs are text, so they version and merge like any other code.

## Layers

| Layer      | Holds                                                                | May use                                              |
| ---------- | -------------------------------------------------------------------- | ---------------------------------------------------- |
| Config     | The settings a process runs with, parsed from its input              | Patterns and expressions only                        |
| Controller | Routes, authentication, authorization, middleware                    | Managers, projections                                |
| Consumer   | The handling of messages from the program's own queues                | Managers                                             |
| Job        | A named unit of work that runs once                                  | Managers                                             |
| Manager    | Business operations: bind inputs, send one aggregate a command       | One aggregate, projections, service queries, and queues |
| Reactor    | Reactions to internal or external events, as state machines          | Internal: managers, aggregates, projections, queries, effects and queues; external: managers only |
| Aggregate  | Identity, fields, commands, events, a state machine, invariants      | Patterns and expressions only                        |
| Projection | A read model derived from aggregates' stored state                   | Patterns and expressions only                        |
| Service    | An imported triplet: contract, component, and mock. The application does not author it | Nothing in the program                               |

## Dependency rules

These rules say who may cause what. Each allowed step is a message send on the
Kith scene (see [execution](#execution-model)). A direct call is not a second
way to cause behavior.

- Controllers, consumers, and jobs MUST change the domain only through managers.
  They MUST NOT send commands to aggregates or call services directly.
- Controllers MAY read projections directly. Consumers and jobs read through
  managers.
- A manager operation binds its input, chooses the aggregate it concerns, and
  progresses it by sending it at most one command. It MAY enqueue messages
  atomically with that command when it is accepted and emits events. An ignored
  zero-event command MUST enqueue nothing. Any logic it needs beyond that MUST
  be expressed as a state machine that lasts for the invocation (see
  [managers](./managers.spec.md)).
- A reactor is registered for internal or external events, and its logic MUST
  be expressed as one or more state machines. An internal-event reactor may
  progress aggregates by sending commands, read projections, call services,
  invoke managers, and send queue messages. An external-event reactor MUST
  invoke managers only, so it translates a foreign vocabulary at the program's
  boundary (see [reactors](./reactors.spec.md#external-events)).
- Service operations are queries or effects. Managers and internal-event
  reactors MAY call queries; only internal-event reactors MAY call effects, so
  the world changes only after the program has (see
  [services](./services.spec.md)).
- A reactor MUST NOT run inside the transaction of the command whose event it
  reacts to. Each command a reaction sends is its own transaction, so one
  command still changes one aggregate (see [reactors](./reactors.spec.md)).
- An aggregate MUST NOT call managers, services, or other aggregates. It refers
  to another aggregate only by that aggregate's identity.
- An aggregate's handling of a command MUST be deterministic: given the same
  state and the same command, it emits the same events. Anything
  nondeterministic, such as the current time or a new identity, MUST arrive in
  the command.
- One command changes one aggregate. Consistency across aggregates is eventual:
  a reactor reacts to one aggregate's events by sending commands to others, or
  a consumer handles a queued message through a manager.
- A service MUST NOT call back into the program's layers.
- Config MUST NOT depend on any other layer. Services, and through them the rest
  of the application, are constructed from config.

## Startup

Starting a process is itself a pipeline, with the program's declarations as its
stages:

1. **Input.** The runtime gathers the process's input: its command-line
   arguments and its environment variables, plus any sources extensions add,
   such as a `.env` file. When more than one supplies the same setting, the
   command line MUST win over the environment, and by default the environment
   over any added source.
2. **Config.** The input selects a mode, and is parsed into the program's config
   by matching it against the config declaration, for the settings that mode
   reaches. Input that does not match MUST stop the process before anything else
   is constructed, with a diagnostic naming what did not match.
3. **Application.** From the config, the pipeline constructs the application:
   the services and reached queue and event-source implementations, then the
   managers and reactors composed of them, then the entry points that reach
   those declarations.
4. **Run.** The application is handed to the runtime, which runs it as the
   selected mode.

- Each stage MUST depend only on the stages before it.
- Startup MUST be free of side effects other than constructing services. In
  particular, no command is handled and no request is served until the run
  stage.
- The [config](./config.spec.md) and [startup](./startup.spec.md) chapters make
  this pipeline precise.

## Modes

A mode is one way a program can run, such as serving an API or running jobs.
This follows the mode pattern of a
[hybrid microservice](https://justinmchase.com/2023/03/11/hybrid-microservice-architecture/):
one program declares every mode it can run in, and each process runs exactly one
of them.

- A program MUST declare the modes it supports, each named and of one kind.
  Its input selects one through a program mapping or by declaration name, or
  gets the single declared or selector-pattern default (see
  [modes](./modes.spec.md)).
- Coleslaw defines four kinds of mode. Others MAY be defined later.

  | Kind   | Runs                                                                 | Entry points |
  | ------ | -------------------------------------------------------------------- | ------------ |
  | Web    | Serves requests until stopped                                        | Controllers  |
  | Worker | Handles messages from queues until stopped                           | Consumers    |
  | Job    | Runs the one job its input names, then exits with that job's outcome | Jobs         |
  | Events | Handles events from an event source until stopped                    | Reactors     |

- Each mode's entry points MUST exist only in that mode: controllers only in Web
  mode, consumers only in worker mode, and jobs only in job mode.
- Internal-event reactors run in one of two ways, and the config, not the
  program, MUST decide which. The same program MUST run either way without
  change.
  - **Distributed.** Processes that save events publish them to an event source,
    such as a Kafka topic provided by a service, and a separate process in
    events mode receives them and runs the reactors. This suits production,
    where producing and consuming scale as separate services.
  - **In process.** The process that saved the events runs the reactors itself,
    with no event source. This suits running locally, with the whole program in
    one process and its storage in memory.
- Either way, reactions follow the same rules: each runs after the event it
  reacts to is saved, events reach each reactor in order per shard key (see
  [reactors](./reactors.spec.md#order)), and the program cannot tell which way
  it is running.
- External-event reactors run in events mode, receiving events from their
  configured external sources. They are not run by the process that saves this
  program's aggregate events (see [reactors](./reactors.spec.md#external-events)).
- Events are delivered to reactors at least once. The runtime MUST NOT promise
  more, whichever way reactors run and whatever an event source offers.
  Reactors MUST tolerate repeated steps without repeating a business change
  that has already happened; step results and reaction paths may differ on
  redelivery. An internal event is identified by its aggregate's kind and
  identity and its version. An external event is identified by its source and
  that source's stable event identity.
- A job's schedule is not part of the program. Whatever starts the process, such
  as cron or a deployment's migration step, decides when a job runs.
- The runtime MUST construct only what the selected mode reaches: its entry
  points, the managers they use, and the services those managers use. A service
  no entry point of the mode reaches MUST NOT be constructed, so a process never
  needs the configuration of, or a connection to, a service it does not use.
- Every mode runs the same program. Processes running different modes of one
  program MAY therefore share the program's storage, such as aggregates' stored
  state, directly: they cannot disagree about its shape.

## Services from implementors

Coleslaw does not choose an application's technologies, and an application does
not author service-layer code. A shareable service is conventionally a triplet
— contract, component, and mock — imported as separate names (see
[importing a service](./services.spec.md#importing-a-service)). The
implementation is native and embedded in the app runtime. It is not written in
Coleslaw.

- An application MUST import a service with the ordinary import
  `import "./example.cslw" ExampleService ExampleContract ExampleMock;` and
  MUST NOT declare the contract, the component, or the mock. Each of those
  names is its own import. There is no `service` keyword, and one name MUST
  NOT stand for the whole triplet.
- The import MUST NOT name a technology.
- Values crossing a service boundary MUST match the imported contract's
  patterns, in both directions.
- The [services](./services.spec.md) chapter defines the import, queries, and
  effects. Time, new identities, and seeded randomness are Kith edges, not
  services Coleslaw provides. `Stdio` is the ambient standard triplet.

## Reference applications

These existing applications show the kinds of things Coleslaw programs must be
able to express. They are examples of the patterns, not dependencies: Coleslaw
does not use them, and it may use different technologies.

- [Grove](https://github.com/justinmchase/grove), a library implementing the
  hybrid microservice mode pattern in TypeScript. It shows modes selected from
  the command line, an application context built from services, then
  repositories, then managers, and a job mode that runs one named job.
- [Deploy Approval API](https://github.com/justinmchase/deploy-approval-api), an
  application built with Grove that adds approval steps to GitHub deployments.
  Coleslaw MUST be able to express what it does, including:
  - **Config** read from the environment: required secrets (a GitHub App private
    key, a database connection string), and optional settings with defaults (the
    app id, the webhook path, the identity tenant and client).
  - **Services** for technologies the implementor chooses: a GitHub App client
    per installation, document storage, and a sign-in provider.
  - **A middleware pipeline in order**: error handling, health checks, request
    logging, static site and domain-verification files, the webhook, sign-in
    that establishes the request's user, the authenticated routes, and a final
    not-found response.
  - **Webhooks** from another system, verified by signature, whose events start
    business processes: a deployment awaiting protection rules starts an
    approval.
  - **Configuration read from the outside world** and checked against a shape:
    each repository's approval file names the approval groups each environment
    requires.
  - **An approval process that is a state machine**: a deployment needs every
    required group to approve; any rejection rejects it; with no groups
    configured it is approved automatically; an approver may change their vote
    only until the deployment is decided; and the final decision is reported
    back to GitHub. Today this logic lives in a controller, which Coleslaw's
    layers would not allow.
  - **Routes with parameters checked against shapes**: an approval state that
    must be `approved` or `rejected`, and paging with bounded `offset` and
    `limit` and defaults.
  - **Reads for the signed-in user**, such as the approvals awaiting them.

## Execution model

- A Coleslaw program runs as one exported Kith scene. Coleslaw checks the
  domain rules and hands Kith that scene. Kith constructs it and dispatches
  its messages. Coleslaw does not interpret messages, schedule actors, or
  generate code. The [runtime](./runtime.spec.md) chapter states the domain
  rules that scene carries out.
- Aggregates are stored as state, not as event histories. An aggregate's stored
  state, with its version, is the source of truth for it. Every change to that
  state is described by an event, which is delivered to what observes it.
  Nothing is restored by replaying events; a program that wants to keep them,
  for auditing or backups, does so with a reactor. Projections are derived from
  stored states and can always be rebuilt from them.

## Compilation

Coleslaw follows the same strategy as Uffda, and reuses Uffda's modules for it
wherever it can.

- Coleslaw source files MUST use the extension `.clsw`. (The earlier `.cls` is
  already claimed by LaTeX classes, VBA class modules, and Apex classes.)
- Coleslaw's grammar MUST be a Uffda language, declaring the `.clsw` extension,
  so Uffda's tools can find and parse Coleslaw source.
- Compiling a program MUST parse each source file with the embedded grammar
  and check the domain rules, then write a versioned **Coleslaw AST**
  artifact. `compile` MUST NOT lower that AST to Kith. Process startup MUST
  NOT pay grammar package load or resolve for that parse. The three run modes
  are defined in [embedding](./embedding.spec.md#run-modes).
- An import of one Coleslaw file from another MUST resolve to the imported
  file's declarations. Source is never parsed again when a program runs from an
  artifact.
- `run` MUST load a Coleslaw AST, interpret it into a Kith scene, and let Kith
  dispatch that scene. Interpretation is generic over declaration shape. A
  module that cannot be interpreted MUST fail with a diagnostic naming the step
  and MUST NOT dispatch.
- Compiled artifacts are build outputs: never edited, never committed, and
  always reproducible from the source.

## Lower map

Coleslaw declarations lower only to Kith scenes, components, and contracts.
An application does not author a contract. A contract arrives with an imported
service, as [services](./services.spec.md#wiring-the-imported-contract)
specifies. Domain words stay Coleslaw's. Components, scenes, and dispatch stay
Kith's.

- An `application` MUST project to one exported Kith scene. The scene's root
  is that application. The root asks Process for argv and selects one mode by
  the name it is bound as, such as `job` in `job = JobMode`. `JobMode` is that
  component, not a call. The application constructs only that mode, and only
  after argv is parsed. A mode listed only by its declaration name is selected
  by its `[Name …]` metadata. A legacy `program` projects to one scene the same
  way and holds the selected mode.
- A mode MUST lower to its own Kith component. A mode expresses behavior.
  Each mode is a component so that later modes can behave differently from
  one another. Selecting the mode is not the whole of that lowering, and a
  mode is not a scene.
- A job MUST lower to its own Kith component inside that mode. A job is the
  first behavior a mode runs. Its start state's `send to` MUST lower to a
  message on the bound service port. The command is the symbol from that
  send. The interpreter MUST NOT special-case a command, including `@Log`.
- An aggregate, a manager, and a controller each MUST lower to its own Kith
  component. The mode component holds the controller. The scene nests the
  controller over the manager over the aggregate, and fills the aggregate's
  store and clock ports with Kith `Store` and `Clock`.
- An imported service the selected mode binds MUST contribute its contract
  and its fulfilling component, as
  [wiring the imported contract](./services.spec.md#wiring-the-imported-contract)
  specifies. `Stdio` is the ambient service and is not an import.
- A module that declares neither an `application` nor a legacy `program`
  MUST NOT lower a scene.

## Checkability

Coleslaw programs are meant to be checked systematically, the way the P language
checks its machines: by running a program many times while varying everything
outside its control, and checking its monitors after each run. Such a check
finds failures that occur only in particular orderings, such as two reactions
racing or a repeated event, which neither parsing nor matching can find. The
checker itself will come later; the language MUST stay checkable now.

- Every source of variation MUST be explicit at the program's edges: the
  commands that arrive and their order, the messages queues deliver and their
  order, what services return, and how events and messages are delivered,
  including repeats.
- Everything else MUST be deterministic, so that a run is reproduced exactly by
  replaying the same choices at those edges.
- A feature that would hide a source of variation inside the program MUST NOT
  be added. An expression MUST NOT read the wall. An aggregate handler MUST
  NOT mint an identity.
- The current time comes from Kith's `Clock`. A new identity comes from Kith's
  `id`, called where the program needs one. Seeded randomness is Kith's
  `Random` component. `(rand Lo Hi)` and `Crypto` stay Kith's existing draws.
  A checker replaces `Clock` and `Random`. Coleslaw does not provide its own
  clock, identity service, or random service.

## Uffda prerequisites

Uffda does not yet do everything this chapter assumes. These changes belong in
Uffda, specified there, before the Coleslaw chapters that depend on them:

- **Publishing its languages.** Uffda MUST publish its pattern and expression
  grammars, and what lowers them to runtime patterns and expressions, so that
  Coleslaw's grammar can import them.
- **Compiling other languages.** Uffda's compile emits only Uffda module
  declarations today. It MUST be able to compile a source file of a project
  language with that language's grammar, and write that language's syntax tree.
- **Resolving other languages.** Uffda's module resolution rejects file
  extensions other than its own today. It MUST be able to resolve an import of a
  project language's source file to that file's declarations. A service
  implementation is not a module Uffda resolves. It is a Kith component or a
  Rust host driver (see [startup](./startup.spec.md#services)).
- **Packages of other languages.** A Uffda package supplies only `.uff` modules
  today. It MUST be able to supply a project language's compiled modules, so a
  package can export Coleslaw contexts (see
  [modules](./modules.spec.md#packages)), while still never loading host code
  from a package.
- **Project files of other languages.** Uffda reads only `uffda.jsonc` and
  `uffda.lock` today. A language MUST be able to name its own project file and
  lockfile, with the same shape, so a Coleslaw project and package use
  `clsw.jsonc` and `clsw.lock` (see [modules](./modules.spec.md#project-file)).
- **Matching undeclared keys.** Uffda's object pattern ignores keys it does not
  declare. It MUST be able to say what those keys must match, including that
  there may be none, so that shapes can be closed (see
  [patterns as types](./patterns-as-types.spec.md#closed-objects)).
