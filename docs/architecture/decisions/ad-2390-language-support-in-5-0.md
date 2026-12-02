# AD-2390: Language support in 5.0

Status: accepted. Decided by the owner, 2026-12-01. Supersedes AD-2360.

## Support by language

| Language | Support in 5.0 |
|---|---|
| Rust | Facts from `rustc` only. |
| Python | The import resolver of its collector. |
| TypeScript | Import level only. |
| Dart | Import level only. |

Import level means: the collector states imports, their targets and the gaps that block
them. It states no symbols, calls, references, bindings or constructs.
TypeScript controls exports; ArchKeel 5.0 checks imports and modules, not future exports of a granted module.

## Refusal at contract load

A reply of an import-level language states no symbol facts. The core reads one capability of
the reply profile (`Profile::import_level_only`). When the capability is set, the core refuses
each rule that needs symbol facts, each symbol-level `through` port, and each symbol-level `public`
entry. The message names the language and the affected contract items. Dart and TypeScript use the same check.

## What the TypeScript cut deletes

The collector no longer rebuilds the compiler. It deletes the symbol and script resolution:
`resolution.rs`, `site_*`, `sites`, `symbols`, `symbol_table`, `definitions`, `members`,
`class_*`, `constructors`, `decorators`, `umd*`, the `script_*` analysis, `std_globals` and its
data file `standard_libs.json`, the scope `walk`, `exports`, the export witnesses of named
imports, the test-only dump and the repository preload discovery.

The module resolution stays: the TSConfig, `paths`, package lookup and import targets. The
import-level windows stay: a computed `import()` or `require()`.

## Windows of scripts outside the scan roots

The scan cannot resolve which scanned code reads which global. So the collector reports one
window for each script outside the scan roots that can write a global. A script can write a
global when it has a write that replaces or patches a global, or when it is a classic script
with a top-level binding. A script that the collector cannot parse is a window too. The window
names the script and the line of its first write. The kind is `typescript_outside_script`.

An approval in `declarations.window_approvals` binds the script path and the kind. An edited
path does not inherit the approval. Only the owner approves a window.

## Known limits (not done yet)

- A script that writes a global through a computed key or an alias is a window only when the
  detector of `outside_forms.rs` reads the write.
- The window count is higher than before, because every outside script counts, not only the
  scripts that a scanned reader needs.
- The contract declaration `window_patterns`, the Explorer readers of `pattern_inputs`
  and the frame field have no producer now. They are inert and are a follow-up deletion.
