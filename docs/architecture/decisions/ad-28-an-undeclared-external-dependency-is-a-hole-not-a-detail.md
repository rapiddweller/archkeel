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

Amended 2026-12-24 (#3085). The owner decided at 19:45: a dependency rule that names a builtin of a
language that writes a builtin in more than one form (TypeScript and JavaScript: `events` and
`node:events`, `fs` and `fs/promises`) is never PASS. It reads UNKNOWN with the cause; FAIL stays
FAIL. The facts vocabulary owns the property (`Language::several_builtin_forms`); Eval asks for it
and names no language. At 20:00 the owner approved in principle the internal facts field
`builtin_modules`: the linked TypeScript collector states the compiler's builtin list
(`tsrs_core::node_core_modules`), and Eval reads only that list to decide that a name is a builtin.
The list can only turn a PASS into UNKNOWN. It does not change the ecosystem of an import. A reply
of such a language without the list holds every rule that can read it. The hold applies only to a
part whose package ecosystem the rule can read. Matching the written forms is #3087.

Amendment (#3088), approved (owner, 25 December 2026). It replaces the hold of #3085. The TypeScript collector
states one canonical name for a proven built-in and each written name (`ImportData::builtin_names`), so
a rule reads each form. The facts field `builtin_modules` is removed. An import that writes a built-in name
and resolves to a package or a project file keeps a rule on the built-in module UNKNOWN.

Absent names are not empty names. The collector states an empty list when the import can load no built-in
module. A reply without the names, such as a reply that went through JSON, keeps a rule on a built-in module
UNKNOWN. `Language::several_builtin_forms` stays: it says for which languages absent names matter.
