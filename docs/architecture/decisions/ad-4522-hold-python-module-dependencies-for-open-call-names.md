# AD-4522: Hold Python module dependencies for open call names

**Status.** Owner decision, 26 December 2026. Applies the written-call claim of
[AD-4107](ad-4107-govern-structural-boundaries.md).

Python records the name of a written call when the source gives no direct target.
The name can be a plain name or the last name of a member access. A receiver type
can suggest a member without proving a direct source binding. Keep nested, class
and file scopes in the inventory. Keep dead sites out of the name check.

Model relates these names to callable declarations in the selected module.
Eval gives UNKNOWN for a match and cites the file, line, name and target module.
A proven forbidden import still gives FAIL. The name match adds no dependency edge.
Without an open name, the fact supplies no claim about coverage.

Do not infer a target from the receiver or reconstruct inheritance for this check.
Do not treat every unresolved expression as a named call. `factory()()` contributes
the name of the inner call only. The staged Pyrefly resolver has a separate decision.

The Eval direction test checks absent names, a different name, method and macro
declarations, and direct FAIL precedence. The Python CLI test checks file, class
and nested scope.
