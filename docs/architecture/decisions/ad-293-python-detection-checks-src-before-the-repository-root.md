# AD-293 Python detection checks `src` before the repository root

**Status.** Accepted. Issue #827.

**Decision.** Use `src/` when it contains a top-level Python package. If it has no such package,
search the repository root. Keep the existing package-name match when several packages exist.
When detection fails, name the directories searched in the scope diagnostic.

**Declared folders first (#3148).** Read the folder that the build backend declares before `src/`: `python-source` of maturin,
then setuptools in `pyproject.toml` (`packages.find.where`, else the `""` entry of `package-dir`), then the same two settings in `setup.cfg`.
Each declared folder with a package is a scan root. If no declared folder has a package, discovery states a project gap with the folder names.
`setup.py` is code, so the scan does not run it and reads nothing from it. A folder that only `setup.py` names is not found:
the search uses `src/` and the root as before. Set `roots` in `archkeel.toml` for such a project.
A `package-dir` entry for one package (`shop = "lib/shop"`) is not read.

**Reason.** Repositories can use `src/` for another language and keep Python at the root. An
existing `src/` directory alone does not prove that Python uses it.

**Rejected.** Always prefer `src/`; require `--source` for a root package. The first misses valid
Python layouts. The second makes a deterministic layout needlessly manual.

**Limit.** Detection recognizes packages by `__init__.py`, as before. Namespace packages and
other layouts still need explicit `--source` and `--namespace`.

**Checks.** `tests/test_onboarding.py` checks root fallback, package-name selection, and retained
`src/` selection. `tests/test_explore.py` checks the Rust-only `src/` demo and the reported scope.
