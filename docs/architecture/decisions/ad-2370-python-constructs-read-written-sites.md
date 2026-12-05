# AD-2370: Python constructs read written sites

## Context

Runtime code can contain any construct. It does not change the syntax that the scan reads.
Treating a runtime window as a missing written construct holds unrelated rules.

## Decision

Read construct sites from Python syntax and literal type annotations.
Resolve direct imports of builtin calls and `typing.Any`.
Keep a runtime effect as a window. Do not infer its contents.
Name an unread annotation or an unresolved imported binding as an unseen form.

The `any_annotation` receipt uses `decided` for this written inventory.
Older partial receipts keep their standard-library premise.
The rule reads each written annotation even when a runtime window is open.

## Alternatives and limits

Runtime data flow does not prove which code is written.
An unresolved alias, a type comment, or an unparseable annotation keeps the affected rule UNKNOWN.
The survey does not parse generated code as a source file.

## Check

`tests/test_cli_python_written_constructs.py` checks direct and aliased calls, annotations,
runtime text, and unread forms. The existing profile tests keep runtime windows visible.
