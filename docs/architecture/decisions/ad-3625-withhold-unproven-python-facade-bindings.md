# AD-3625 · Withhold Python facade bindings with an uncertain origin

**Status.** Proposed for #2630.

A single import statement can name a missing or deleted binding. The Python
route resolver already marks an uncertain hop. Withdraw its positive binding
evidence at that point. Keep the written name, source location and cause.

Use the same evidence for ordinary and guarded imports. A grant cannot prove
that a name exists. An independent violation must still fail the rule.
A guarded re-export with a proven origin retains its written name.

A second resolver in Eval would duplicate the Python alias graph. Rejecting
every withheld route would also reject a known binding when only the export
list is unreadable. This decision covers uncertain hops in the scanned graph.
It makes no claim about runtime mutation or signature conformity.

Run the CLI examples in `tests/test_cli_native_python_facade.py` and the
existing Python re-export and held-route tests.
