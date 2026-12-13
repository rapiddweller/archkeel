# AD-3626: Separate a global read from a written import

Under AD-2390, TypeScript checks written imports. A direct, named global
member read can call code from another component. The read does not add
a written package import. Treating it as a missing import in every module
held unrelated external scope rules. Dropping the read would hide a possible
component dependency.

The collector keeps the gap and its source site. Eval uses `global_read`
to hold dependency, cycle and UML checks. Only the two external scope
rules can use the written imports independently (AD-2260, rule 12).
An external scope PASS says nothing about runtime aliases or the value
of a global. A user function can load a package under another name.

Only the linked collector supplies this effect. A Facts 15 reply keeps
the gap and its evidence. It omits the live effect, so the reader applies
the wider default (AD-1560). A wire claim of `global_read` is refused.
This keeps the published schema unchanged (AD-3429).

Bare global objects, computed keys, qualified chains and recognized loader
names keep the wider gap. Assemblies and page loads keep their own checks.
A missing import cites the import site. A global read cannot cover it.

`tests/test_cli_gap_effects_languages.py` checks both external rules, a
forbidden import, missing evidence and wrapped member chains.
`tests/test_cli_native_prototype_patch.py` keeps a possible cross-component
call undecided.

A resolution gap can explain an unresolved import. The first covering
gap keeps the import route for the audit. Only an uncovered import adds
a separate coverage failure. The TypeScript lifecycle test checks the
route both with and without a syntax error in a second file.

AD-3631 amends the cycle check for a measured browser member.
