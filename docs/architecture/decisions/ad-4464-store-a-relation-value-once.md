# AD-4464 Store a relation value once

**Status.** Accepted by the owner on 25 December 2026. Raises the store format to 35.
The owner also accepted the contract change: it only deletes the `code_navigation` row type,
its field and the member right of the report crate on it, which was an architect decision.

## Reason

The relation `body` JSON repeats the typed columns `resolution`, `fact_id` and `part`.
The table `code_navigation` has a writer and no reader.

## Decision

- The columns are the only source of `resolution`, `fact_id` and `part`. The `body` does not hold them.
- The store does not hold `code_navigation`. The Code projection keeps only what it needs
  to drop a call ID that two parts claim.
- `status`, `source_module` and `target_module` stay in the `body`. Their values can differ
  from a column, or the column holds them only for some relation kinds.
- Constant fields such as `evidence_class` and `provenance` stay. Readers publish them.

## Alternatives

To drop the constants, each reader must add them again by relation kind.
That gives a second source of truth.

## Checks

Readers give the same answers on stores of format 34 and 35 of one repository.
An old store has another format number, so the Explorer builds it again.

The `body` of format 34 set `resolution` to `declared` when a row had none. The column has the
same value: the Base projection sets `declared` for `requires` and `interface` rows, and every
other section carries a typed resolution (calls and source calls set it, `Import` and `Edge`
have a required `resolution` field). So a reader that takes the column gets the same value.
