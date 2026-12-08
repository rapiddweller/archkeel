# Remaining work register (2026-12-08)

One register. `cutover/v6` is the integration head. Audit reference `c64e9c46f`: the audit text is not in the repository and I could not find it (no issue, PR comment or scratch file); the finding IDs below come from the directive only, so each status says what the head shows for that ID, not what the audit wrote.
Gate: **PR** = before #2527 merges; **REL** = before the 5.0 release; **OPT** = optional after the release.

| Blocker | Finding IDs | Owner | Affected code | Dependencies | Remaining effort | Acceptance evidence | Gate |
|---|---|---|---|---|---|---|---|
| Collection errors of 7 test modules | CI-01 | Integrator | 6 test files | - | REMOVED (`pytest --collect-only`: 0 errors) | `tests --collect-only -q` | PR |
| Wheel test: `source/native` was a file, not a directory | CI-02 | Integrator | `tests/test_cli_installed_wheel.py:79` | Studio assets | REMOVED in `e1f565c39` (verified cause: `copy2` onto a missing directory); the wheel test itself not run on the head | test green in the hosted run (needs Node 22, esbuild) | PR |
| Duplicate module `tools.system_parts` / `system_parts` | CI-03 | Integrator | `tools/self_scan_cache.py` | - | REMOVED: one import form; mypy 72 files clean | `mypy` as in the Makefile | PR |
| Full Python run: 132 failed of 6286 (24 min) | CI-04 | per group below | 31 files | - | see groups | one green run | PR |
| - group: Rust impl oracle (26) + orphan impl (17) | CI-04 | Compiler | `test_collector_native_rust_impl_oracle`, `..._orphan_impl` | - | 2-4 h; 3 of these pass alone, so part is contention | green in one run | PR |
| - group: UML rows (`literal_call` 12, `ts_import_call` 6, `uml_needs` 12, `python_symbols` 7) | CI-04 | Data | UML tests after the v6 UML move: expected `UNKNOWN`, got `FAIL`; a row name | - | 4-6 h; guarantee per row | green; verdict changes carry a reason | PR |
| - group: `interface_receipt` 9, `shop_system` 6, `fixture_matrix` 5 (F-architecture, F-architecture-tests, M-review-workflow UNKNOWN), `type_port` 4, `python_target_symbol` 4, `prototype_patch` 4, 14 single tests | CI-04 | Studio / Compiler / Data by file | 14 files | door/window decisions | 6-10 h | same | PR |
| `make self-check` reads FAIL | AUTH-01, ARC-01 | Integrator + owners | root + 17 crate nodes | - | verdict read; 71 REQUIRES + 6 + 8 file size + 12 cycles + 444 windows listed in `self-check-findings-2026-12-08.md` | the list shrinks by named decisions | PR |
| 71 REQUIRES crossings: items used outside the old public lists | ARC-01 | Data (core, report, contract, facts), Compiler (rust, collect) | `core`->`contract` 37, `eval`->`contract` 17, 17 more | Data/Compiler branches `cutover/*-fix-1` | 3-4 h each | each: public list extended with a reason, or code changed | PR |
| 8 empty `through` in Core, 8 in Collect | ARC-02 | Data / Compiler | node grants | interface design | NOT DONE here: grants now carry the whole old public list, not a deliberate design | owner design per grant | PR |
| 19 root rules `decided_by: agent` | AUTH-01 | OWNER decision | `.archkeel.json` | - | 18 external-scope rules + LAYERS are drafts that need the owner; NATIVE-INTERFACE-BOUNDARY is dropped; the other ported rules carry their old `architect` role | owner signs each rule | PR |
| Bridge/holds classification (CON-01/02) | CON-01, CON-02 | Integrator | below | before the one regeneration | NOT REMOVED. Done: the classification below. Not done: any deletion; the grammar was regenerated once already (see below) | deletions + a second regeneration, decided by the owner | PR |
| Legacy removal classification | SND-01, SND-02 | Integrator | below | - | classification only; no deletion | `git grep` consumers | REL |
| 24 module cycles, 14 oversize files, 444 windows | ARC-01 | owners of files | `self-check-findings-2026-12-08.md` | - | 12 cycles, 14 files, 444 windows (403 Studio) | rules PASS or a named decision | PR for cycles and size, REL for windows |
| Generated-artifact scope (serde/derive, 2661 gaps) | ARC-01 | OWNER decision | collectors | - | proposal only: a scope that excludes generated code needs an owner decision; not built | decision | REL |

Critical path: owner decisions on the 71 crossings and on the 19 root rules, then one more regeneration if CON-01/02 changes the grammar, then the 132 test failures, then the hosted run (Node 22, esbuild, AJV).
Largest uncertainty: how many of the 132 failures are contention or fixture moves and not defects (3 of 8 sampled pass alone).

## Classification: node6_bridge, provisional, grants, flat_contract, directory_usable, Usable (CON-01/02)

| Item | Consumer evidence | Class |
|---|---|---|
| `node6_bridge::provisional()` | `contract/src/policy/directory_tree.rs:155` (the only caller) | KEEP as the typed projection of a node into `Component` (meaning-preserving); name stays |
| `node6_bridge::grants()` / `surface()` | `directory_tree.rs:181`; `node6_semantic.rs:324` has a second `grants` | MIGRATE: two readers of one rule; merge into one |
| `Fate` table `FIELDS` with `Held("S4 layout" / "S6 lifecycle" / "S8 ...")` | `node6_bridge.rs:33-124`; `node6_tests.rs` (the unmapped-field control) | KEEP the control that every field is projected or held; DELETE the milestone names (S4, S6, S8) from the hold text: they are M0 migration words |
| `ContractTree::flat_contract()` | `core/src/part.rs:30`, `core/src/contract.rs:157`, `contract/src/contract.rs:96`, `contract/src/testing.rs:289`, `policy/tree.rs:84` | MIGRATE: it builds the marker-5 `Contract` shape (`schema_version`, `mount`) that rules and the model read; DELETE when Model and Eval read the tree directly (not done: it is the one reader seam) |
| `core::contract::directory_usable()` / `Usable` | `core/src/contract.rs:156,190`; 12 users in `provenance.rs`, `scan_contracts.rs`, `engine.rs` | KEEP `Usable` (verified tree + digests + node walk); rename after `flat_contract` goes |
| marker-5 gates `... requires contract schema_version 3.x` | `contract/src/rules.rs:69-118` | DELETE: version words of the retired flat format; no flat contract is read |
| `Contract.version`, `mount`, `schema` fields | `contract/src/document.rs`, `directory_tree.rs:78-86` | MIGRATE with `flat_contract` |

## Classification: legacy (SND-01/02)

| Item | Consumer evidence | Class |
|---|---|---|
| `fixtures/archkeel-target` | `tests/archkeel_target_fixture.py` and 8 tests (`test_explorer_target_real.py`, ...) | KEEP until those tests migrate; the owner of the Studio target tests decides |
| `ARCHKEEL_TARGET_IS_MARKER_5` skips | `git grep` | MIGRATE per test |
| Reach declarations `trojan_horse_reach`, `door_reach` | contract `declarations`, `eval/src/premises.rs`, `model/src/door_reach.rs` | KEEP the required compiler evidence (reach of declared sites); the retired Reach semantics are `door_reach`/`door` spellings, already refused by name |
| `Component.packages` (always empty in v6) | `selection.rs`, `ownership.rs` | DEBT (named in the PR text) |
| `native/report` HTML Rust | Data owner removes | OWNER Data |

## Regeneration

The grammar and `docs/rules.md` were regenerated once at `cc441ea7f` (budget definitions removed, `scan.exclude` and optional scan fields in). Nothing in this register changes the grammar yet. If CON-01/02 changes it, there is one more regeneration, and its digest change is justified by that change only.
