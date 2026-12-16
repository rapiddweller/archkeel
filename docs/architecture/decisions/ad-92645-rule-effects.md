# AD-92645: Use one effect for every rule kind

**Grammar status:** Approved by the architect, December 2026.
The interface changes below are a draft for review.

The limit rule and the root mode used different tests for the same decision.
Put `effect` on `RuleHead`. Omission means `enforce`. Only `limit` produces
measurements and accepts `measure`. A new kind must state whether it measures.
Keep an explicit effect in the canonical contract. Put it last to preserve the
existing order for `limit`.

Eval checks a written `warn` rule with the same evidence as `enforce`.
Report publishes the sites, evidence, rationale and coverage once, as engineering
observations. Missing evidence holds the observation. It cannot prove absence.
Neither warnings nor measurements supply a verdict or change the exit code.
Without a binding commitment, observations alone cannot prove a passing run.

Automatic Python construct rules default to `warn` in `structural` and
`static_structure`, and to `enforce` without a mode. A written rule keeps its
effect. Only a binding rule can replace a binding construct default or declare
a dependency for `complete_external_scope`.
Keep automatic inventories, runtime windows, fixed loads and contract hygiene.
Filtering failures in Report would leave the wrong run proof in Eval.

**Draft interfaces.** Move `Limit.effect` to `RuleHead.effect`. Its return type
lets Core transport `RuleEffect` in the contract summary. Eval needs
`public.requests_observations` when Model is unavailable. Report reads
`EngineeringObservation.findings` instead of file readings alone.

`tests/test_cli_python_defaults.py` checks denied imports, incomplete evidence,
default replacement and warning-only runs. `tests/test_mcp_edit_schema.py`
checks Writer edits. `scoped_limit_tests.rs` checks the reader refusal.
`tests/test_scoped_file_limits.py` checks 399, 400 and 401 lines.
