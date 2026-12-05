# AD-2406: State Rust platform coverage

Status: accepted. Decided by the owner, 2026-12-02. Implementation is not complete.

## Decision

The Rust checked scope is the host configurations of the compiler facts matrix. The scope premise
names the host platform. It says that code built only for other platforms is listed and not checked.
Test-only code (`cfg(test)`) is outside the checked scope.

A coverage row names each unexamined platform-only site with its file, line and condition. The row
does not hold a rule. It makes no claim about the code outside the checked scope.

Unbuilt code that is not proven to be platform-only remains a typed coverage UNKNOWN. A condition
that names an unknown feature or an unknown cfg must not become a platform exclusion by guess.
The compiler parser measures the source before cfg removal. A compiler-loaded source is not identified
by its file extension.

## Known limit

The item inventory does not yet cover cfg attributes on expressions and statements. On the measured
workspace of 2026-12-01, the compiler probe found 24 such attributes:

- Feature, 11: `native/python/src/main.rs:35`; `native/rust/src/edges.rs:93,95,102`;
  `native/rust/src/impl_edges.rs:399`; `native/typescript/src/main.rs:86`;
  `native/typescript/src/records_lists.rs:78`; `native/typescript/src/scan.rs:131,140,150,157`.
- Windows, 3: `native/collect/src/repository.rs:74,86`; `native/collect/src/worker.rs:56`.
- Test, 2: `native/collect/src/worker.rs:21`; `native/snapshot/src/work.rs:131`.
- Unix or not-Unix, 8: `native/collect/src/lib_tests.rs:187,193`;
  `native/collect/src/repository_tests.rs:166,174,275,338`;
  `native/core/src/scan_workers_tests.rs:44,46`.

The count is a measurement of that workspace, not a coverage proof for another repository.

A second known limit: the parser reads source before macro expansion. A `#[cfg(...)]` that a
`macro_rules!` body writes is only tokens there, so the inventory does not list it. Measured on
rustc 1.97: `#[cfg(any())] fn` and `#[cfg(any())] impl` inside a macro body give no inventory row
and no HIR item. The same holds for `stripped_cfg_items`, which names no unnamed `impl`.

## Known limits (not built)

- `#[cfg]` inside a `macro_rules!` body: the parser reads source before expansion, so this cfg has no inventory row.
- cfg inside a file that `include!` loads: its code is compiled and its written sites are covered; only the cfg inventory misses it.
- The per-site key of an unlocated site (compiler owner and ordinal) can differ between configurations. A collapse loses precision; the gap stays a gap, so there is no false PASS.
- `cfg_attr` and cfg on expressions and statements: not in the inventory.
- `cfg(test)` items are outside the checked scope (stated in the premise).

Platform rows: an item that only another platform builds is listed in `platform_coverage` with file, line and cfg. It holds no rule.

A condition whose every arm is a platform condition or `test` is a platform row (`any(windows, test)`: in production it builds only on Windows). A condition with another arm is a typed UNKNOWN.
`PlatformGap` is public in the facts component: model, report and the Rust collector read it.
