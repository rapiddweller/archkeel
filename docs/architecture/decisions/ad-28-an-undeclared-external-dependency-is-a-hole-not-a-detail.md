# AD-28 An undeclared external dependency is a hole, not a detail

`complete_external_scope` requires imports outside scanned modules and the interpreter standard
library to have declared external scope. Undeclared imports produce violations naming the importer.
Resolve the standard library from the interpreter, so reproducibility and comparability include that
runtime input.

Amended 2026-12-24 (#3055). An external library is its ecosystem and its name. The owner's
decision of 24 December 2026 for a rule without `ecosystem` whose name two ecosystems use:
"Never PASS; FAIL when one reading has a violation; UNKNOWN when none has. The message of the FAIL
names the field "ecosystem" as the way to make the rule exact."

Proof: [test_analyzer.py](../../../tests/test_analyzer.py).

Amended 2026-12-24 (#3085). The owner decided at 19:45: a dependency rule whose name the scan proves
as a builtin of a language that writes a builtin in more than one form (TypeScript and JavaScript:
`events` and `node:events`, `fs` and `fs/promises`) is never PASS. It reads UNKNOWN with the cause;
FAIL stays FAIL. The facts vocabulary owns the property (`Language::several_builtin_forms`); Eval
asks for it and names no language. Matching the written forms (the prefix `node:`, subpaths, npm
packages of a builtin name) is the follow-up of #3085.
