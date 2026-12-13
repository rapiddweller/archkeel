# AD-3954: Require plain bases for Python annotation classes

## Decision

For #2703 and #2704, use the Python collector's class resolution to prove
`plain_class`. A class record alone does not prove that the collector read its bases.
An unread class can still have a record with no known kind.

Start with sole, undecorated classes without keywords. Require each base to be
a bare name for a verified builtin base or a project class with the same proof.
Reject classes that bind `__class_getitem__`, `__getitem__`, `__or__` or `__ror__`.
Also reject `__init_subclass__`. It can install a hook on a subclass.
The existing attribute write check must rule out writes to these names and `__bases__`.
An unresolved chain, including a cycle, gives no proof.

Apply the proof to each annotation name. A metaclass can return `Any` from
`Container | int` or `int | Container`. Even `Union[Container]` can return
`Container` itself. A separate list of unsafe expressions misses such cases.
Trusting a decorator by name also fails: a call or a local package can replace the class.

## Limits and checks

The existing bounds on class resolution also limit this proof. A decorated
dataclass keeps the hold even when its decorator preserves the class.
The write check covers the scan. A computed attribute write can prevent
the proof for unrelated classes.
The collector reports the first unread annotation per module. Eval decides the rule.

`constructs_aliases_tests.rs` checks the importing module for the examples
from #2694, unresolved and inherited bases, and plain classes.
