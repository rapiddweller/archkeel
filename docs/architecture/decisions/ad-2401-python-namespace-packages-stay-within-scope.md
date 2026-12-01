# AD-2401: Python namespace packages stay within scope

## Context

PEP 420 namespace packages can span multiple import roots. A missing `__init__.py` does not
make an observed package unresolvable. [AD-2260](ad-2260-doors-and-windows-the-one-model.md)
rules 5 and 12 require language resolution and honest scope.

## Decision

Cover observed namespace packages within the configured scan and import roots. The Python
`scope_premise` states that a namespace package receives no portion from outside the configured
import roots. The Python premise also states: "no code outside the scan roots rewrites a scanned
source file". ArchKeel checks files as they are at scan time.

## Consequences

Do not treat every namespace package as a coverage gap. Do not infer outside portions from a
runtime import-root inventory. A `sys.path` write remains a runtime window, not a resolved door.
The source-rewrite premise is a lead decision; its collector text is not yet present at this base.
`native/model/src/roots_tests.rs` and `tests/test_cli_python_syspath.py` check namespace scope.
