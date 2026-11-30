# AD-1991: State generated Python files outside the scan

**Decision.** A Python scan can name exact repository-relative `.py` files in
`[scan].exclude_generated_sources`. Request version 10.1.0 records these paths.
The collector lists each path outside the scan scope, whether the file exists or not.
An import into an excluded module remains unresolved. The declared path supplies a project
name and its package prefixes, without evidence that an excluded module or an unread package is
available.

The shell scan excludes only `src/archkeel/_version.py`. Hatch can still write that file.
The shell imports no generated code. `--version` reads the `Version` header from the installed
distribution metadata. A wheel has metadata beside its package. An editable install has metadata
in the interpreter's installation directory. A source tree without metadata prints the previous
fallback. The version lookup runs only for `--version`.

**Rejected.** Follow `.gitignore` for source selection. It can hide an unrelated source file.
Use `importlib.metadata.version()`. It can invoke custom distribution finders and opens a
runtime window (AD-1780). The shell only needs to read package data.

**Limit.** Scan rules apply to the declared scope. The setting does not resolve an import or
exclude copies at other paths. The version lookup expects one distribution metadata file
at the install location. It does not search arbitrary import paths.

**Checked by.** `tests/test_cli_native_python_imports.py` checks equal PASS frames with the file
absent or present. It also checks a forbidden written import and unresolved imports into the
excluded module. A namespace package stays unresolved when an excluded file is its only named
source. The CLI tests compare the reported version with editable and wheel metadata.
