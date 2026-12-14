# AD-3989 Resolve Python mapping values

**Status.** Accepted. Part of #2612.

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
supported read. Require all uses of that mapping and its extracted values
to stay within the measured reads. A store, a capture by a nested function
or an unknown use can change a later lookup. Withhold the projection for
that receiver and keep the site. No list of mutating method names can
prove that an arbitrary call preserves a value.
