# Remaining work before the candidate (2026-12-08)

Head when written: `cutover/v6` at `602c8f3aa`. Effort is counted from the work done so far, in files, tests and hours of one person.
G1 to G3 and the lint rows are fixed on `cutover/v6` in the same batch (listed for the record).

| Blocker | Owner | Affected files / tests | Acceptance evidence | Effort | Depends on |
|---|---|---|---|---|---|
| G1 collection errors (7 modules import deleted/renamed helpers) | Integrator | `test_cli_auto_init`, `test_cli_timings_targets`, `test_cli_python_literal_call`, `test_cli_typescript_import_call`, `test_collector_false_pass_hardening(_rust)`: 6 files | `pytest tests --collect-only -q` has 0 errors | done, 1 h | - |
| G2 lint and typecheck | Integrator | 6 E501 lines, `tools/self_scan_cache.py`, 4 mypy files | `ruff check`/`ruff format --check`/`mypy` clean | done, 0.5 h | - |
| G3 frozen grammar + `docs/rules.md` regeneration | Integrator | `schema/archkeel-contract-6.schema.json`, `contract/src/node6_tests.rs` | `node6_tests` green; `rule_catalog.py` exit 0 | done, once | merges of owners |
| G3 `python_direct_call_tests.rs:110` | Compiler/Studio (F-architecture moved to `shop/`) | 1 test; config fixed, then `full_scope` false by gap `escaped_write` of the moved fixture | test green | 1-2 h | fixture content decision |
| G3 `published_windows_keep_the_model_assignment_and_rejected_approval` | Compiler | 1 test (`core/src/scan_explorer_tests.rs:93`) | test green, or its guarantee moved with the reason | 1 h | writer anchors |
| G4 `make self-check` on the v6 tree | Integrator | root, `native` nodes; all `native/*/.archkeel.json` grants | gate reads a verdict; findings listed with file:line and the decision per crossing | 8970 violations now: REQUIRES 8510, window approvals 437, file size 14, module cycles 24; 1-2 days for the decisions | owners of each crate |
| G4 grants/provides: Data crates (core, report, contract, facts, store) | Data | 5 nodes | intended operation -> grant; unintended -> finding in the PR text | 5 nodes, 4-6 h | G4 run |
| G4 grants/provides: collectors, wire, snapshot, collect, pytext, dart-grammar, build-support | Compiler | 12 nodes | same | 6-8 h | G4 run |
| G4 shell and Studio nodes: intentional operations, permitted dependencies, ledger of dropped shell layer/interface rules | Studio + Integrator | `src/archkeel/.archkeel.json`, `studio/**/.archkeel.json`, `docs/evidence/dropped-self-contract-rules.md` | every old shell layer/interface rule named RETIRED, REPLACED or OPEN | 3-4 h | - |
| G4 file size: 14 files over 500 lines | owners of the files | `facts/src/nested.rs`, `core/src/engine_tests.rs`, `model/src/graph/written.rs`, `python/src/survey/hazards_walk.rs`, `report/src/violation_detail.rs`, `report/src/verification.rs` and 8 more | rule `NATIVE-FILE-SIZE` PASS | 14 files, 4-6 h | - |
| G4 module cycles: 24 found by `NATIVE-NO-MODULE-CYCLES` | owners of the crates | 24 cycles, 11 in `native` modules | rule PASS | 1-2 days | - |
| G4 unresolved evidence: 393 written sites, 2661 collector gaps (serde/derive 1000+, Studio 800) | Compiler | collectors | rules wait without a hold that hides them; each cause named | open; not an estimate | - |
| G4 unapproved windows: 437 | owners of the code | 437 sites | a person other than the author decides each approval, or the code becomes a door; no blanket approval | open | - |
| G5 `test_cli_installed_wheel.py` needs `native/hatch_build.py` | Integrator | 1 test file; the file exists in the checkout, the hosted run lacks the copy | test green in a clean copy | 1 h | G1 |
| G6 tests that read retired things (`test_cli_fixture_matrix`, `report_topology`) | Studio | fixture matrix: `F-architecture`, `F-architecture-tests`, `M-review-workflow` give UNKNOWN | expected verdict changes only with a named reason in the matrix, or a collector fix | 3 rows, 3-4 h | door/window decisions |
| Lint `F811` in `tests/test_cli_native_core_scan_rust.py` | Studio | 1 file | ruff clean (not reproduced on the head; recheck on the candidate) | 0.2 h | - |
| Full Python run | Integrator | whole suite; failures listed after the run | one full run, failures grouped by cause | running | G1 |
| `interface_boundary` TypeScript/Rust crossing into a provider without `provides` | Integrator | Python done with tests; TypeScript held by its gap; Rust not tested | real-core test per language | 2 h | - |
| Hosted gate: Node 22, esbuild, AJV | Studio + CI | `ci-pr-static`, `native-test-compiler` | green run on the candidate SHA | one run | candidate |
