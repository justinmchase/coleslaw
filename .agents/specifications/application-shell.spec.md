# Application shell

This chapter defines the first executable Coleslaw application shell: grammar,
program selection, explicit composition, CLI, and host adapters. Existing domain
chapters remain authoritative; this shell does not permit host-written domain
logic or unrestricted dependency injection.

## Conventions

The key words MUST, MUST NOT, SHOULD, SHOULD NOT, and MAY are to be interpreted
as described in RFC 2119 and RFC 8174 when, and only when, they appear in all
capitals.

## Grammar and compilation

- Coleslaw's grammar MUST be modular Uffda `.uff` source. The implementation
  MUST reuse Uffda's tokenizer, patterns, expressions, compiler, matching, and
  import syntax rather than implement a competing parser or copy its internals.
- Coleslaw MUST add a typed syntax AST and a thin semantic checking layer.
  Syntax and checked application artifacts MUST remain distinct.
- Imports of Coleslaw declarations MUST use `import "specifier" Name OtherName;`.
  Exports MUST be explicit. Every name imported from a Coleslaw module MUST be
  exported by that module, and local and imported names MUST be unique.
- A service uses that same import, as
  [importing a service](./services.spec.md#importing-a-service) specifies.
  `ExampleService`, `ExampleContract`, and `ExampleMock` are separate names.
  There is no `service` keyword, and one name MUST NOT stand for the whole
  triplet. A `.cslw` specifier is a native module embedded in the app runtime.
  Checking MUST NOT parse it as Coleslaw and MUST NOT require it to export a
  mock. Importing the service, the contract, or the mock does not warn.
  Exporting a service or a contract without a mock warns and still succeeds
  ([exporting a service](./services.spec.md#exporting-a-service)).
- The first runnable subset MUST support config, `application` (replacing the
  earlier `program` spelling for new apps), mode, composition, jobs with
  `[Arg …]` fields, and named shapes. Unsupported domain declarations MUST
  produce a diagnostic, not an opaque accepted body or a successful no-op.
- Parse diagnostics MUST identify source and position. Parsing MUST consume
  the full input; recovery MUST NOT turn invalid input into a clean success.
- Source extensions and project/lock files remain `.clsw`, `clsw.jsonc`, and
  `clsw.lock`. The executable MUST be named `cslw`.

## Application and argv

- An exported `application` declaration MUST list the modes the process may
  run. `job = JobMode` passes the component `JobMode` as the argument and
  binds it as `job`. It is not a call: `JobMode()` would construct an
  instance. The application MUST construct a mode only after argv is parsed,
  and MUST construct only the one mode argv selects, not every listed mode.
  It projects to a Kith scene that binds configuration and modes and picks
  the mode, as the [lower map](./overview.spec.md#lower-map) specifies.
- Process argv after the binary MUST be sliced as follows:
  1. The application takes the first argument and matches it against the name
     the mode is bound as. A mode listed only by its declaration name
     matches its `[Name …]` metadata instead. No match MUST fail before
     construction, listing available mode names. The rest of argv is passed to
     that mode.
  2. A Job mode takes the first remaining argument and matches it against the
     name it constructed the job with, such as `ping` in `ping = Ping(example)`.
     No match MUST fail before construction, listing available job names. The
     rest of argv is passed to that job.
  3. Job mode MUST use a standard-library mapper (function or component) to
     fill the selected job's `[Arg …]` fields from the remaining argv against
     each field's shape, under [jobs](./jobs.spec.md#arguments).
- A mode constructed by the application takes its selection label from that
  construction, not from a `[Name …]` attribute. A mode listed only by its
  declaration name takes the label from `[Name …]`. A job's selection label is
  the name the mode constructed it with, such as `ping` in
  `ping = Ping(example)`. The job does not need a `[Name …]` attribute.
  Short CLI flags declared on `[Arg …]` MUST be accepted when unambiguous for
  the selected job.

## Settings and selection

- A named config MUST contain a tree of settings with Uffda patterns, including
  nested groups and the `secret` modifier. Secret values MUST NOT appear in
  diagnostics. Defaults, optionality, and parsing MUST be expressed by patterns.
- Each setting MUST use `identifier: Pattern;`; wrapping parentheses MUST be
  optional. Source values MUST be merged before matching and projection, and
  projections MUST supply the canonical config values under
  [config](./config.spec.md#parsing-input-into-config).
- A legacy `program` MAY bind one config declaration to a local name and declare
  a mapping from a setting's value to mode references, optionally with
  arguments. New applications SHOULD use `application` and argv Name selection
  above. Labels such as `api` and `job` MAY differ from mode declaration names.
- A mapping MUST have unique labels. An unmatched selector MUST fail startup,
  naming the supported labels without executing user exception code.
- A missing selector MAY use the config pattern's default. Multiple competing
  defaults MUST NOT be accepted.
- Mode arguments MUST be shaped declaration parameters. Mode binding MUST NOT
  be an arbitrary function invocation or evaluate effectful expressions.
- Named shapes MUST be declared as `shape Name = Pattern;`, where `Pattern`
  uses Uffda's pattern syntax. Shape references MUST obey explicit imports and
  exports and MUST NOT introduce effects or recursive unbounded resolution.
  Config patterns MUST remain self-contained under
  [config](./config.spec.md#the-config-declaration), rather than depend on
  named declarations.
- A mode MAY declare an ordered parameter list before its kind, such as
  `mode Batch(jobName: string): Job`. A selection's arguments MUST match the
  declared parameter shapes before any reached component is constructed.
  Parameter names MUST be unique. Missing, extra, or invalid arguments MUST
  fail startup. An existing Job selection with no explicit parameters MAY
  retain its single job-name selection argument for compatibility.
- A program MAY explicitly map positional arguments onto setting paths.
  Named flags MUST take precedence over positional arguments, which take
  precedence over environment input and pattern defaults. Extra positionals
  and unknown flags MUST be refused.
- Settings needed by the selector MUST be resolved first, then selected-mode
  arguments and reached component settings. Unselected-mode credentials MUST
  NOT be required or cause unused components to be constructed.
- Job mode MUST select exactly one named job per run. A single listed job MAY
  be selected implicitly; multiple listed jobs require an explicit job name.
  Unknown jobs MUST fail before construction, listing the available jobs.
- Job modes MAY instead use `jobs(selector)` with pattern-to-job binding
  branches under [jobs](./jobs.spec.md#explicit-job-selection-mappings).
  Exactly one branch MUST match; no match or ambiguity MUST fail before
  construction. Only the selected job's graph MUST be reached.
- Domain modes MUST be nested in their owning context and compose that
  instance's bindings through `this`, under
  [modes](./modes.spec.md#declaring-modes). The initial top-level mode and
  qualified-context binding grammar is a legacy implementation subset, not the
  context-instance design contract.

## Explicit composition

- A mode MAY name a built-in kind with a descriptor such as `: Web`. It MAY
  omit that descriptor. The service example's `JobMode` omits it: `Job` there
  would not be a type of the mode, and it is not an import. A mode that writes
  a descriptor MUST name a resolved kind. Built-ins MUST be available through
  the runtime, and custom kinds MUST be importable through ordinary named
  imports.
- Built-in kinds MUST be Web, Worker, Job, and Events. Web retains the former
  API kind's HTTP semantics and prohibition on full traversal. Kind capabilities
  MUST NOT be reconfigured by settings or component injection.
- Mode bodies MUST declare their composition explicitly in named sections:
  services, repositories, managers, and the entry-point sections appropriate
  to the kind, such as controllers, jobs, consumers, or reactors.
- A binding MUST identify its component, arguments, and local binding name.
  All dependency edges MUST be visible in this composition; automatic
  constructor discovery and ambient access to all components MUST NOT be used.
- Component parameters MUST declare expected shapes or capability kinds.
  Unknown bindings, duplicates, incorrect argument counts or types, dependency
  cycles, and sections unsupported by the selected kind MUST be rejected.
- The runtime MUST construct only the graph reached from the selected entry
  points. Dependencies MUST be constructed before their dependents.
  Independent siblings and controller registration MUST retain declaration
  order. A dependency shared by entry points MUST be constructed once per run.
- Construction failure MUST stop startup, explicitly report the failure, and
  dispose successfully constructed resources in reverse construction order.
  Normal stopping MUST use the same ordered resource cleanup; cleanup failure
  MUST be reported rather than silently discarded.
- Repositories MUST be adapters for declared runtime storage or projection
  access. Injection MUST NOT let a manager load/write aggregate storage
  directly, or circumvent event-driven aggregate mutation.
- Controllers MAY receive restricted infrastructure capabilities such as
  logging or authentication adapters. They MUST NOT gain general domain
  queries/effects or aggregate commands through injection.
- Managers and controllers from a context MUST retain its ownership and access
  constraints when explicitly composed. Mode composition MUST NOT make
  unexported domain members available to other contexts.

## Host boundary

- A service implementation, runtime repository, infrastructure capability, or
  mode-kind adapter MUST be a Kith component or a Rust host driver registered
  the way Kith's built-ins are. It MUST NOT be a TypeScript module or a host
  factory. Descriptors MUST declare their kind and parameter contract;
  malformed descriptors MUST be rejected.
- Host implementations MUST be registered through the runtime's built-in
  registry or named by the program the way other components are. Built-in and
  registered components MUST follow the same capability validation; a
  registration MUST NOT silently shadow a built-in kind.
- Checking MUST NOT start host drivers or run turns. Construction happens
  after mode selection and reached config validation, and only for what that
  mode reaches.
- This host boundary MUST NOT permit native Uffda expressions or host-written
  aggregate and manager business logic. HTTP and storage stay behind Kith
  children: `Server` in `kith:http`, and `Store` when Kith provides it.
- Grammar packages MUST NOT gain permission to execute host code.

## CLI and artifacts

- `cslw parse` MUST return a syntax AST without application construction.
- `cslw check` MUST resolve and validate an application without starting host
  drivers or running turns.
- `cslw compile` MUST parse and check the source, then write a versioned
  **Coleslaw AST** artifact (the checked module). It MUST NOT lower or
  interpret that AST into a Kith scene, and MUST NOT embed a Kith program in
  the artifact. Hosts MAY embed that artifact as described in
  [Coleslaw embedding](./embedding.spec.md#coleslaw-embedding). The dynamic
  source and artifact run modes stay.
- `cslw run` MUST load a Coleslaw AST (from source via check, or from an
  artifact), **interpret** that AST into a Kith component/scene AST, then
  execute that Kith AST. Interpretation is by declaration shape
  (`application` or legacy `program`), not by sample file name. `run` of an
  `application` MUST apply the Application argv rules above. The hello-world
  sample MUST print its greeting through the standard `Stdio` service
  (`send to stdio @Log …`). A module that cannot be interpreted MUST fail
  with a diagnostic naming the step and MUST NOT dispatch.
- `run` of an artifact MUST load the embedded Coleslaw module and MUST NOT
  parse the `.clsw` source again. An artifact whose `version` is not this
  compiler's version MUST be rejected as an incompatible artifact version. An
  artifact dependency marked not present MUST be rejected as a stale
  dependency. Neither rejection executes the artifact.
- Invalid source, imports, settings, descriptors, and execution failures MUST
  produce diagnostics and a nonzero process exit. A supported empty result
  MUST NOT be used as a fallback for unsupported behavior.
- Formatting is deferred. Reserving a future `fmt` command MUST NOT cause the
  initial CLI to report formatting as implemented.

## Delivery scope

- Coleslaw is a Rust project on `uffda-runtime` and `kith-runtime`, as
  [the overview](./overview.spec.md#project) states. It MUST NOT depend on
  Deno, a JSR TypeScript package, or a second compiler.
- Grammar compilation MUST use the published `uffda` CLI. The `cslw` binary
  embeds that grammar's resolved declaration closure with
  `uffda_runtime::embed::rust` and links the two crates, as
  [grammar embedding](./embedding.spec.md#grammar-embedding) states. Parsing
  MUST NOT load, resolve, or re-link grammar packages at process start. It
  MUST NOT reimplement those libraries, vendor them, or shell out to `uffda`
  to parse a `.clsw` file.
- Missing library behavior MUST be added in Uffda or Kith. It MUST NOT be
  copied into this repository or papered over with a private evaluator.
- A shell demonstration MAY name a host job that is a Kith component or a Rust
  host driver. It MUST NOT be a TypeScript factory, and it MUST NOT be
  presented as a complete domain runtime or production Web server.
- Domain behavior SHOULD expand through complete, requirement-citing tested
  slices, rather than placeholder syntax for every future declaration.
