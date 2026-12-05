---
id: compiler-003
title: Run the counter program as a Kith scene
spec_ref:
  - ".agents/specifications/application-shell.spec.md#cli-and-artifacts"
  - ".agents/specifications/overview.spec.md#compilation"
  - ".agents/specifications/overview.spec.md#checkability"
  - ".agents/specifications/runtime.spec.md#the-lowered-counter-scene"
---

# Run the counter program as a Kith scene

## Requirement

Preconditions:

- The source is `examples/domain/counter-runtime.clsw`.
- That program has config from Process, one aggregate, one command, one HTTP
  route on Server, state in Store, and time from Clock.
- The command takes its identity from the request path. The program declares
  no deadline.

Expected behavior:

- `cslw check` MUST print `ok` and MUST NOT start a host driver or listen.
- `cslw compile` MUST write `counter-runtime.clsw.ast`. The artifact `version`
  MUST equal this compiler's version. The artifact MUST contain the checked
  Coleslaw `module` (with the counter `program`) and MUST NOT embed a Kith
  `program`.
- `cslw run` MUST interpret that module into a Kith scene that names the host
  components `Clock`, `Store`, `Server`, and `Process`. It MUST NOT name
  `Timer`. It MUST NOT call `(id)`. The scene MUST send Store the string
  messages `"Load"` and `"Save"`. It MUST send Clock the string message
  `"Now"`. A Store `"Conflict"` MUST send the command through Load again.
  Three attempts, counting the first, MUST end as conflicted.
- `cslw run` of the source MUST listen. `POST /counters/abc` with a JSON body
  `{"by":2}` MUST return `200` `application/json`, kind `accepted`, version
  `1`, and an `Incremented` event whose payload count is `2` and id is `abc`.
  A second `POST` with `{"by":3}` MUST return version `2` and count `5`.
- `GET` of that path MUST return `405` with `Allow: POST` and
  `application/problem+json`. An unknown path MUST return `404`. A query
  string MUST return `400`. Malformed JSON and an extra body key MUST return
  `400`. `text/plain` MUST return `415`.
- `cslw run` of the artifact MUST interpret the embedded Coleslaw module and
  execute the resulting scene. One `POST` MUST return the accepted count from
  that request.
- A `MODE` that does not match the setting MUST exit nonzero, MUST report that
  the mode does not match, and MUST NOT print `Server running`.
- Stopping the process MUST close the listener.

Postconditions:

- The saved document is the source of truth for the next command. The events
  of an attempt are returned to the caller and are not appended to Store.
- Tests: `tests/compiler.rs`.
