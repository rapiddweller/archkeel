# AD-1630 A module-level type alias is no module

**Status.** Accepted. Issue #2240 (cause 3 of 5). It extends [AD-530](ad-530-a-value-that-reads-only-inert-names-is-inert.md) and [AD-568](ad-568-narrow-the-typing-factory-proof-to-the-statements-that-can-replace-a-factory.md).

**Reason.** An import of a name that is a type alias (`Handler = Callable[[Path, str], dict[str, str]]`, `Alias = A | None`, `X: TypeAlias = etree._Element`) counted as an escape of the module in each use, also in an annotation. In CE about 25 names were in this state.

**Decision.** The value of a module-level assignment is a *type expression* (kind `Derived`, read by `Scan::callable`) when it is built only from names, constants, lists and tuples of them, and these forms (`survey/value.rs`):
1. `A | B`. Proven when `A` and `B` are proven non-modules, the scan mentions neither `__or__` nor `__ror__` in any form (a name, an attribute, a tuple or loop target, an import alias, a parameter, a keyword name, a text that holds the word such as a dict key or a `setattr` name, or a three-argument `type(...)` call: one class rule, because a hook can be bound in more forms than a list can name; CE and EE mention neither), and no statement withholds the typing guard (`class_patch`). The first condition covers a metaclass or an instance that returns any object.
2. `base[...]`, where `base` is a name and the slice holds type expressions (no call, lambda, dict or set display). A builtin generic (`list`, `dict`, `tuple`, `set`, `frozenset`, `type`, not bound by the module) is proven while the typing guard is quiet. A typing generic (`Callable`, `Mapping`, `Sequence`, `Iterable`, ... of `typing`, `typing_extensions`, `collections.abc`) is a typing factory of AD-568: proven only when nothing replaces the import, no module hands the name on as a bare value, and no statement withholds the guard. Any other base is not proven: `Table[int]` runs `__class_getitem__` of that class. A bare use of a generic name **inside an annotation** is a read, not a hand-on.
3. `X: TypeAlias = a.b` (or `a.b.c`), when `a` is an import of a module outside the scan and no statement of the scan stores or deletes an attribute of the same name as a link of the chain (`os.alias = x`, `setattr(os, "alias", x)`). The author declares a type, and code outside the scan hands in no module of the scan (AD-530); a store that the scan makes itself is not covered by that premise.

The generic names are names that a store must not hit (`typing.Callable = Fake` withholds the guard).

**Counter-examples that run** (`tests/test_cli_python_type_alias_proof.py`; four plants make the alias a module under CPython): `__or__` on a metaclass, on an instance, `__ror__`, `__class_getitem__` on a base that is no typing generic, a replaced typing generic, a reflective write through `__annotations__`, and an attribute chain whose root is a module of the scan. Each stays UNKNOWN. A union, `Optional`, `Callable`, `Mapping`, a nested generic, a declared `TypeAlias` and a bare annotation pass.

**Rejected.** A call as part of the expression (`Field(...)` outside `Annotated`): a call can return a module. `logging.getLogger(...)`: not done here.

**Limit.** An external class that returns a module of the scan from `__or__` is the stated premise (AD-530).
