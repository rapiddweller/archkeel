# AD-3978: Read class-preserving dataclasses in Python annotations

## Decision

For #2648, extend the annotation proof of AD-3954, not the class kind or member proof.
The Python collector can prove a module-level class with one `@dataclass` or
`@dataclass(frozen=True)` decorator. The import can use an alias.

CPython 3.11.12 `Lib/dataclasses.py` returns `wrap` or `wrap(cls)` at lines
1229 and 1232. `wrap` calls `_process_class`, which returns `cls` at line 1116.
Only the `slots` branch replaces the class. Limit this proof to Python 3.11.

Require a sole, resolved standard import and known roots. Check module and
factory uses, namespace exposure, writes and the same hooks as AD-3954.
A function can expose its module through `__globals__`. An alias can hide
the receiver of `sys.modules`. A write through either mapping counts.
This can also withhold proof for an unrelated attribute called `modules`.

Accept no bases, class keywords or type parameters. Read only simple fields,
undecorated methods, strings and `pass`. A default must be a literal or, for
a field, an empty tuple. An eager annotation must be a name, string or `None`.
With deferred annotations the header does not evaluate these expressions.
The annotation survey still checks the fields and methods for `Any`.

## Limits and checks

A decorator name alone proves nothing. A local package or a write to
`_process_class` can replace the result. A call in a field annotation can
install `__class_getitem__` before the decorator runs. Keep these holds.
An unresolved import or an exposed factory can block the proof across modules.
No installed third-party version proves the target environment.

`declared/kind_tests.rs` checks the import, class body, writes and version.
`constructs_aliases_tests.rs` checks the operator and alias probes from #2694.
