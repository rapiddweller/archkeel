# AD-4521 Use Ruff to read Python syntax

**Status.** Accepted by the owner on 2026-12-26 for Python step P1.

The Python collector uses the newest grammar in the pinned Ruff parser.
The current pin, 0.0.21, reads Python 3.15 syntax. If Ruff rejects a newer form,
or if the file is not UTF-8, the scan gives a gap with the file and reason.
If Ruff cannot read a string in a type position, the scan records missing import evidence
at the string. The gap can make a rule UNKNOWN. It does not report a runtime loader.
Text values in `Literal` and text metadata in `Annotated` are data.

The scan records written dependencies even if CPython would reject the
file during compilation. The collector does not check whether the file
runs. This supersedes the parser checks in AD-334, AD-389 and AD-402.

The project requirement still selects the standard library for import
analysis. A requirement such as `>=3.10` can select 3.11 without a `python`
key. That selection does not restrict the grammar.

The Python collector tests cover located parser errors and written imports.
`tests/test_cli_python_target.py` covers independent grammar and library selection.
