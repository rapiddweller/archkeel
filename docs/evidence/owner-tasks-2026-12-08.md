# Owner tasks from the self-check (2026-12-08)

Source: `docs/evidence/self-check-findings-2026-12-08.md`. Start now, on your branch; the integrator merges it into `cutover/v6`. You do not push to `cutover/v6`.
Rule for every crossing below: decide by intent. EITHER the item is an intended operation: add it to the public list (`provides`, `types` or `constants`) of the provider node and keep the grant, with a reason that says why a consumer needs it; OR it is unintended: remove the call, or leave the finding and name it in the PR text. No grant from observed use alone. A grant or `provides` entry that says "Carried from the flat contract" is not designed: narrow it as you touch it (ARC-02), and replace the carried text by your reason.

## Branch `cutover/harness-fix-1` (Data: core, report, contract, facts, store, snapshot, wire)
### native-core -> native-contract (37 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/core/src/capability.rs:12` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/core/src/capability.rs:343` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/core/src/capability.rs:351` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/core/src/dual_run.rs:13` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/core/src/scan.rs:21` |
| `native.archkeel_contract.node6_semantic:Hold` | `native/core/src/contract_operation.rs:131` |
| `native.archkeel_contract.node6_semantic:Hold` | `native/core/src/contract_operation.rs:132` |
| `native.archkeel_contract.node6_semantic:Hold` | `native/core/src/contract_operation.rs:133` |
| `native.archkeel_contract.node6_semantic:Hold` | `native/core/src/contract_operation.rs:134` |
| `native.archkeel_contract.node6_semantic:Hold` | `native/core/src/hygiene.rs:109` |
| `native.archkeel_contract.policy.revision:ContractRevision` | `native/core/src/contract.rs:166` |
| `native.archkeel_contract.policy.revision:ContractRevision` | `native/core/src/contract_operation.rs:140` |
| `native.archkeel_contract.policy.revision:ContractRevision` | `native/core/src/contract_operation.rs:142` |
| `native.archkeel_contract.policy.tree_reader:TreeReader` | `native/core/src/part.rs:35` |
| `native.archkeel_contract.policy:NODE_FILE` | `native/core/src/check.rs:98` |
| `native.archkeel_contract.policy:NODE_FILE` | `native/core/src/check.rs:100` |
| `native.archkeel_contract.policy:NODE_FILE` | `native/core/src/contract_operation.rs:9` |
| `native.archkeel_contract.policy:NODE_FILE` | `native/core/src/dual_run.rs:97` |
| `native.archkeel_contract.policy:ReadFailure` | `native/core/src/contract.rs:14` |
| `native.archkeel_contract.policy:ReadFailure` | `native/core/src/contract_operation.rs:9` |
| `native.archkeel_contract.policy:ReadFailure` | `native/core/src/part.rs:12` |
| `native.archkeel_contract.policy:TreeReader` | `native/core/src/contract.rs:15` |
| `native.archkeel_contract.policy:TreeReader` | `native/core/src/contract_operation.rs:9` |
| `native.archkeel_contract.policy:TreeReader` | `native/core/src/part.rs:12` |
| `native.archkeel_contract.policy:assemble_directory_tree` | `native/core/src/contract.rs:15` |
| `native.archkeel_contract.policy:assemble_directory_tree` | `native/core/src/contract_operation.rs:9` |
| `native.archkeel_contract.policy:assemble_directory_tree` | `native/core/src/scan_parts.rs:39` |
| `native.archkeel_contract.premises:DeclaredPremise` | `native/core/src/contract_operation.rs:163` |
| `native.archkeel_contract.premises:DeclaredPremise` | `native/core/src/contract_operation.rs:164` |
| `native.archkeel_contract.scan_scope:ScanScope` | `native/core/src/contract_operation.rs:196` |
| `native.archkeel_contract.scan_scope:ScanScope` | `native/core/src/contract_operation.rs:197` |
| `native.archkeel_contract.scan_scope:ScanScope` | `native/core/src/contract_operation.rs:198` |
| `native.archkeel_contract.scan_scope:ScanScope` | `native/core/src/contract_operation.rs:199` |
| `native.archkeel_contract:Hold` | `native/core/src/contract.rs:16` |
| `native.archkeel_contract:NODE6_SCHEMA` | `native/core/src/contract_operation.rs:121` |
| `native.archkeel_contract:NODE_SCHEMA` | `native/core/src/contract_operation.rs:123` |
| `native.archkeel_contract:rule_components` | `native/core/src/contract_operation.rs:11` |

### native-report -> native-facts (1 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_facts.nested:DirectCall` | `native/report/src/explorer.rs:14` |

### native-core -> native-eval (4 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_eval.hygiene:HygieneRows` | `native/core/src/hygiene.rs:96` |
| `native.archkeel_eval.hygiene:HygieneRows` | `native/core/src/hygiene.rs:99` |
| `native.archkeel_eval:Owners` | `native/core/src/hygiene.rs:90` |
| `native.archkeel_eval:Owners` | `native/core/src/hygiene.rs:92` |

### native-report -> native-contract (5 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/report/src/ruling.rs:17` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/report/src/ruling_rows.rs:9` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/report/src/ruling_rows.rs:134` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/report/src/ruling_rows.rs:166` |
| `native.archkeel_contract.window_patterns:WindowPattern` | `native/report/src/ruling_rows.rs:237` |

## Branch `cutover/compiler-fix-1` (collectors, collect, python, rust, typescript, dart, shared text rules, build-support)
### native-rust -> native-facts (1 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_facts.indirect_calls:inventory_written` | `native/rust/src/type_reach.rs:18` |

### native-eval -> native-model (5 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_model.graph.profiles:Authority` | `native/eval/src/scope_order.rs:401` |
| `native.archkeel_model.graph.profiles:Authority` | `native/eval/src/scope_order.rs:407` |
| `native.archkeel_model:Authority` | `native/eval/src/needed.rs:8` |
| `native.archkeel_model:Authority` | `native/eval/src/scope_order.rs:405` |
| `native.archkeel_model:Authority` | `native/eval/src/scope_order.rs:407` |

### native-collect -> native-facts (1 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_facts.indirect_calls:inventory_written` | `native/collect/src/rustc_facts_analysis_cache.rs:8` |

### native-eval -> native-contract (17 crossings)

| Target item | Site |
|---|---|
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/eval/src/builtin.rs:8` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/eval/src/builtin.rs:63` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/eval/src/builtin.rs:139` |
| `native.archkeel_contract.fixed_runtime_load:FixedRuntimeLoadRule` | `native/eval/src/lib.rs:137` |
| `native.archkeel_contract.window_patterns:OperationWitness` | `native/eval/src/window_approval.rs:9` |
| `native.archkeel_contract.window_patterns:OperationWitness` | `native/eval/src/window_approval.rs:83` |
| `native.archkeel_contract.window_patterns:ReviewedSite` | `native/eval/src/window_approval.rs:81` |
| `native.archkeel_contract.window_patterns:ReviewedSite` | `native/eval/src/window_approval.rs:82` |
| `native.archkeel_contract.window_patterns:ReviewedSite` | `native/eval/src/window_approval.rs:83` |
| `native.archkeel_contract.window_patterns:ReviewedSite` | `native/eval/src/window_approval.rs:117` |
| `native.archkeel_contract.window_patterns:WindowKind` | `native/eval/src/window_approval.rs:9` |
| `native.archkeel_contract.window_patterns:WindowPattern` | `native/eval/src/window_approval.rs:9` |
| `native.archkeel_contract.window_patterns:WindowPattern` | `native/eval/src/window_approval.rs:77` |
| `native.archkeel_contract.window_patterns:WindowPattern` | `native/eval/src/window_approval.rs:80` |
| `native.archkeel_contract.window_patterns:WindowPattern` | `native/eval/src/window_approval.rs:117` |
| `native.archkeel_contract.window_patterns:WindowPattern` | `native/eval/src/window_approval.rs:119` |
| `native.archkeel_contract.window_patterns:WindowPattern` | `native/eval/src/window_approval.rs:128` |

Shell and Studio nodes: the integrator.

## Module cycles (break only where the seam is an existing responsibility boundary, AD-4)

| Cycle | Owner | Seam |
|---|---|---|
| collect: dart, entry_points, file_sizes, producer, python, repository, run, rustc_facts_preparation | compiler | the shared types that `run` and `producer` read go to the lowest module (`repository`); the collector profiles (`dart`, `python`) must not import `run` |
| eval: `interface_written` <-> `provider_door` | harness | the shared crossing types already live in `crossing.rs`; move the two functions each reads from the other into it |
| eval: `requires` <-> `requires_written` | harness | same: `Crossing`/grant helpers to `crossing.rs` |
| model: `graph` <-> `graph::profiles` <-> `pair_gaps`; model `component_cycles`, `model`, `tree`, `uml_facts` | harness | `Authority` and the profile accessors are in `graph/profiles.rs` already: `pair_gaps` reads them through `Graph` only |
| core: `scan` <-> `scan::parts_part`; `dual_run` <-> `dual_run::join` | integrator | the child modules read their parent through `use super::*`: pass the few types they need as named imports from a lower module |
| contract (canonical, catalog, construct ...), facts `data` (constructs, sites, symbols) | harness | name the lowest module of each ring and move the shared type to it |
| python: `survey::uses` (own_state, proof); `hazards_split` <-> `outside` | compiler | `proof` types to a module that `uses` and `own_state` both import |
| studio `workspace`: architecture-tree, contracts, workspace-state | studio | the state type to `workspace-state` only |

## Oversize files (500 lines; split only at an existing responsibility seam)

| File | Owner | Seam |
|---|---|---|
| `native/facts/src/nested.rs` (540) | harness | the nested record types versus their checks |
| `native/model/src/graph/written.rs` (529) | harness | the door inventory versus its publication reader |
| `native/report/src/violation_detail.rs`, `verification.rs` | harness | violation rows versus the rows of one rule kind; the verification builder versus its coverage rows |
| `native/core/src/engine_tests.rs` (571) | integrator | by the engine behaviour each group tests |
| `native/python/src/survey/hazards_walk.rs` (536) | compiler | the walk versus the hazard kinds |
| 8 test files named in the findings | their owners | by the group of tests |

## CON-01/02 and legacy removal: stepped plan with file lists (each step green before the next)

Callers of `flat_contract()` in production (4): `contract/src/contract.rs:96`, `contract/src/policy/tree.rs:84` (`for_part`) and `:93` (the definition), `core/src/part.rs:30`, `core/src/contract.rs:157` (`directory_usable`). Test-only callers (12 files): `contract/src/testing.rs:289`, `model/src/{model_tests,ownership_tests}.rs`, `report/src/{run_tests,construct_replay_tests}.rs`, `eval/src/{hygiene_refs,subjects,limits,directory_tree,receipts,dropped_gaps,construct_replay,eval}_tests.rs`.

| Step | Content | Owner | Files |
|---|---|---|---|
| a | The production callers read the tree through ONE typed projection that keeps the v6 meaning (the `Contract` Model and Eval already read); the test callers use `archkeel_contract::testing::contract_of(tree)` | Data `harness-fix-1` | `contract/src/{contract.rs,testing.rs,policy/tree.rs}`, `core/src/{part.rs,contract.rs}`, the 12 test files above |
| b | Delete `provisional()`, `grants()` (the second reader in `node6_bridge.rs`; `node6_semantic.rs:324` keeps one), `directory_usable()` renamed to its meaning, the marker-5 version machinery and every gate it needs: `contract/src/{version.rs,rules.rs (KIND_GATES, FIELD_GATES, check_rule_features),premises.rs,window_patterns.rs,declarations.rs,read.rs,node.rs,document.rs,catalog.rs,error.rs,lib.rs}`, `core/src/capability.rs` | Data `harness-fix-1` | listed |
| c | Retired Reach: KEEP the required compiler evidence of a declared reach site (the site records of `facts/src/data/trojan_horse.rs`, `model/src/door_reach.rs`, `door_match.rs`); DELETE the retired spellings and mechanisms that no consumer reads. The decision per item needs `git grep` consumer evidence | Compiler `compiler-fix-1` (collectors: `python/src/survey/{hazards_namespace,hazards_trojan_horse,hazards_walk,targets}.rs`, `typescript/src/collection.rs`); Data (`contract/src/{trojan_horse_reach,declarations,removed}.rs`, `eval/src/premises.rs`, `model/src/{premises,door_reach}.rs`) | listed |
| d | Drift Gate: no production code (grep of `native/*/src`, `src`, `tools`, `Makefile`, `.github` finds only `tools/rule_catalog.py` and one test comment): DELETE the words in those two places | Integrator | `tools/rule_catalog.py`, `native/collect/src/work_tests.rs` |
| e | ONE regeneration: grammar, schemas, `docs/rules.md`, frame schemas by the existing writers; the frozen digests change only for the grammar changes of steps a to c; list the grammar changes in the commit text | Integrator | `schema/*`, `native/contract/src/node6_tests.rs` constants |
| f | `make self-check` and the full Python run on the result | Integrator | - |
