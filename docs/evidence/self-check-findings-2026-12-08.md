# Self-check findings on the v6 tree (2026-12-08)

`make self-check` reads a verdict: FAIL. Nothing is approved, nothing is excluded to get this result.

## Grants: by intent, not by observed use

Before: 8486 REQUIRES violations (every crate grant named no operation). Now: 71.
The intent of each crate is its old architect-decided data in the flat contract (`requires` between crates, `public` lists of 1210 items).
The 47 crate pairs that the code uses are all 47 pairs that the old contract required. Each provider node now declares its old public list as `provides` (functions), `types` and `constants`; each consumer grants the operations of the providers it required.
Every such grant and node text says DRAFT and `decided_by: agent`: the architect decides.
Reproduction: the generator is a scratch script and is not committed; the result is in the `native/*/.archkeel.json` nodes.

## The 71 REQUIRES findings: unintended crossings (an item used that the old public list did not name)

| Count | Crossing | First site | Decision for the owner |
|---|---|---|---|
| 37 | core -> contract (`policy::TreeReader`, `scan_scope::ScanScope`, ...) | `native/core/src/part.rs:12` | add the items to `contract`'s public list, or change the code |
| 17 | eval -> contract (`window_patterns::WindowPattern`, `ReviewedSite`) | `native/eval/src/window_approval.rs:77` | same |
| 5 | eval -> model (`Authority`) | `native/eval/src/scope_order.rs:401` | same |
| 5 | report -> contract (`FixedRuntimeLoadRule`) | `native/report/src/ruling.rs:17` | same |
| 4 | core -> eval (`HygieneRows`, `Owners`) | `native/core/src/hygiene.rs:92` | same |
| 1 | rust -> facts (`inventory_written`) | `native/rust/src/type_reach.rs:18` | same |
| 1 | report -> facts (`DirectCall`) | `native/report/src/explorer.rs:14` | same |
| 1 | collect -> facts (`inventory_written`) | `native/collect/src/rustc_facts_analysis_cache.rs:8` | same |

## Other findings

| Rule | Count | Tasks |
|---|---|---|
| NATIVE-FILE-SIZE | 6 files | `report/src/violation_detail.rs`, `facts/src/nested.rs`, `report/src/verification.rs`, `core/src/engine_tests.rs`, `python/src/survey/hazards_walk.rs`, `model/src/graph/written.rs`: split at the responsibility seam of each file |
| SHELL-FILE-SIZE | 8 test files | `tests/test_proposals_operation.py`, `test_cli_core_only_boundary.py`, `test_cli_text_output.py`, `test_cli_native_python_imports.py`, `test_explorer_map.py`, `test_cli_native_rust_type_reach.py`, `test_explorer_target.py`, `test_init_discovery.py`: split by the groups of tests |
| NATIVE-NO-MODULE-CYCLES | 12 cycles | collect (9 modules: dart, entry_points, file_sizes, producer, python, repository, run, rustc_facts_preparation); eval `interface_written` <-> `provider_door`; eval `requires` <-> `requires_written`; model `graph` <-> `graph::profiles` <-> `pair_gaps`; model (component_cycles, model, tree, uml_facts); core `scan` <-> `scan::parts_part`; core `dual_run` <-> `dual_run::join`; contract (canonical, catalog, construct ...); facts `data` (constructs, sites, symbols); python `survey::uses` (own_state, proof); python `hazards_split` <-> `outside`; studio `workspace` (architecture-tree, contracts, workspace-state). Break each at its weakest import: move the shared type to a lower module |
| SHELL-ONLY-* | 2 | `archkeel.cli.core_explorer_identity` imports `tomllib`; `archkeel.cli.core_contract` imports `argparse`: move the use to the owning module or decide the allowed set |
| WINDOWS-ACCEPTED | 444 windows | 403 TypeScript "unbounded runtime operation" (Studio), 28 Python `escaped_write`, 9 Rust callback handovers, 4 other. No blanket approval: each is a door by a code change, or a named approval by a person other than the author |
| Unresolved evidence | 393 written sites, 2661 collector gaps | rules that read them stay UNKNOWN with the cause named |
| NATIVE-INTERFACE-BOUNDARY | not ported | see `dropped-self-contract-rules.md` |
