# AD-4522: Hold Python module dependencies for open call names

**Status.** Owner decision, 26 December 2026. Applies the written-call claim of
[AD-4107](ad-4107-govern-structural-boundaries.md).

**Decision.** Python records the name of each written call. The name is a plain name or the last
name of a member access. In Verification, the packaged Pyrefly ([AD-4407](ad-4407-evaluate-resolvers-for-code-navigation.md))
gives the targets. The collector clears the name if the target:

- is outside the project,
- is in the same module, or
- is the item that a written import binds.

All other calls keep the name. A call with a target in another module holds only the rules on that
module. A call without a target holds the rules on each module that declares a callable with that name.
Eval gives UNKNOWN and cites the file, line, name and target module. A proven forbidden import still
gives FAIL. A call adds no dependency edge. A re-export keeps its written import as the edge.
Use `"indirect": true` to reject the path through the facade.

**Members.** Pyrefly also gives the declared member of an attribute read. `complete_requires` checks that
member against the grants. Code can replace a member at run time, for example `Session.run = other`
or `setattr`. Code can also hand an object to unknown code. Neither holds the rule, because a PASS
states nothing about run time ([AD-4107](ad-4107-govern-structural-boundaries.md)). A read of a
declared member without a grant gives FAIL. A member without a target stays UNKNOWN.

The SCIP index names one class for a member, also when the value can have several types: a union, a
second value (`s = other`), `a or b`, `max(a, b)` or `isinstance(x, (A, B))`. So a named member counts
only in two cases. The receiver has one written type, or no other class of the project declares a member
with that name. Else the member stays UNKNOWN. A union with a type that is not resolved
(`Session | Missing`) also stays UNKNOWN. The report of Pyrefly with all types needs a second run, so the
collector does not use it.

**Missing evidence.** If Pyrefly is missing, fails or gives no document for a file, the calls of that
file stay open. The reason names the cause. A failed resolver never gives PASS to a call.

**Rejected.** The collector had an own member resolver. It duplicated Python inheritance and type rules,
and it is deleted. There is no fallback to an own resolution. Do not infer a target from the receiver.

**Limits.** The target is the static declaration. It does not prove which function runs.
Do not treat every unresolved expression as a named call. `factory()()` contributes the name of the
inner call only. [Known limits](../../known-limits.md) lists the forms without a written name.

**Checks.** `nested_call_tests.rs` checks each decided and open form. The Eval direction tests check
absent names, linked calls and FAIL precedence. `tools/bench/rule_test.py` checks pinned projects.
