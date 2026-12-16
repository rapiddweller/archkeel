# AD-4113 Apply local file limits within one root rule

Status: Approved by the architect, December 2026. This extends the file selection in AD-1870. The rule kind is `limit`: it replaces the
unreleased kind `file_size` without an alias.
It preserves the distinction between observations and decisions in AD-4107.

## Contract

Every rule kind accepts `effect` in its common fields (AD-92645).
The root owns the rule ID, purpose, source and effect. Keep local ceilings
inside the same rule. A component uses its contract ID. A module uses its
exact name from the graph. Use the same names that ArchKeel publishes.

```json
{
  "id": "SIZE",
  "kind": "limit",
  "metric": "physical_lines",
  "unit": "file",
  "max": 500,
  "source": {"include": ["src/**/*.ts"]},
  "applications": [
    {"scope": {"component": "a"}, "max": 450},
    {"scope": {"module": "app.src.a.a_x2e_ts"}, "max": 400}
  ],
  "effect": "warn",
  "rationale": "Keep the application entry point small.",
  "provenance": ["README.md"],
  "decided_by": "architect"
}
```

`metric` and `unit` are closed enums. Today `physical_lines` counts one `file`. The contract
crate checks each pair with an exhaustive match, so a new metric must state its units.
The reader refuses the retired kind `file_size` and names `limit`.
Omit applications to use the rule `max` alone. Local limits must be
positive, unique by scope and lower than the rule `max`. The reader rejects
unknown components. Eval holds a module limit above the component limit.
The component ceiling still applies. Order has no effect.

## Evidence and decision

Collection measures the original file selection. Model supplies the measured
modules and their owners. Eval joins by file and keeps the lowest applicable
ceiling. A selected file with no module evidence holds a scoped rule. A
component limit also needs an unambiguous owner. A missing target or ambiguous
module holds the check. Keep proven excesses alongside incomplete coverage.
A global rule alone can cover files outside the module graph.

If the model fails, Eval keeps the model hold (AD-92644). Only a measured
excess above the global limit of a binding rule can prove FAIL. No rule
can pass. Report publishes `engineering_unavailable` instead of component
counts. `tests/test_cli_system_duplicate_module.py` checks these cases.

The default effect is `enforce`. With full coverage the example in enforce
mode passes at 399 and 400 physical lines and fails at 401. Measure publishes
all readings. Only `limit` supports `measure`. Warn publishes excesses.
Both publish coverage separately from binding checks. A run with only
observations cannot prove conformity.
Each read file counts once, under one component or as unattributed.
Explorer publishes the rationale once per page. An oversized rationale
uses the detail route of its coverage or rule row (AD-4138).

Report publishes `metric`, `unit`, the measured `value`, the effective `max` and the scope. CLI, MCP
and Studio consume these fields. No client chooses a threshold. See
`tests/test_scoped_file_limits.py` for the real TypeScript fixture.

## Limits

This proposal measures physical lines only. The grammar is generic, the evaluator is not:
one metric has one code path. It adds no automatic thresholds,
new language resolver, rule suppression or baseline. Further metrics need
their own counting unit and coverage proof before reuse of the scope policy.
