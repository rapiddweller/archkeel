### per crate (level 2)

| Crate | A authorized `public` entries | B public symbols (rustdoc) | C used by other crates in production | D used only in tests | E unused but needed through other types | F redundant export candidates | Cargo edges out / in |
|---|---|---|---|---|---|---|---|
| `build-support` | 2 | 2 | 2 | 0 | 0 | 0 | 0 / 1 |
| `collect` | 15 | 16 | 15 | 1 | 0 | 0 | 8 / 1 |
| `contract` | 108 | 115 | 89 | 4 | 16 | 6 | 0 / 4 |
| `core` | 71 | 0 (binary) | 0 | 0 | 0 | 0 | 8 / 0 |
| `dart-collector` | 59 | 5 | 4 | 0 | 0 | 1 | 5 / 1 |
| `dart-grammar` | 1 | 1 | 1 | 0 | 0 | 0 | 0 / 1 |
| `eval` | 133 | 45 | 37 | 1 | 6 | 1 | 3 / 2 |
| `facts` | 211 | 229 | 195 | 2 | 31 | 1 | 0 / 11 |
| `model` | 204 | 87 | 84 | 0 | 3 | 0 | 3 / 3 |
| `pytext` | 3 | 3 | 3 | 0 | 0 | 0 | 0 / 4 |
| `python-collector` | 77 | 8 | 7 | 0 | 0 | 1 | 4 / 1 |
| `report` | 56 | 21 | 19 | 0 | 1 | 1 | 4 / 1 |
| `rust-collector` | 128 | 9 | 5 | 1 | 0 | 3 | 3 / 1 |
| `snapshot` | 17 | 19 | 17 | 0 | 2 | 0 | 0 / 5 |
| `store` | 8 | 9 | 7 | 2 | 0 | 0 | 1 / 3 |
| `typescript-collector` | 101 | 4 | 3 | 1 | 0 | 0 | 4 / 1 |
| `wire` | 13 | 12 | 7 | 2 | 3 | 0 | 1 / 4 |
| **total** | **1207** | **585** | **495** | **14** | **62** | **14** | **44** |

### redundant export candidates and test-only exports (with file:line)

| Crate | Candidate | Defined at | Kind |
|---|---|---|---|
| `collect` | `check` | `native/collect/src/producer.rs:128` | used only in tests |
| `contract` | `declared_budgets` | `native/contract/src/policy/scope.rs:49` | redundant candidate |
| `contract` | `canonical_bytes` | `native/contract/src/canonical.rs:21` | redundant candidate |
| `contract` | `declared_premises` | `native/contract/src/document.rs:103` | redundant candidate |
| `contract` | `NodeField` | `native/contract/src/node.rs:140` | redundant candidate |
| `contract` | `parse_node` | `native/contract/src/node_parse.rs:22` | redundant candidate |
| `contract` | `serialize_node` | `native/contract/src/node_write.rs:16` | redundant candidate |
| `contract` | `NodeObject` | `native/contract/src/node.rs:114` | used only in tests |
| `contract` | `assemble_tree` | `native/contract/src/policy/tree.rs:132` | used only in tests |
| `contract` | `ProjectionStatus` | `native/contract/src/node.rs:125` | used only in tests |
| `contract` | `NODE_FIELDS` | `native/contract/src/node.rs:171` | used only in tests |
| `dart-collector` | `decode` | `native/dart/src/import_survey/reply.rs:39` | redundant candidate |
| `eval` | `evaluate_tree` | `native/eval/src/lib.rs:251` | redundant candidate |
| `eval` | `evaluate` | `native/eval/src/lib.rs:162` | used only in tests |
| `facts` | `SavedFacts` | `native/facts/src/envelope.rs:62` | redundant candidate |
| `facts` | `UnknownDirty` | `native/facts/src/envelope/source.rs:88` | used only in tests |
| `facts` | `ConstructCapability` | `native/facts/src/envelope.rs:265` | used only in tests |
| `python-collector` | `compressed_reply` | `native/python/src/lib.rs:69` | redundant candidate |
| `report` | `construct_row` | `native/report/src/construct.rs:11` | redundant candidate |
| `rust-collector` | `Expected` | `native/rust/src/type_reach.rs:28` | redundant candidate |
| `rust-collector` | `Announced` | `native/rust/src/type_reach.rs:212` | redundant candidate |
| `rust-collector` | `Facts` | `native/rust/src/type_reach_facts.rs:15` | redundant candidate |
| `rust-collector` | `encoded_reply` | `native/rust/src/lib.rs:73` | used only in tests |
| `store` | `ingest_reply` | `native/store/src/lib.rs:71` | used only in tests |
| `store` | `save_reply` | `native/store/src/lib.rs:93` | used only in tests |
| `typescript-collector` | `reply` | `native/typescript/src/collect.rs:51` | used only in tests |
| `wire` | `decode_rust` | `native/wire/src/request.rs:18` | used only in tests |
| `wire` | `decode` | `native/wire/src/request.rs:13` | used only in tests |

### grants without observed use by the source part (level 3 to 4 aggregate)

cross-crate grants 206; into non-root parts 39; no observed use of the target part 70 (of which 38 use another part of the target crate)

| Source part | Target part | Source is |
|---|---|---|
| `COMP-NATIVE-REPORT-CHECK` | `COMP-NATIVE-MODEL` | internal part (2 files) |
| `COMP-NATIVE-REPORT-CHECK` | `COMP-NATIVE-FACTS` | internal part (2 files) |
| `COMP-NATIVE-REPORT-FRAME` | `COMP-NATIVE-FACTS` | internal part (1 files) |
| `COMP-NATIVE-CORE-CONTRACT` | `COMP-NATIVE-FACTS` | internal part (1 files) |
| `COMP-NATIVE-CORE-DECODE` | `COMP-NATIVE-FACTS` | internal part (1 files) |
| `COMP-NATIVE-CORE-ENGINE` | `COMP-NATIVE-COLLECT` | internal part (6 files) |
| `COMP-NATIVE-DART-DUMP` | `COMP-NATIVE-FACTS` | internal part (1 files) |

(+ 25 grants whose source is a crate-root part, one file `lib.rs` or `main.rs`.)
