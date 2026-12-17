# AD-2087: A key read of `sys.modules` or `sys.path` is no import-system site

**Status.** Owner decision. The architect accepted it on 17 December 2026 (#2087, PR #2830).
It amends [AD-3924](ad-3924-an-import-table-read-is-an-exact-site-until-its-receiver-is-proved.md)
and [AD-2426](ad-2426-outside-python-import-state-needs-process-evidence.md) for the two forms
below only.

## Decision

A use of `sys.modules` or `sys.path` is no import-system site when both conditions are true:

1. The receiver is the name `sys`, and one module-scope `import sys` is its only binding. The
   lexical scope that owns the name binds it by that import only, with no star import (AD-3926).
2. The use is one of these:
   - the right operand of a compare with one `in` or `not in` operator;
   - the iterable of a `for` statement or of a comprehension generator, not `async`.

The rule applies in the scan and in an outside file. Each other use stays a site.

## Reason

The keys of `sys.modules` and the items of `sys.path` are texts. A membership test or a loop
gives the code these texts only. It hands out no module object and no finder, and it changes no
import state. A write through the table is another expression, and it stays its own site.

## Counter-examples (each stays a site)

A subscript, `.get`, `.items()`, `.values()`, `.keys()`, an alias of `modules`,
`from sys import modules`, `import sys as s`, two `import sys` statements, a rebound `sys`
(also through `global`), a star import, a chained compare (`"x" in sys.modules in sink`), `==`,
a call argument, a loop followed by a subscript write, `vars(sys)` and `sys.__dict__`,
`sys.meta_path`, `sys.path_importer_cache` and an `async for`.

`hazards_key_read_tests.rs` checks each of them. `tests/test_cli_python_outside_reads.py` runs the
writing forms with Python and shows the write. Five mutations of the proof fail the tests: no
binding proof, no name check, an `async` loop, a chained compare and `sys.meta_path` as a table.

## Limit

Outside the scan, `vars(sys)` and `sys.__dict__` stay dynamic sites. They are subject to the
stated premise, as before this decision.
