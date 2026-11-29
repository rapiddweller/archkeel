# AD-1631 A class with plain bases, and overloaded signatures, make no module

**Status.** Accepted. Issue #2240 (cause 5 of 5). It extends [AD-566](ad-566-a-call-of-a-bare-class-or-a-builtin-value-type-is-no-module.md) (call of a class that makes an instance) and the sole-binder rule of `survey/bound.rs`.

**Reason.** In CE, `EntitySchema(...)` (a class with a base) and `resolve_source_entity` (a `def` with `@overload` signatures: several `def` statements bind one name) stayed unproven, so an import of `BANK_ACCOUNT_SCHEMA` or `resolve_source_entity` escaped its module.

**Decision.**
1. **Class with bases.** A call of a class makes an instance when the class has no keyword (no metaclass), its body binds no `__new__`, each decorator is `dataclasses.dataclass`, and each base is a plain name that is: `object`; an import of a module outside the scan (the stated premise of AD-530); or a class of the scan that satisfies this rule itself, with the same depth limit. A base of another form (`mod.Base`, a call, a subscript) is not proven. A keyword or a `__new__` on any class of the chain makes the call unproven.
2. **Overloaded signatures.** Several module-level `def` statements bind one name when each but the last carries a decorator named `overload`, the last is a plain `def` with no such decorator, and all are directly in the module body. The last statement binds the name, so whatever `overload` returns is overwritten. A name bound only by `@overload` defs, or rebound after the real `def`, is not proven.

**Counter-examples that run** (`tests/test_cli_python_based_class_proof.py`; five plants return a module under CPython): a metaclass `__call__` on a base, `__new__` on the base, `__new__` on the class, a `metaclass=` keyword, a base that is an attribute (`holder.Missing`), a base that is a call, an `overload` that is a user function and no real `def`, and a rebind after the real `def`. Each stays UNKNOWN. A plain base, a chain of bases, `object`, an external base and a typed overload pass.

**Limit.** An external base class with a metaclass whose `__call__` returns a module of the scan is the stated premise (AD-530).
