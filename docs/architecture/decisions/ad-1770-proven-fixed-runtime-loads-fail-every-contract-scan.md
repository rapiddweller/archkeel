# AD-1770: Proven fixed runtime loads fail every contract scan

**Status.** Accepted. [AD-1920](ad-1920-literal-targets-in-import-syntax-are-doors.md) removes
literal TypeScript and JavaScript `import()` from the fixed-load rule.

**Decision.** Add the core rule `FIXED-RUNTIME-LOAD` to each linked contract scan. A known site gives FAIL even when the dependency is allowed, the call is deferred, or the target does not resolve. Report the call location and say `write a plain import`. Keep the import record and each edge it already proves. A self-import gives a finding without adding a self-edge.

Use this closed set:

| Profile | Proven runtime loader | Fixed target |
| --- | --- | --- |
| Python | Builtin `__import__`, bare or through a proven import of the function or `builtins` | One absolute dotted string literal. |
| Python | `importlib.import_module` through a proven import of the function or `importlib` | One absolute dotted string literal, the adjacent local literal of AD-1026, or a relative string with a literal package. |
| Python | `import_module` or `importlib.import_module` through the existing `__getattr__` table proof | An absolute literal or a relative literal with a literal package. |
| TypeScript | Runtime `import()` and CommonJS `require()` when the collector proves its binding | A nonempty literal specifier that the collector reads. |

An import alias does not change the loader identity. A visible replacement or another binding prevents a fixed finding. `spec_from_file_location()` creates a module spec, so its existing gap stays. A table of possible targets is no fixed call. Plain imports, stubs and TypeScript type-only imports do not enter this rule.

The collectors mark the import record. The TypeScript worker carries that mark on its private channel. The model reads the mark before it filters unresolved imports or adds declared reach. No declaration or baseline can accept the finding. An unmatched reach declaration remains visible.

Carry the rule as a typed standalone rule or a system part rule. A baseline reads its verdict directly. Use `FIXED-RUNTIME-LOAD/<part>` before the part writes report data. Reserve the ID family in contract rule declarations. The contract digest still identifies the original bytes. The release check requires the built-in row of each part to be PASS.

**Limit.** PASS requires coverage of the selected source and no unresolved loader sites. An open loader site gives UNKNOWN and names the existing gap. This includes computed targets and f-strings without placeholders, which the literal reader does not read. An implicit test exclusion in Explorer also holds PASS. An observed FAIL takes priority.

**Rejected.** A configurable rule leaves an opt-out. Checking resolved edges alone misses unresolved targets and self-imports. Rewriting IDs after the report is built misses explanation references, as in #2235.

**Checked by.** `tests/test_cli_native_core_scan_fixed_runtime_load.py`, `tests/test_cli_typescript_import_call.py` and `tests/test_cli_release_system.py`.
