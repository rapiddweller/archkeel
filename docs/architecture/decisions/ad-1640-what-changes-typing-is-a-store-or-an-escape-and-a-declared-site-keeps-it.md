# AD-1640 What changes `typing` is a store or an escape, and a declared site keeps it

**Status.** Accepted (owner approved 2026-11-28). Part of #1537, `NO-OPAQUE-ANNOTATIONS` of CE. Amends [AD-880](ad-880-an-any-annotation-needs-a-typing-that-nothing-replaces.md) and [AD-1496](ad-1496-a-python-construct-is-decided-for-each-module-by-the-forms-that-can-hide-it.md). First of two records; the second (AD-1650) decides `any_annotation` for each module.

**Reason.** The survey recorded an `Any` only when no trojan horse site existed and no namespace was written. One `X(**o.__dict__)`, one `sys.modules["cx_Oracle"] = x` or one declared `exec` made `typing` unproven for the whole run. CE holds 6 splats, no store of `typing`, and 5 runner names.

**Decision.**
1. **A read is no change.** `f(**ns)`, `{**ns}`, `"k" in ns`, `ns["k"]`, `ns.get(..)` and the other methods that do not mutate read a namespace (`__dict__`, `vars(x)`, `globals()`, `sys.modules`).
2. **A store with a literal key writes that name only.** `sys.modules["cx_Oracle"] = x` and `vars(o)["field"] = 1` change no `Any`. A literal `Any`, a literal `typing` and an attribute store of `Any` change it. A computed key can write any name: a change.
3. **A runner on a fresh namespace is no change.** `eval` and `exec` whose mappings are dict displays without a `**` give the code no name of the repository (the class `fresh` of #2239, stricter: a spread can copy module names). A shared, default or unproved namespace, `exec(code, globals())`, and every other use of `eval`, `exec` and `compile` stay a change.
4. **A trojan horse site is not a change by itself.** The survey no longer drops the `Any` records when a site exists. The model reads them only when each trojan horse site of the reply has an applied declaration that changes no name (`changes: []`). A site without a declaration, or one that declares a change, holds the rule: no found use, no proof of absence. A found use under a declared site is a FAIL; a PASS that rests on the declarations lists them ("PASS under N declared reaches").
5. **A declared user-code site** will use the premise `user_code_outside_product` of #2239 when that contract form is merged; until then a declared site with `changes: []` is the same claim.

**Not decided here.** `full_scope` and `opaque_surface` still switch the absence off for the run (AD-1650). The five runner names of CE are not fresh, so `typing` stays unproven there until #2239.

**Checked by.** `class_writes_tests.rs` (read, literal key, computed key, runner classes). `tests/test_cli_python_any_identity.py` (CPython truth: `typing.Any = object`, `setattr`, `vars(typing)["Any"]`, a computed key, `sys.modules["typing"]`, `exec(code, globals())`). `tests/test_cli_python_typing_change.py` (a declared site frees the found `Any`; a declared change or a store of `Any` does not).
