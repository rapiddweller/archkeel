# AD-4061 Bind console commands to live function records

**Architect decision.** Amend AD-1140 for Python `[project.scripts]` only.
An exact written console binding counts as a user of the published function
for `unused_public`. A declaration in the Explorer view is not proof.

**Evidence.** Python reads the selected `pyproject.toml` with the existing
script reader. The survey includes its digest in the inputs that the reply
checks again. The module must be unambiguous. The function must be a stable
direct definition without decorators or a known module write. Its source
location links the manifest path and key to the callable record. The
resolver checks the import path. `lib.values.py` cannot supply `lib.values`.

**Interfaces.** Python writes `EntryEvidence.path` and `EntryEvidence.key`
in `CallableData.console_scripts`. The field has no wire representation.
Model carries the entries on `PublicItem.console_scripts` for linked replies
only. Eval reads that field before it considers a stated external user.
Only Eval decides the rule. No new resolver or manifest parser is needed.

**Limits.** A GUI script, a dotted attribute, another module with the same
name for a function, and a saved reply supply no console proof. The binding
does not prove installation, execution, or a successful call. HTTP requests
need separate evidence.

**Checks.** `tests/test_cli_contract_public_users.py` compares the exact
target with changes to the table, module and attribute. The Model test
uses the same function record with and without a linked collector.
