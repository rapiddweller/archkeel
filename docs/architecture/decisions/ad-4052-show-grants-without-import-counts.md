# AD-4052 Show grants without import counts

**Reason.** The matrix omitted a declared pair without a measured import (#2770).
An owner could not inspect that grant from the matrix.

**Decision.** Read directed `requires` pairs from the snapshot relation table.
Show the grant independently of imports, findings and access decisions.
Use the existing relationship inspector for evidence. Link provider headers
to the evaluated interfaces available in the active scope.

**Limit.** Do not insert zero into the import ranking. An absent count
cannot prove disuse. A grant does not establish that an operation was called.

**Checks.** `tests/test_studio_dependency_matrix_browser.py` checks the pair
direction, missing counts, partial evidence and cycle paths in Chrome.
