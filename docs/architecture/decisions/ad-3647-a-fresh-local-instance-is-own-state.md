# AD-3647: A write on a fresh local instance is own state

**Status.** Proposed, #2647. This refines AD-2260 rule 10 and AD-2532 for the Python collector only.

A write `box.x = v` on a local name is own state when one statement `box = Class(...)` is the only binding of `box`.
The function must hold that statement and the write. A parameter, an import, `global`, `nonlocal`, `del`,
a loop target or a walrus must not bind `box` again. A nested function or a comprehension must not hold the write.

`Class` must be a plain class at the module level that the scan proves bounded (AD-2260 rule 6).
It must also be constructible: no decorator, metaclass or foreign base, and no `__new__`.
The class body holds only plain methods and literal values. This leaves no descriptor of another module.
A method header has no default value, and its annotations are only names or texts, because a header runs in the class body.
The module must not read `globals()`, `vars()` or `locals()`, run `exec`, `eval` or `compile`, or store through a namespace.
A function with a private spelling (`__name` without a trailing `__`) has no fresh instance, because the class can mangle two spellings into one local.
The module must not store `__new__`, `__class__`, `__setattr__`, `__delattr__` or `__bases__` on any value.

Every other write stays a window. This rule leaves these classes open: dataclasses,
classes with properties, and classes with a class attribute that a call computes.
A `__new__` method keeps the construction open, because it can return an object of another class.
A base class that another class reads is not proven bounded. This is existing behaviour.

The counter-examples are in `uses_scope_tests.rs`. Each one keeps the window: a parameter,
a foreign class, an unknown factory, a second binding, a nested `nonlocal` rebind, a closure write,
a `global` name, a shadowed class name, and each hook above.
