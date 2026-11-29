# AD-1690 A lazy export in a branch of `__getattr__` is no module escape when its target is proven an object

**Status.** Accepted. Part of #2232. It extends [AD-560](ad-560-a-lazy-import-table-bounds-the-import-calls-of-a-module-getattr.md) and AD-654 (the table form) to the branch form.

**Reason.** A package that exports an object lazily gave a held route (`uncertain_hop`), and its eager twin gave PASS:

```python
def __getattr__(name):
    if name == "app":
        from ._app import app
        return app
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
```

The table form (`import_module` over a literal table) was proven in AD-560 and AD-654. The branch form has no table: the keys are in the tests and the targets are in the `from` statements.

**Decision.**
1. The function is read only when it is exactly: one plain positional parameter; a list of branches `if <parameter> == "<key>": from <module> import <name> [as <alias>]; return <alias>` with no `else` and no other statement; one final `raise AttributeError(...)` with the builtin class and arguments that are texts, the parameter or `__name__`. Any other statement, test, return or call can run code or return another value, so the whole function is unproven.
2. A branch names a module (`from . import x`, a star import, two names) is no key.
3. A key is proven when the target module is a module of the scan and the name is bound once there, by one of:
   - an undecorated function (never a module), or a plain class: no decorator, base, keyword or type parameter, so no metaclass (own or inherited) can make its creation return a module (Codex P1 on #2268);
   - a call of an undecorated class of the same module that has no base, keyword (no metaclass) and no type parameter: an instance of a plain class;
   - a re-export by one `from` statement of such a name, followed up to 4 times.
   The identity is the binding and the definition, never the spelling of a name or a decorator: a project decorator called `dataclass` that returns a module, a metaclass `__call__` that returns a module and a call of a function all keep the hold.
4. A proven key has the source of the table form, `Attr(module, name)`. The agreement check of AD-654 stays: each binder of the key in the package agrees with the value, and the key names no submodule.
5. Everything else keeps the hold, as before.

**Evidence.** `tests/test_cli_python_lazy_branch.py` (a lazy export has the verdict of its eager twin; each counter-example keeps the hold and Python shows that its value is a module). The unit tests of `lazy_branch.rs` pin the form of the function.

**Measured** on the CE ZERO frame (`designs/CE-ZERO.md`) and the EE ZERO frame (`designs/EE-ZERO.md`) with and without the rule: no verdict and no gap count changes (CE 255/21/0, 299 `boundary_type_position`, 154 `interface.usage_unknown`; EE 256/221/2, 1,192 `interface.usage_unknown`). The two products have four module-level `__getattr__` functions (CE `interfaces.cli` and `interfaces.mcp`, EE `authoring` and `domains.registry.converters`); none changes a verdict. CE `interfaces.cli` returns `typer.Typer(...)`, an external call that can return any object, so it stays held by design. I did not trace the other three one by one.

**Not done.** The report does not name the line of an unproved lazy export: the held route names the hop (`uncertain_hop app.cli.app`), as before. A `__getattr__` that is none of these forms, and a value that is an external object, stay held.
