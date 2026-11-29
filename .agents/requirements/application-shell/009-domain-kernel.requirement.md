---
id: application-shell-009
title: Execute aggregate commands through atomic event-driven evolution
spec_ref:
  - ".agents/specifications/aggregates.spec.md#handling-a-command"
  - ".agents/specifications/aggregates.spec.md#concurrency"
  - ".agents/specifications/runtime.spec.md#outcomes"
  - ".agents/specifications/aggregates/state-machines.spec.md#applying-a-decision"
---

# Initial aggregate kernel

## Requirement

Preconditions:

- A checked aggregate has fields, commands, events, states, and pure pattern
  and expression evaluation.
- Storage provides load and conditional atomic save.

Expected behavior:

- The scene MUST Load, Decide, Evolve, Check, and Save with events in order.
  Load sends Kith Store `"Load"`. Save sends Kith Store `"Save"`.
- Only emitted events MAY change fields or state. The counter command emits
  one `Incremented` event, and that event sets the stored count.
- A missing document MUST be created at Store version 1. One event MUST
  increase the stored version by one. The scene MUST NOT send version 0.
- The saved document is the source of truth. The scene MUST NOT append an
  event log. The attempt's events MUST be returned to the caller.
- A Store `"Conflict"` MUST run the command again from Load. Three attempts,
  counting the first, MUST end as conflicted.
- A Store `"Error"` MUST end the command as failed with `mayHaveCommitted`
  false and MUST NOT retry.
- Clock time is one `"Now"` per save attempt. The decision expression MUST
  NOT read the wall. The scene MUST NOT call `(id)` and MUST NOT construct
  `Timer`.

Postconditions:

- Tests: `tests/compiler.rs`.
