# AD-4464 Store a relation value once

**Status.** Accepted. Raises the store format to 35.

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

A one-off script compared reader answers on stores of format 34 and 35. No committed test proves this.
An old store has another format number, so the Explorer builds it again.
