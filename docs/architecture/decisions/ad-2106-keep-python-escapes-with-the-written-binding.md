# AD-2106: Keep Python escapes with the written binding

A file can import a class at module scope and import a package under the same name in a function.
The escape visitor combined both imports. It also lost a module re-export when a nested import
had the same name. Both errors affected `WINDOWS-ACCEPTED`.

Use the existing scope owner and the sole module binding from the import survey.
If the module owns the read, a nested import cannot replace that binding.
A `global` declaration, a second binding or a star import prevents this proof.
Keep the candidates when the scope does not prove a single module binding.
Follow written re-exports until the target or a cycle, without a hop limit.
Keep both candidates if a package binds another module under the name of a child.

Use the literal loader proof for a direct call and for a sole module assignment to that call.
`import_module` returns its target. With an empty `fromlist`, `__import__` returns the root package.
Keep the original dependency target. Include children of a package without `__init__.py`.
Name the exposed namespace at the use site.

Do not exempt annotations, unions or arguments. Each can pass on a module object.
Do not infer a module from an arbitrary factory result. A missing written binding still holds
the interface check under [AD-2210](ad-2210-python-doors-read-written-bindings.md).

`tests/test_cli_python_imported_escapes.py` runs the examples in CPython and checks the frame.
`uses_scope_tests.rs` checks a long chain. `uses_tests.rs` checks the root and child writes.

## Not done (owner decision, 21 December 2026)

The hold stays at module granularity. A module object that is handed on exposes every attribute
and every child module, so the hold cannot be limited to the one name. Example that must stay held:
`from P import sub; register(sub)` in one module and `m.inner.handler = fake` in another affect
a rule about `P.sub.inner.handler`. Eval already limits each hold to the modules that a rule reads.
The mechanism that #2106 describes (anchor the package when the callable proof fails) was removed
by #2805 and #2826. "Prove the origin of every name" is rejected (class C). A re-measurement of the
escape holds on DATAMIMIC EE is #2980. A module that `possible_escape` withholds has no gap record of
its own: #2988.
