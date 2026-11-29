# AD-1540: A read of a re-exported module name is keyed by its receiver

Status: accepted. Issue #2142. Narrows AD-1152 (#2085). The soundness rule of AD-1152 stays: the
first read of a module value is a site.

## Why

AD-1152 made each read `x.name` a site when `name` is a re-exported module name (`xml`, `warnings`,
`multiprocessing`). It did not look at `x`. A read of a field of an object, such as `self.xml`, is no
read of a module of the project.

## Decision

A read `x.name` is no site when `x` is provably no module:

1. A local of an outermost function that is bound once in the module, to a literal, a display, a
   comprehension or a call of a proven class.
2. A literal, a display, a comprehension or a call of a proven class as the receiver itself.

`self` is no proof. `K.go(util)` calls the method with a module as `self`, and so can `map(K.go, ...)` or
`getattr(K, 'go')`. No local rule closes these calls.

A class whose name is written through an attribute (`mid.K = f`) or named by any string in the scan (`setattr(mid, 'K', f)`, `vars(mid)['K']`) is not proven. A proven class is a module-level class, bound once in its module (`K = factory` or a star import gives no proof), with no metaclass. Its body holds only a string or `...`, `pass`, a method that is not `__new__`, a nested class
and an assignment to names other than `__new__` whose value has no `:=`; an import, `match`, loop, `if`, `with` or `try` in the body gives
no proof, because each can bind `__new__`. A write of the attribute `__new__` or the string `"__new__"` anywhere in
the scan removes every proof. A class decorator is trusted only as a bare name that resolves through the imports to
`dataclasses.dataclass`, `typing.final`, `typing_extensions.final`, `functools.total_ordering` or `enum.unique`,
whose root name has no other binder (`dataclass = wrap` replaces the import). A decorator or a base whose last name the scan writes through an attribute (`dc.dataclass = wrap`) or names as a string is not trusted. Identity of a class, base or decorator reads only the names that an import statement binds itself, never an alias (`Alias = K` after `K = alloc`). A library name is not trusted when a source root of the scan has the same top module (a project `dataclasses.py`). A method with a decorator, or a default or annotation with `:=`, and a field annotation with `:=`, and a nested class with a decorator or a base, give no proof. A call (`@final(wrap)`,
`@dataclass(frozen=True)`) is no form. A project function named `dataclass` is not trusted. Each base is a proven
class of the scan or a plain base: a builtin (`object`, `Exception`, `dict`, ...) or a library class by its
qualified name (`abc.ABC`, `enum.Enum`, `typing.Generic`, ...). A builtin base counts only when no binder of the module shadows it. A subscripted base (`B[int]`) calls `__class_getitem__`, which can return any class: only a library base keeps its proof. The root name of a base needs no other binder (`ABC = Alloc` after `from abc import ABC` gives no proof). A qualified base such as `mid.ABC` resolves
through the imports; the final name alone is no identity. A relative import binds nothing here, so a class
that it names is unproven. `ModuleType` is no plain base. A class without a proof removes the proof of each
base of it, also a class that is nested or bound twice.

Everything else stays a site: an import binding, a parameter, an attribute, a call result, a local bound
twice. A parameter with an annotation is no proof, because a module can be passed as an argument.

## Measured

CE `e1000a6e` and EE `9177e3743`, the core of main and the core of this change.

| Repository | `module_value` sites before | after | Rules PASS / UNKNOWN / FAIL before and after |
|---|---|---|---|
| CE | 6 | 6 | 176 / 99 / 1 |
| EE | 24 | 24 | 256 / 223 / 0 |

No site of CE or EE changes. Each of the 30 reads has a parameter or a call result as receiver, for
example `request: ReferenceRequest`, `message: WorkerMessage`, `model: SetupModel`. A proof for these
needs the annotation (unsound) or a flow rule for a project module that is passed as a value
(`f(util)` is no site today). That is a separate decision.

## Tests

- Rust, `hazards_module_value_tests.rs`: 25 receivers that stay a site, 11 that are no site, and the class
  proof through an import. Mutations (any receiver proven, no `__new__` write check, a base by its final name,
  a decorator by its last name) each fail a test.
- `tests/test_collector_false_pass_python_module_attribute.py`: 26 new plants that run under CPython 3.12 and
  must stay UNKNOWN or FAIL (among them `K.go(util)`, `__new__ = create`, a base `mid.ABC` with `__new__`,
  a project decorator named `dataclass`, a class name that its module binds again, a subscripted project base, a shadowed builtin base, a class replaced through a module alias, a `__new__` imported or matched in a class body, a rebound or called decorator, a `:=` hook, a rebound library base), and 2 controls that must be PASS.
