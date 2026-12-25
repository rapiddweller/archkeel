# AD-293 Python detection checks `src` before the repository root

**Status.** Accepted. Issue #827.

**Decision.** Use `src/` when it contains a top-level Python package. If it has no such package,
search the repository root. Keep the existing package-name match when several packages exist.
When detection fails, name the directories searched in the scope diagnostic.

**Declared folders first (#3148).** Read the folder that the build backend declares before `src/`: `python-source` of maturin,
then setuptools in `pyproject.toml` (`packages.find.where`, else the `""` entry of `package-dir`), then the same two settings in `setup.cfg`.
A declared folder counts only if the scan can use it: a readable folder inside the project, not the project folder itself, with a package.
A folder inside another declared folder is already read. Each usable folder is a scan root. If none is usable, the search is the same as without a declaration.
Discovery states each folder that it did not use, with the reason, as a project gap. A contract scan without `roots` uses the same folders but does not state the reason.
From `setup.cfg` only the first `where` counts, as in setuptools. If `setup.cfg` is not UTF-8, the scan ignores it and states that.
`setup.py` is code, so the scan does not run it and reads nothing from it. A folder that only `setup.py` names is not found:
the search uses `src/` and the root as before. Set `roots` in `archkeel.toml` for such a project.
A `package-dir` entry for one package (`shop = "lib/shop"`) is not read.
A contract without `roots` can get another verdict, because the scan reads other files. A violation in `lib/` changes UNKNOWN to FAIL.
If `lib` is declared, a violation in `examples/` or `src/` is no longer read and changes FAIL to UNKNOWN. No case becomes a new PASS.

**Reason.** Repositories can use `src/` for another language and keep Python at the root. An
existing `src/` directory alone does not prove that Python uses it.

**Rejected.** Always prefer `src/`; require `--source` for a root package. The first misses valid
Python layouts. The second makes a deterministic layout needlessly manual.

**Limit.** Detection recognizes packages by `__init__.py`, as before. Namespace packages and
other layouts still need explicit `--source` and `--namespace`.

**Checks.** `tests/test_onboarding.py` checks root fallback, package-name selection, and retained
`src/` selection. `tests/test_explore.py` checks the Rust-only `src/` demo and the reported scope.
