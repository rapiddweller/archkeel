# AD-1691 A module object opens the classes it reaches, and a hook opens its subclasses

**Status.** Accepted. Issue #2088, part of #1919. It amends [AD-518](ad-518-the-python-collector-writes-the-symbol-declarations-that-it-binds-once.md) (rules 7 and 8, the members of a class) and #2129 (a base of another module).

**Reason.** Eight modules of CE (CE `42d31f47`) opened the members of every class of the scan. Each used a module object through an import: `tags.EL_KEY` (a constant), `errors.DomainError`, `dryrun._WorkerFailure`, a tuple of rule modules, and `object.__setattr__(current, "__cause__", ExternalFailureCause(...))`. The scan cannot tie such a use to one module (a re-export), so `escapes::all` opened all 539 modules. A class of a module with a base of another module also lost its members, whatever the base was. 23 classes of the `domains.api` facade stayed `member_no_record`.

**Decision.**
1. **A module object opens what it reaches.** A use of an imported module as a value, or a path below it, adds that module to a set. The set is closed over the names that each module imports. An imported class name escapes (the name-based rule that an imported class already has), and the escape follows each re-export to the class, through an alias too (`A as B`, then `B as C`). A module that it imports as an object joins the set. A module of the set opens. No other module does.
2. **The whole scan still opens** for a write through an imported class, for a path whose root the scan cannot resolve, for an unaliased dotted import (`import a.b` binds the package `a`, and `import a.c` binds the same name), for a module alias that another statement binds again, and when the closure holds a module that can export a name by a function (`__getattr__`, a star import, or an opaque body).
3. **A write call has a target.** For `setattr`, `delattr`, `vars` and `__setattr__`, the receiver and the first argument are the target. A value that the call stores escapes by its own use, as any passed class does.
4. **A hook is what opens a subclass.** A class with a base of another module keeps its members unless that base, or one of its bases, binds `__init_subclass__`, or a write or an escape in the scan can bind one (its module is open, or its name escapes). The hook runs after the class statement and can bind names in it. A metaclass or a class decorator already gives the base no record, so no kind.

**Rejected.**
- A closure over each import of a reached module. It held 411 of 539 modules on CE.
- A flow analysis of a class that a dict or tuple stores. The 23 classes that remain withheld are stored this way (`{ENUM.Append.value: AppendConverter}`), and a store can be written later.
- A rule for `isinstance` and `issubclass`. It is a separate escape rule.

**Limit.**
- A class that a tuple, a dict or an argument stores keeps no member. On CE this holds 22 `member_no_record` classes of `domains.api`.
- The path `a.b.C.x` opens the module that holds `C` as far as the scan resolves submodules, and the whole scan for an unresolved root.
- No verdict of CE changes by this record alone: the positions of these classes now name their next cause (a type, a facade, an escape).

**Tests.** `native/python/src/survey/declared/hooks_tests.rs` (a base with and without a hook, a chain, a constant read, a write through a path, a module object in a tuple, a re-export, a lazy module, a stored value, a written class) and the two updated tests of `kind_tests.rs`.
