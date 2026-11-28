# AD-1600 Test source outside the scan roots is no product runtime

**Status.** Accepted. Issue #2240 (cause 1 of 5). It extends the test exclusion of [AD-770](ad-770-code-of-the-repository-outside-the-scan-that-writes-a-module-of-the-scan-withholds-its-routes.md).

**Reason.** The walk of the files outside the scan roots skipped only the directories `test`, `tests` and `__tests__` and the names `test_*.py` and `*_test.py`. The CE repository keeps its tests in `tests_ce/` and a `conftest.py` there does `monkeypatch.setattr(CeBoundedExecutor, "execute", ...)`. That write counted as a write to a class of the scan, so every proof that a call of a class makes an instance (AD-566) was off for the whole scan. Test code is not product runtime, and the stated premise of the run already covers it.

**Decision.** A Python file outside the scan roots is test source, and the walk does not read it, when one of these holds (`survey/outside_testpaths.rs`):
1. `is_test_source` says so (unchanged).
2. Its name is `conftest.py`.
3. It lies under a literal path of `testpaths` in the pytest configuration of the root. The configuration is read as pytest reads it (`_pytest.config.findpaths`, `iniconfig`):
   - The file is the first of `pytest.toml`, `.pytest.toml` (pytest 9, `[pytest]`), `pytest.ini`, `.pytest.ini` (each wins even when empty), `pyproject.toml` with `[tool.pytest.ini_options]` or `[tool.pytest]`, `tox.ini` with `[pytest]`, `setup.cfg` with `[tool:pytest]`.
   - An ini header may end in a comment (`[product] # note`) and still opens a section. A line that starts with a space or a tab continues the value of the option before it, whatever that option is (`markers =\n    testpaths: scripts` is a marker). A line that starts with `#` or `;` is a comment. An option splits at the first `=`, or at `:` when the name part holds a colon.
   - The value of `testpaths` is split with `shlex.split`, posix mode: `checks\ data` is one path. A TOML string is split the same way; a TOML array is taken as it is.
   - Lines break where `str.splitlines` breaks them (also at form feed and NEL). `shlex` separates at space, tab, CR and LF only (a no-break space is part of a word). A continuation line after a section header and an option before the first header are refused. Python `isspace` decides what a line starts with and what is trimmed. A glob entry, an absolute entry and an entry with `..` name no path. **A file that pytest selects and refuses ends the search with no path**, and pytest does not go on to a file of lower priority. Refused are: an ini file that does not decode as UTF-8 or that `iniconfig` refuses (a duplicate section or key, an option before the first header, a line with no `=` and no `:`), a TOML file that does not parse, a native `testpaths` that is a string (only `[tool.pytest.ini_options]` takes a string; `pytest.toml` and `[tool.pytest]` need an array), a `pyproject.toml` with both `[tool.pytest]` keys and `[tool.pytest.ini_options]`, and a value that `shlex` refuses (an unclosed quote).

A `conftest.py` or a test path **inside a scan root** is not touched: the scan reads it as product code, and an import of it by the product is an import of product code.

**Counter-examples that run** (`tests/test_cli_python_outside_test_source.py`, each one with `setattr` on a class of the scan):
- A script outside the roots, a file under a directory that is not in `testpaths`, a glob entry, a `..` entry and a path that only shares a prefix with a test path (`checksum/` against `checks`) all keep the proof withheld (UNKNOWN).
- Codex found four forms where the first reading left product code out. Each is now a test with a writer that runs: `.pytest.ini` before `pyproject.toml`, a header with a trailing comment, `checks\\ data` as one path (also as a TOML string), and `markers =` with an indented `testpaths: scripts`. Further: an unclosed quote, a duplicate key, a `pytest.ini` without `testpaths` that wins over `pyproject.toml`, and a `tox.ini` that loses to a pytest table.
- A `conftest.py` inside the product package that the product imports keeps it withheld.
- A `conftest.py` at any depth outside the roots, and a file under a literal test path, keep the proof (PASS). Mutation: without rules 2 and 3 three tests fail.

**Rejected.** A move of the CE tests to `tests/`: the repository layout is not the tool's to dictate.

**Limit.** The plant `b-outside-roots-conftest` (a `conftest.py` that rebinds a name of the scan) is now a named open false PASS in `tests/python_review_plants.py`, as a write from a file below `tests/` is: pytest runs the write, the product does not. A test file that the product loads at run time by a computed name is the stated premise (AD-770). Test source is not read, so a gap that its own code would give is not given.
