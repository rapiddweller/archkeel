# AD-2001: Keep the package version in metadata

**Decision.** Hatch still derives the distribution version from Git. It writes no Python version
module. `archkeel --version` reads the `Version` header from the installed `METADATA` file.
The version lookup runs only for `--version`. A source checkout without metadata prints
`archkeel unknown (source tree; package not built)`.

This replaces the version source in [AD-1780](ad-1780-delete-the-cameras.md).
An older checkout may still hold `src/archkeel/_version.py`. Remove that old output before
scanning the checkout. The shell scan uses its normal file selection.

**Rejected.** Exclude generated Python code from the scan. A path can affect import resolution
even when the scan does not read its bytes. Also rejected: use `importlib.metadata.version()`.
It can run a custom distribution finder. The version command only needs the installed data.

**Limit.** The lookup expects one distribution metadata file beside the package or in the
interpreter's installation directory. It does not search arbitrary import paths.

**Checked by.** `tests/test_cli_installed_wheel.py` and `tests/smoke_test.py` check the version
and the absence of the generated module. The smoke test runs on the wheel and on a build from
the sdist.
