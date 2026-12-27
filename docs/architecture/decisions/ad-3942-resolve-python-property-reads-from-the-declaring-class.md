# AD-3942 Resolve Python property reads from the declaring class

**Status.** Superseded for the read site. The collector no longer resolves members itself. [AD-4522](ad-4522-hold-python-module-dependencies-for-open-call-names.md) replaces the receiver index with Pyrefly targets.

**Reason.** A property is a descriptor. The method reader correctly excludes it.
The attribute reader also excluded it. A typed receiver then lost its member even
when the import chain identified the declaring class.

**Decision.** Record a sole builtin `@property` as an instance attribute with
the evidence of its getter and decorator. Use the existing receiver and import
index for reads. A possible write to the member name blocks this proof.
An unpacked loop target hides the outer binding even without an element type.
An import of `typing.Any` or `typing_extensions.Any` gives no receiver type.
An unknown element type does not erase the enclosing container type.
`dict[str, Any]` identifies the dictionary, not the result of `get`.

**Rejected.** A method record would claim that `obj.value()` calls the getter
as a method. The getter can return an unrelated callable. A second resolver in
Eval would duplicate the Python binding rules.

**Limits.** No proof from a stacked decorator, setter pair, decorated class or
generic class. A write to the same name on another class can block a read.
The attribute does not establish a result type or prove runtime dispatch.

**Checks.** `tests/test_cli_python_property_access.py` checks a re-export, a
granted read, a denied sibling, a call, shadowing, replacement, an ambiguous
union, an untyped parameter and `Any`. It checks the source site of each hold.
