# AD-1119: The Explorer leaves test sources out unless the config states the scope, and the core holds the verdict

Status: replaced by [AD-4099](ad-4099-verify-production-sources-only.md) for the verification scope. Part of #874. Amends AD-313.

Today a scan with a contract always leaves test sources out and names them in `excluded_sources`.
It refuses `exclude_test_sources = false`. Discovery includes test sources.
The rest of this record is history.

**Earlier scope (superseded the implicit exclusion below, before AD-4099).** Explorer changes the view, not the
verification scan. `Prepared::prepare` ignores the Explorer flag for source selection and does not
apply an implicit test exclusion (`native/collect/src/lib.rs`). If `scan.exclude_test_sources` is
absent or `false`, both `validate` and Explorer include test sources. If it is `true`, both exclude
them and report the excluded paths. Neither run gets an implicit test-scope hold. A violation in
`protocol.test.ts` therefore makes both runs FAIL when the setting is absent or `false`; both
PASS when the setting is `true` and no other violation exists. A violation in `protocol.ts` still
fails both runs when test sources are excluded.

## Why

Test code in a source root adds test-only calls and components to the Explorer view. `scan.exclude_test_sources` exists
since AD-313, but its default is `false`. A project that never set the key sees its tests in the Explorer. `archkeel init`
already writes `exclude_test_sources = true`, so only a hand-written config had the problem.

A first design only left the files out. Then the Explorer verdict could read PASS where `validate` reads FAIL: a file that the
naming rule takes for a test (`protocol.test.ts`, `test_result_exporter.py`) can hold the only violation. Agents read the
`verdict` answer as a verdict, so that is a false PASS.

## Historical decision (no longer the verification scope)

1. For a Python or TypeScript scan that the Explorer requests, `archkeel-collect` sets `exclude_test_sources = true` when
   the config does not state the key (`Config::test_scope_set`). The scan keeps `Scanned::implicit_test_exclusion`.
2. When the implicit scope removes a file, eval records `implicit_test_exclusion` and holds incomplete source rules.
   The run is UNKNOWN unless trusted observations already prove a FAIL. See [AD-2641](ad-2641-holds-preserve-proven-verdicts.md).
3. A stated scope (`exclude_test_sources = true` or `false`) gives no hold. The view then has the ruling of the same scan that
   `validate` makes with that config.
4. `validate`, `report` and `check` keep the config as it is: tests included by default.
5. The Explorer snapshot (format 7) stores the excluded paths. The `verdict` answer gives `excluded_sources` (a count),
   `excluded_paths` (cut by the byte bound, `excluded_paths_cut`) and a `scope` note. A snapshot of an older format says `null`.
6. Rust and Dart keep the config as it is. Their test rules differ.

## Historical effect

An Explorer on a project with test files and no stated scope shows the source coverage gap.
Violations with evidence from scanned files remain visible. `archkeel init` writes the key, so an initialized project is not held.

## Historical limits

- The view could hide test modules in the display only and keep the full ruling. That needs the collector to name the test
  files without removing them, and a filter of the topology. Not built.
- The test rules use naming conventions. On a copy of DATAMIMIC CE the default left out two production files by name
  (`test_result_exporter.py`, `data_mimic_test.py`); the Explorer verdict reads UNKNOWN and names them.
- The Studio browser view shows no count yet. The public collector stream carries no list (see #874).

## Historical checks

`native/collect/src/lib_tests.rs` (default, explicit false, explicit true, the hold) and `tests/test_explorer_verdict.py`
(a TypeScript project whose `protocol.test.ts` holds the only violation: `validate` FAIL, implicit view UNKNOWN, stated scope:
the view equals `validate`).

## Current checks

`native/collect/src/lib_tests.rs::explorer_does_not_change_verification_scope_with_or_without_an_explicit_test_flag`
checks equal source selection with Explorer off and on. `tests/test_explorer_verdict.py` checks the
planted `protocol.test.ts` with no setting, explicit `false` and explicit `true`. It also checks
that a non-test `protocol.ts` violation stays visible with explicit `true`.
