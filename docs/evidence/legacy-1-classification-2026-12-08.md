# Legacy removal (WP-A): classification, 2026-12-08

Branch `cutover/legacy-1`. The Integrator copies these tables into the register. Line numbers are on the branch head.

## 1. `node6_projection.rs`: the only translation of v6 into `Component`

The marker-6 documents stay the one source. `project()` is the only code that builds a `Component` from a node.
`grants()` is the only code that builds a `Requirement`. Consumers: `policy/directory_tree.rs` (`parse_node`, `resolve_v6`), then Model and Eval through `ContractTree::comparison()`.
`node6_semantic.rs` reads `held()` and `LIFECYCLE_CAPABILITY` from the same file.

| Item | File:line | Class | Action | Done |
|---|---|---|---|---|
| `Component.id`, `label` from `p.id` | `node6_projection.rs:252-253` | meaning-preserving; the two fields hold one string | keep; merging `id` and `label` changes every reader | - |
| `responsibilities`, `forbidden_responsibilities`, `decided_by`, `layer`, `lifecycle` | `:255-270` | meaning-preserving (1:1) | keep | - |
| `public`, `planned` | `:263-264` | meaning-preserving: bindings of operations, types, constants and module ports | keep | - |
| `scan` | `:272` | meaning-preserving (root node only) | keep | - |
| `path` | `:271`, then `Component::in_directory` | meaning-preserving: set by the tree walk | keep | - |
| `exact_modules` | `:254` empty; `Component::claiming` fills it from the directory | derived, live (`model/src/ownership.rs:108`) | keep | - |
| `packages` | was `:254` | placeholder: no v6 node writes it | DELETED with 17 readers in contract, model, eval, report, the topology frame row and the guide | `2427a111e` |
| `provenance` | `:261` always empty | placeholder: v6 components have no provenance | OPEN: readers are `contract/src/graph.rs:127,169`, `eval/src/direction.rs:295` (violation row) and `report/src/topology_projection.rs:148` (frame row). Delete changes the violation and frame schemas: needs a Lead go | - |
| `requires: None` then `grants()` | `:262`, `:340` | meaning-preserving; a grant that reaches no binding is dropped | keep | - |
| SM3 resolution of `through` | `node6_semantic.rs:324` and `node6_projection.rs:304` | duplicate: `check()` runs first, so the "no such operation" branch in `grant_selectors` cannot fire; only the SM14 "no explicit binding" case is new | OPEN: remove the unreachable branch; small, not done | - |
| `FIELDS` table `Held("S4 layout"/"S6 lifecycle"/"S8 ...")` | `:43-132` | capability limit (evidence hold) | KEEP. Not removed to get a PASS. The S8 hold is owned by `iface-1` | - |
| M0 and slice S7 words, `provisional`, `bridge` names | file header, error text, test names | retired naming | DELETED, renamed `node6_projection`, `project`, `NodeRead` | `12752a382` |
| `ContractVersion`, `Feature`, `KIND_GATES`, `FIELD_GATES`, `Contract.version`, `Contract.schema`, `schema_version` in the canonical bytes | `version.rs` and 10 readers | retired semantics | DELETED (-685 lines) | `9d8f62ef8` |
| `NODE_SCHEMA` (marker 5), `NODE_FIELDS`, optional `documents` | `node.rs`, `policy/tree.rs` | retired semantics | DELETED | `635b90504` |
| `flat_contract()`, `as_contract()` | `policy/tree.rs` | duplicate of `comparison()` | DELETED; callers read `comparison()` | `66029d789`, merge `dd29119d0` |
| `usable_of_tree()` (was `directory_usable`) | `core/src/contract.rs:156,190` | live: builds `Usable` (uml, holds, node files, walk); not a mount remnant | KEEP | - |
| `is_flat()` | `core/src/contract.rs:178`, `scan_contracts.rs:104` | by-name refusal only | KEEP | - |

## 2. Reach classification

| Item | Consumer | AD | Class |
|---|---|---|---|
| `declarations.trojan_horse_reach` (`trojan_horse`/`name`, `loads`, `changes`, `scope`, `line`, `statement`, `covers`, `user_code`) | `contract/src/trojan_horse_reach.rs`, `model/src/door_reach.rs`, `eval/src/premises.rs:83-171` | AD-664, AD-1052, AD-1054, AD-1620, AD-2451 ("A reach declaration without approval fields remains a reach declaration") | LIVE: KEEP |
| Approval fields on a reach record (`authored_by`, `decided_by`, `approved_by`, `premise_id`, `path`, `entry_digest`) | `trojan_horse_reach.rs:121-133` refuses them | AD-2451 | RETIRED: refusal by name KEEP; message no longer says "upgrade to schema 3.25" (`b9397a136` area) |
| `door_reach`, `door` | `contract/src/removed.rs:33-34` refuses | AD-1054 (alias), AD-3426 (removed in 5.0) | RETIRED: refusal by name KEEP |
| `rust_type_reach` premise and `[scan]` key | `removed.rs:52`, `collect/src/config.rs:37` refuse | AD-2594, AD-3426 | RETIRED: refusal by name KEEP |
| `loads_from` | `trojan_horse_reach.rs:102,170,216` refuses | AD-906 added it; no AD found that retires it | OPEN: code says "retired"; decision not found. Refusal KEEP |
| `count` on a reach record | grammar parses it (`trojan_horse_reach.rs:253`); Eval refuses every record that has it (`eval/src/premises.rs:126`, `TrojanHorseProblem::LegacyCount`) | AD-2639 (count must be one for approvals) does not retire it for reach records | OPEN, REPORTED TO LEAD: the v6 grammar defines a field that Eval always refuses. Grammar not changed |
| `facts::type_reach` module, `ReachEvidence` | compiler evidence of declared sites | AD-2594 keeps written inventory | LIVE: KEEP (name is old, content is live) |

## 3. Legacy fixtures

| Fixture | Reader (git grep) | Class | Note |
|---|---|---|---|
| `tests/corpus/cases.json` (243 cases, 226 with a flat `architecture-contract.json`) | `tests/corpus_support.py` only; `corpus_cases()` is read by `test_cli_native_core_scan_rust.py` (fails today: the request has no `mode`); `case()` is read by `core_support.case_root` with one id (`HONEST`, a marker-6 case) | MIGRATE or DELETE by case; 242 cases have no reader by id. The guarantee "Rust facts are byte-equal through both store doors" belongs to `ci-rust-1` (the test is broken before this work) | Needs a converter from flat to marker-6 for the 226 cases; not done |
| `tests/boundary_types_sources.py` | `test_cli_boundary_stdlib_decorators.py:23` | `boundary_types` is a removed rule kind (AD-2260 r.13) | DELETE with its reader after the guarantee check; `ci-rust-1` list |
| `tests/selfcheck_fixtures/base.json` | `tests/self_check_support.py:23` | flat base for the retired base-comparison fixtures | not decided |
| `native/store/testdata/canonical-{frame,parts,expected}.json` (49 KB) | none: `git grep` of the three names and of `testdata` in `native/store`, `tests`, `Makefile`, `.github` finds no reader | DELETE | deleted in this step |

Rejection fixtures by name (KEEP): `tests/test_cli_retired_formats.py` (new), `native/contract/src/node6_tests.rs`, `native/core/src/contract_operation_tests.rs`, `native/collect/src/config_tests.rs`.

## 4. Rulings of 2026-12-08 (afternoon)

- `count` and `loads_from` on a reach record: always refused by name today; the grammar stays. Post-release grammar cleanup, no AD retires them.
- `Component.provenance`: no consumer read a non-empty value (`git grep` in `native`, `src`, `studio/src`). Deleted with the layer-violation copy and the topology row field; both schemas regenerated once.
- The unreachable SM3 branch in the grant resolver is deleted.
- `tests/test_cli_boundary_stdlib_decorators.py`, `tests/boundary_types_sources.py` and `tests/boundary_types_plants.py` are deleted: only the retired `boundary_types` rule kind (AD-2260 rule 13) read them. The refusal by name keeps its tests in `tests/test_cli_v6_removed_rule_kinds.py`.
- `tests/selfcheck_fixtures/base.json` was an alias of `frame2.json` in `real()`: deleted; `test_self_check_gate.py` reads `frame2.json`.
- The grammar may change once more: `signature_conformity` (if the owner authorizes it) brings its own patch from `iface-1`.
