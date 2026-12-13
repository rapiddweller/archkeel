# AD-3954: Require plain bases for Python annotation classes

## Decision

For #2703 and #2704, use the Python collector's class resolution to prove
`plain_class`. A class record alone does not prove that the collector read its bases.
An unread class can still have a record with no known kind.

Start with sole, undecorated classes without keywords. Require each base to be
a bare name for a verified builtin or standard base, or a project class with the same proof.
Reject classes that bind `__class_getitem__`, `__getitem__`, `__or__` or `__ror__`.
Also reject `__init_subclass__`. It can install a hook on a subclass.
The existing attribute write check must rule out writes to these names and `__bases__`.
An unresolved chain, including a cycle, gives no proof.

Apply the proof to each annotation name. A metaclass can return `Any` from
`Container | int` or `int | Container`. Even `Union[Container]` can return
`Container` itself. A separate list of unsafe expressions misses such cases.
Trusting a decorator by name also fails: a call or a local package can replace the class.

## Standard bases

`PLAIN_BASES` in `declared/shape_names.rs` seeds the same class proof.
The resolver must identify a standard module. A source root that supplies
the module, a replacement binding or an exposed namespace blocks the proof.
The survey must read the inputs and know the import roots.

We checked the CPython 3.10, 3.11, 3.12 and 3.13 source branches.
The collector supports 3.11 to 3.14. Only 3.11 to 3.13 use the new proof.

- `Objects/typeobject.c` binds `type`'s `nb_or` slot to `_Py_union_type_or`
  in `Objects/unionobject.c`. The operation can return an operand or `NotImplemented`.
  `Objects/abstract.c` handles `type[T]` separately from `C[T]`.
- `Lib/abc.py` and `Lib/_py_abc.py`: `ABCMeta` inherits union dispatch
  from `type`. Neither `ABCMeta` nor `ABC` adds a subscription hook.
- `Lib/typing.py`: `_ProtocolMeta` inherits from `ABCMeta` without an override.
  `Protocol` inherits `Generic.__class_getitem__`. On success this returns
  `_GenericAlias`. In 3.12 and 3.13 `Objects/typevarobject.c` calls
  `typing._generic_class_getitem` for this operation.
- `Lib/enum.py`: `EnumMeta` (3.10) and `EnumType` (3.11 to 3.13) define
  `__getitem__`. They read `_member_map_`. An enum is not a plain class.

The proof applies to the exact bases. It does not trust a user metaclass
that inherits from a standard metaclass. Third-party bases keep the hold.

## Limits and checks

The existing bounds on class resolution also limit this proof. A decorated
dataclass keeps the hold even when its decorator preserves the class.
The write check covers the scan. A computed attribute write can prevent
the proof for unrelated classes.
The collector reports the first unread annotation per module. Eval decides the rule.

`constructs_aliases_tests.rs` checks the importing module for the examples
from #2694, unresolved and inherited bases, and plain classes.
`declared/kind_tests.rs` checks version limits, shadowed and replaced
bindings, and user subclasses of `ABCMeta` and `EnumType`.
