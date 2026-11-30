# AD-1920: Literal targets in import syntax are doors

**Status.** Accepted (owner decision 2026-11-30, #2337). Amends
[AD-1770](ad-1770-proven-fixed-runtime-loads-fail-every-contract-scan.md).

**Reason.** React and Angular use `import("./module")` to split code and load it on demand.
Dart uses `deferred as` for the same purpose. Load timing does not change the written dependency.

**Decision.** In each language, a literal target in import syntax supplies a dependency door.
Resolve it in the language's import mode. Apply the ordinary dependency rules, including
`complete_requires`, `through` ports, cycles and `interface_boundary`. `layer_order` still checks
the declared requirements. TypeScript `import("module")` in a type position supplies a type-only edge.

A proved fixed target through a runtime loader API still fails `FIXED-RUNTIME-LOAD`.
This includes Python `importlib.import_module` and `__import__` and a proven CommonJS `require()`
call. TypeScript `import name = require("module")` is import syntax.

**Limit.** A computed target stays a window. The resolver still reports targets it cannot resolve.
The edge proves a dependency, without proof that the module loads at runtime.
A TypeScript import call proves use of a published module entry in contract hygiene.
It does not prove use of a published symbol.

**Rejected.** Banning all lazy imports prevents ordinary code splitting. A contract exemption
would hide a dependency that the import rules can already check.

**Checked by.** `tests/test_cli_typescript_import_call.py`,
`tests/test_cli_native_dart_imports.py` and `tests/test_cli_native_core_scan_fixed_runtime_load.py`.
