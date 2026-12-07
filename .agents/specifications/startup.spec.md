# Startup

This chapter defines how a process starts: the pipeline from input to a running
mode, and how service implementations are provided and chosen. The overview's
[startup](./overview.spec.md#startup) section states the pipeline; this chapter
makes it precise. Terms are defined in the [glossary](./glossary.spec.md).

## Conventions

The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in all
capitals.

## The pipeline

1. **Input.** Gather the command line, the environment, and any sources
   extensions add (see [config](./config.spec.md#sources)).
2. **Mode.** Select the mode from the input (see
   [modes](./modes.spec.md#selecting-a-mode)).
3. **Reach.** Bind the selected mode's explicit composition and find what it
   reaches: its entry points, the managers they
   use, the reactors selected to run in process or events mode, the queues
   managers and reactors enqueue to or consumers handle, the external event
   sources reactors handle, and the services all of those use.
4. **Config.** Parse the input into config, checking only the settings the mode
   reaches (see [config](./config.spec.md#parsing-input-into-config)).
5. **Application.** Construct the services the mode reaches, then the managers
   and reactors, then the entry points.
6. **Run.** Hand the application to the runtime, which runs the mode.

- Each stage MUST depend only on the stages before it.
- A failure in any stage before running MUST stop the process with a diagnostic,
  before any command is handled or any request served.
- Startup MUST have no effects other than constructing services, such as opening
  connections.
- Settings referenced by a program's selection mapping MUST be resolved before
  selecting the mode; the remaining reached config is validated afterwards
  (see [application shell](./application-shell.spec.md#settings-and-selection)).

## Services

A service is imported and names no technology. Its component and mock are
written outside the application.

- An implementation MUST be a Kith component or a Rust host driver registered
  the way Kith's built-ins are. It is not a TypeScript module, and it is not a
  factory invoked while checking. Checking MUST NOT start host drivers or run
  turns. Construction happens after mode selection, and only for what that mode
  reaches.
- Host code MUST appear only in those implementations and the explicitly
  defined runtime/infrastructure adapters of the
  [application shell](./application-shell.spec.md#host-boundary), never domain
  expressions or aggregate/manager business logic.
- An application imports each service it binds
  (`import "./example.cslw" ExampleService ExampleContract ExampleMock;`) and
  does not author the service (see
  [importing a service](./services.spec.md#importing-a-service)). Each of
  those names is its own import. The implementation is native and embedded in
  the app runtime. Ambient `Stdio` is the exception: a mode binds it without
  that import. Domain modules, those declaring aggregates, projections,
  managers, and reactors, MUST refer only to the imported service name, or to
  ambient `Stdio`, never to an implementation body, so the domain names no
  technology. Only a mode binds the service.
- A mode binds the imported service. When more than one implementation is
  registered outside the application, the config MUST choose which one a
  process uses, through a built-in setting named after the service; with only
  one, that one is used.
- An implementation MAY declare its own settings, such as a connection string.
  They MUST be part of the config, under the service's settings, and are checked
  only when that implementation is chosen.
- A queue's implementations MUST be provided and chosen as a service's are (see
  [queues](./queues.spec.md#implementations)).
- An external event source's implementation MUST be provided and chosen through
  config as the selected mode reaches it (see
  [external events](./reactors.spec.md#external-events)).
- Coleslaw MUST NOT implement the state store, the clock, the timer, or the
  HTTP server. Those children are Kith's: `Store` when it exists, `Clock` and
  `Timer` in `kith:time`, and `Server` in `kith:http`. A local run uses those
  children. Coleslaw does not copy them into this repository (see
  [runtime](./runtime.spec.md) and
  [controllers](./controllers.spec.md#the-server)).

## Open questions

- **Naming a host driver.** The application names the service, its contract,
  and its mock with the ordinary import. The implementation is the native
  module embedded in the app runtime
  ([native implementation](./services.spec.md#native-implementation)). It is
  not a TypeScript import. How config chooses among several native
  implementations of one service stays as this chapter already states.
- **Construction order and failure.** Whether services are constructed in
  parallel, and whether a service that fails to construct may be retried before
  the process stops.
