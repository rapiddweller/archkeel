# AD-4104 Separate structural rules from engineering observations

The root can select `"contract_mode": "structural"`. Omit the field to
keep the current defaults. A child cannot change this choice.

An engineering observation records a site without making a contract claim.
Model supplies the Python construct inventory. Eval uses the same matcher
and coverage checks for each automatic inventory: `getattr`, `hasattr`,
`setattr`, `delattr` and `string_literal_compare`. Eval keeps these inventories
outside the binding rules and the run proof. It still checks every declared
rule, signature conformity, fixed runtime loads and the global window inventory.
Observations alone cannot establish a passing run.

Do not filter violations in the CLI or grant exceptions for these sites.
Either approach changes the meaning of the evidence. The `engineering`
map in the frame keeps the automatic IDs, sites, fact IDs, evidence IDs,
coverage and holds. An incomplete inventory cannot prove absence. If the
model is unavailable, Eval keeps the reason for structural contracts.
The frame and Explorer publish `engineering_unavailable` without inventing
a namespace. This hold applies even to filtered pages with zero matches.
Use `validate --all` or `validate --json`.
Explorer exposes the same rows in `engineering_review`, view `contract`.

The marker-6 shape tests check the root choice. `scan_parts_language_tests`
checks a shared namespace. `test_cli_python_defaults.py` checks the CLI,
Explorer, missing coverage, explicit rules, windows and signature conformity.
