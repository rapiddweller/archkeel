# AD-3989 Resolve Python mapping values

**Status.** Superseded. The collector no longer resolves members itself. [AD-4522](ad-4522-hold-python-module-dependencies-for-open-call-names.md) replaces this resolution with Pyrefly targets.

**Reason.** The Python collector lost the value type of a dictionary.
It also lost the receiver of a lookup assigned inside a loop.

**Decision.** Use the existing annotation index to identify builtin `dict`
and the `Mapping` and `MutableMapping` imports from `typing` and `collections.abc`.
Keep the value separate from the element of ordinary iteration. A mapping
iterates over keys. A subscript, a one-key `get`, a `values` loop and the
second target of an `items` pair can identify the value declaration.
Keep a sole assignment in a loop local to the body after the assignment.

**Rejected.** Matching a short class name also accepts a user class with a
different lookup. Inferring the value in Eval duplicates Python scope rules.

**Limits.** A member reference identifies a declaration, not a successful
lookup. `get` can return `None`. A supplied default can introduce another
receiver. Unknown value types give no member proof.

**Checks.** `tests/test_cli_python_mapping_access.py` checks both grants
through a re-export, shadowing, replacement, unknown values, a subclass,
`TypedDict`, key iteration and unpacking.

Use `ClassWrites::intact` from AD-3986 for the class, its source module
and its abstract base class dependencies. A value that escapes can
change outside the visible writes.
A mutable mapping also inherits operations from Mapping. A write to
either owner withholds the value type. A builtin dict has its own methods.

The scope visitor records the mapping and the value binding for each
supported read. A direct write to a named member of an extracted value
uses the same evidence as a write to an annotated parameter. The value
can appear again under any key. Withhold that member on all lookups from
the same mapping. Withholding every member hid independent grant violations.
The loop tests compare both views with a direct parameter and check a
second lookup through a local name.

A receiver replacement, a capture by a nested function or an unknown use
still withholds the projection. AD-3990 defines the limits of the Python
profile. A hold on a container store does not check the type of the stored
value. The collector does not track the flow of entries.
