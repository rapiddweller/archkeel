# AD-1991: State generated Python files outside the scan

**Decision.** A Python scan can name exact repository-relative `.py` files in
`[scan].exclude_generated_sources`. Request version 10.1.0 records these paths. The collector does not read
their code or use it to resolve imports. It reports one scope gap per path, even when the build
has not created the file. An import into an excluded module still needs resolution evidence.
The declared path can identify a project name. It cannot prove that the module is available.

The shell scan excludes only `src/archkeel/_version.py`. Hatch writes that file from the
distribution version. The version command still reads the installed module. The architecture
contract no longer claims the generated module as written shell source.

**Rejected.** Follow `.gitignore` for source selection. It does not record the reason for
each exclusion and can hide an unrelated source file. Treat `_version.py` as inert by name.
Its contents can change and do not establish a fixed runtime effect.

**Limit.** The setting does not close a scope or import gap. It does not accept directory
patterns or exclude copies at other paths.

**Checked by.** `test_declared_generated_source_cannot_change_the_frame` in
`tests/test_cli_native_python_imports.py`. It compares an absent file, a version assignment and
a file with a cross-module write.
