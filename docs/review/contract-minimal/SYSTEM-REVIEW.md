# SYSTEM-REVIEW: the Rust core from the outside in (Eval as the reference case)

REVIEW ONLY. Review artifact, not for merge. Proposal only: nothing here is implemented. Milestone item 3, issue #2474.
Code facts: integration commit `a2deb2e0b`. Standards: AD-3245 (build or reuse), AD-3247 (interface architecture).
Status words in every table: **implemented** (in product code today), **verified** (checked by a command I ran, named), **proposed** (design only), **blocked** (needs a production change or an owner decision that I may not make).

## 0. Why the owner sees 353 dependencies and 1,207 public names

The Studio counts add up four different levels. The two numbers are **aggregates** (verified):

| Number | What it sums | Split by level | Command |
|---|---|---|---|
| 1,207 `public` names | all `public` lists of the 75 native components | **297** crate-root names (`native.archkeel_x:Name`, level 2) + **910** names in the form `native.archkeel_x.module:Name` (module publications of internal parts, level 4; for a public module they are also level 2) | `system_inventory.py`: `flat_public_entries_root_form`, `flat_public_entries_total` |
| 353 `requires` entries | all grants of the 75 native components | **206** between crates (levels 2 and 3), **147** between parts of one crate (level 4). The 206 collapse to **48 crate pairs**: 44 normal Cargo dependencies and 4 build dependencies. | same: `cross_crate_grants`; `cargo metadata` |
| 75 native components | the system view draws them as one level | **17** crate roots (level 2) + **58** internal parts (level 4) | same: `crate_root_parts`, `internal_parts` |

FACT: of the 1,207 names only **585** are public symbols of a crate (rustdoc), only **495** of those are used by another crate in production. The rest of this file counts each level apart.

## 1. How every count was made (reproducible)

| Count | Tool and command | Output |
|---|---|---|
| public symbols per crate | `cd native && CARGO_TARGET_DIR=<scratch> RUSTC_BOOTSTRAP=1 RUSTDOCFLAGS="-Z unstable-options --output-format json" cargo rustdoc --offline -p archkeel-<crate> --lib` for the 16 library crates (9 s each, pinned toolchain 1.97.0, no repository file written). A symbol is a function, struct, enum, union, trait, type alias, constant, static or macro reachable from the crate root through public modules and `pub use`. | `<scratch>/doc/*.json` |
| authorized interfaces | the `public` lists of `native/architecture-contract.json` | `evidence/system-inventory.json` |
| observed usage | every `archkeel_<crate>::` path in the **production** code of the other crates (`use` trees flattened; `#[cfg(test)]`, `#[cfg(any(test, feature = "harness"))]` and test files split off). Text analysis, not a compiler fact. | same |
| type closure | rustdoc type graph: ids in signatures, fields, variants and inherent methods of every used symbol | same |
| dependencies | `cargo metadata --offline --no-deps --format-version 1` | same |
| grants without use | flat `requires` between crates; the files of the source part (from the `mod` and `#[path]` walk, `flatmap2.json`) against the defining file of each referenced symbol | same |
| all of it | `python3 evidence/scripts/system_inventory.py <repo> <scratch dir> > evidence/system-inventory.json`; tables: `python3 evidence/scripts/system_tables.py evidence/system-inventory.json` | |

Three things are kept apart in every row of level 2: **authorized** (the flat `public` entries), **public symbols** (rustdoc) and **observed usage** (other crates, production).

## 2. Level 1: system parts and the contracts between them

Source: `docs/architecture/architecture-system.json` (verified).

| Part | Language | Tracked files | Declared contract with another part |
|---|---|---|---|
| shell | Python (`src/archkeel`) | 67 | `core-frame-protocol` (shell to core, schema `schema/archkeel-core-frame-2.schema.json`) |
| core | Rust (`native`) | 971 | same |
| studio | TypeScript (`studio/src`) | 66 | **none** |
| report-explorer | TypeScript (`native/report/assets`) | 36 | **none** |

**1 declared interface for 4 parts.** Channels that exist in code and are not declared (FACT, grep; counts NOT VERIFIED exact):
1. Studio to shell: HTTP API `/api/v1/...` (`studio/src/studio-api.ts`; served by `src/archkeel/cli/core_explorer_http.py`).
2. MCP clients to shell: `archkeel-mcp` (`src/archkeel/explorer_mcp.py`, 4 tool registrations).
3. Core to report-explorer: the Rust `report` crate builds the page; the browser code is **inside** `native/report/assets`, so the part `report-explorer` is nested in the component `report` of part `core` (levels overlap).

```mermaid
flowchart LR
  shell["shell (Python)"] -- "core-frame-protocol (declared)" --> core["core (Rust)"]
  studio["studio (TypeScript)"] -. "HTTP /api/v1 (not declared)" .-> shell
  mcp["MCP clients"] -. "archkeel-mcp tools (not declared)" .-> shell
  core -. "report page with the Explorer (not declared; nested in core)" .-> explorer["report-explorer (TypeScript)"]
```

Proposed (level 1 only) [proposed, blocked: the system document is a contract file]: declare the three dotted channels as interfaces of `architecture-system.json` and state that `report-explorer` ships inside `core`. Nothing else at this level. It does not touch any component.

## 3. Level 2: components and their public interfaces

Components at this level are the 17 crates (`native/<crate>`, one `Cargo.toml` each). The 58 internal parts are level 4.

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

Reading the table (all from the commands in section 1; **A** is an aggregate over the parts of the crate):
- **A vs B:** 1,207 authorized entries against 585 public symbols. A is larger because it includes internal-part publications (section 0). `core` has 71 authorized entries and **no library target**: its public API is empty, so the 71 names are internal to a binary (verified: rustdoc has no `lib`).
- **C:** 495 of 585 symbols (85 %) are used by another crate in production.
- **D (14 symbols, used only in tests)** and **F (14 redundant candidates)**: below. **E (62)** are public types that no other crate names but that a used signature or field exposes: they are **needed**, not redundant.
- Functions are 128 of the 585 symbols (22 %); 257 structs, 165 enums, 18 constants, 10 type aliases, 6 traits, 1 macro.

### 3.1 Redundant public exports (candidates, with file:line)

| Crate | Candidate | Defined at | Kind |
|---|---|---|---|
| `collect` | `check` | `native/collect/src/producer.rs:128` | used only in tests |
| `contract` | `declared_budgets` | `native/contract/src/policy/scope.rs:49` | redundant candidate |
| `contract` | `canonical_bytes` | `native/contract/src/canonical.rs:21` | redundant candidate |
| `contract` | `declared_premises` | `native/contract/src/document.rs:103` | redundant candidate |
| `contract` | `NodeField` | `native/contract/src/node.rs:140` | redundant candidate |
| `contract` | `parse_node` | `native/contract/src/node_parse.rs:22` | redundant candidate |
| `contract` | `serialize_node` | `native/contract/src/node_write.rs:16` | redundant candidate |
| `contract` | `ProjectionStatus` | `native/contract/src/node.rs:125` | used only in tests |
| `contract` | `assemble_tree` | `native/contract/src/policy/tree.rs:132` | used only in tests |
| `contract` | `NodeObject` | `native/contract/src/node.rs:114` | used only in tests |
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
| `store` | `save_reply` | `native/store/src/lib.rs:93` | used only in tests |
| `store` | `ingest_reply` | `native/store/src/lib.rs:71` | used only in tests |
| `typescript-collector` | `reply` | `native/typescript/src/collect.rs:51` | used only in tests |
| `wire` | `decode` | `native/wire/src/request.rs:13` | used only in tests |
| `wire` | `decode_rust` | `native/wire/src/request.rs:18` | used only in tests |

These are candidates, not verdicts. `parse_node`, `serialize_node`, `NODE_FIELDS`, `NodeField`, `NodeObject` and `ProjectionStatus` belong to the directory grammar and its planned writer (AD-3403, AD-3404): no consumer yet **by design**. `check`, `decode`, `reply` and similar are harness or test seams. Status: verified (count), proposed (any change), blocked (owner reviews each).

### 3.2 Redundant permitted dependencies

| Item | Count | Evidence | Status |
|---|---|---|---|
| Cargo dependency with **no use at all** | **1**: `typescript-collector` to `pytext` | `native/typescript/Cargo.toml:17`; no `archkeel_pytext` in `native/typescript`; the flat part `…typescript_collector.pytext` is the local module `native/typescript/src/pytext.rs`. The other 43 normal edges have at least one production symbol. | verified; matches the open assignment "remove the unused pytext dependency" |
| Dev and build edges | 3 dev, 4 build | dev: used only in tests (expected); build: `build-support` is used by the collectors' `build.rs` | verified |
| Grants into **non-root parts of another crate** | **39** of 206 | 6 crate pairs: `eval`→`model` 14, `core`→`model` 10, `report`→`model` 7, `report`→`eval` 4, `core`→`report` 3, `core`→`eval` 1 | verified |
| …of which the **use goes into an internal module** | **0** found | A private module cannot be named from another crate. The 39 grants arise because a grant follows the module that **defines** a re-exported name (example: `native/report/src/ruling.rs:471` writes `Conformity::Fail` through the crate root `archkeel_eval`, but `Conformity` is defined in `eval-decide`). They are an artifact of the flat form, not a use of internals. | verified |
| Uses through a **public module path** | **677** path occurrences in 25 crate pairs (600 into `facts`, 658 into `facts`, `snapshot` and `wire`; 19 into `contract` and `model`) | e.g. `native/report/src/topology_projection.rs:13` `tree::ComponentRelationship` (model), `native/eval/src/interface_lifecycle.rs:28` `policy::InsideMount` (contract), `native/report/src/ruling_rows.rs:9` `fixed_runtime_load::FixedRuntimeLoadRule` (contract). These crates publish the modules. For `facts`, AD-1840 gives one root port that covers its modules; for the others AD-608 names the crate root as the one public path. | verified (count of occurrences, an aggregate); open question for the owner |
| Grants with **no observed use** by the source part | **32** of 206 (a further 38 use another part of the target crate: route grants) | 25 have a crate-root file (`lib.rs`) as source; 7 have an internal source part (table below) | verified (text analysis) |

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

Check of the 7 by hand: `core-engine`→`collect`: the only references are `native/core/src/engine.rs:173` and `:258`, both inside `#[cfg(any(test, feature = "harness"))]` (`engine.rs:168,255`): used in the harness build, **not in the release binary**. For `report-check`, `core-decode`, `core-contract`, `dart-dump` and `report-frame` the files of the part hold no reference to the target crate. NOT VERIFIED: macro or glob use that text analysis cannot see. **Do not delete these for a count alone.**

### 3.3 Redundant component boundaries

| Test | Result | Status |
|---|---|---|
| Two crates with identical dependents | 2 groups: the 4 collectors (dependent: `collect`) and `build-support` + `collect` + `report` (dependent: `core`) | verified |
| Same responsibility? | No. The 4 collectors read 4 different languages. `build-support` hashes the binary, `collect` runs collectors, `report` renders a ruling. | verified by reading the flat responsibilities |
| Verdict | **0 crate boundaries are redundant.** A shared consumer set is no shared responsibility. Nothing is merged for a count. | proposed |

### 3.4 Level 2 diagrams (crates and their 44 normal Cargo edges)

Actual [implemented, verified]:

```mermaid
flowchart BT
  subgraph L_foundation["foundation"]
    facts["facts"]
    build_support["build-support"]
    pytext["pytext"]
    dart_grammar["dart-grammar"]
  end
  subgraph L_transport["transport"]
    snapshot["snapshot"]
    wire["wire"]
    store["store"]
  end
  subgraph L_collector_entry["collector-entry"]
    dart_coll["dart-coll"]
    typescript_coll["typescript-coll"]
    rust_coll["rust-coll"]
    python_coll["python-coll"]
  end
  subgraph L_collection["collection"]
    collect["collect"]
  end
  subgraph L_contract["contract"]
    contract["contract"]
  end
  subgraph L_model["model"]
    model["model"]
  end
  subgraph L_evaluation["evaluation"]
    eval["eval"]
  end
  subgraph L_report["report"]
    report["report"]
  end
  subgraph L_core["core"]
    core["core"]
  end
  collect --> dart_coll
  collect --> facts
  collect --> pytext
  collect --> python_coll
  collect --> rust_coll
  collect --> snapshot
  collect --> store
  collect --> typescript_coll
  core --> build_support
  core --> collect
  core --> contract
  core --> eval
  core --> facts
  core --> model
  core --> report
  core --> store
  dart_coll --> dart_grammar
  dart_coll --> facts
  dart_coll --> pytext
  dart_coll --> snapshot
  dart_coll --> wire
  eval --> contract
  eval --> facts
  eval --> model
  model --> contract
  model --> facts
  model --> store
  python_coll --> facts
  python_coll --> pytext
  python_coll --> snapshot
  python_coll --> wire
  report --> contract
  report --> eval
  report --> facts
  report --> model
  rust_coll --> facts
  rust_coll --> snapshot
  rust_coll --> wire
  store --> facts
  typescript_coll --> facts
  typescript_coll --> pytext
  typescript_coll --> snapshot
  typescript_coll --> wire
  wire --> facts
```

Proposed [proposed]: the same graph without `typescript-collector` → `pytext`.

```mermaid
flowchart BT
  subgraph L_foundation["foundation"]
    facts["facts"]
    build_support["build-support"]
    pytext["pytext"]
    dart_grammar["dart-grammar"]
  end
  subgraph L_transport["transport"]
    snapshot["snapshot"]
    wire["wire"]
    store["store"]
  end
  subgraph L_collector_entry["collector-entry"]
    dart_coll["dart-coll"]
    typescript_coll["typescript-coll"]
    rust_coll["rust-coll"]
    python_coll["python-coll"]
  end
  subgraph L_collection["collection"]
    collect["collect"]
  end
  subgraph L_contract["contract"]
    contract["contract"]
  end
  subgraph L_model["model"]
    model["model"]
  end
  subgraph L_evaluation["evaluation"]
    eval["eval"]
  end
  subgraph L_report["report"]
    report["report"]
  end
  subgraph L_core["core"]
    core["core"]
  end
  collect --> dart_coll
  collect --> facts
  collect --> pytext
  collect --> python_coll
  collect --> rust_coll
  collect --> snapshot
  collect --> store
  collect --> typescript_coll
  core --> build_support
  core --> collect
  core --> contract
  core --> eval
  core --> facts
  core --> model
  core --> report
  core --> store
  dart_coll --> dart_grammar
  dart_coll --> facts
  dart_coll --> pytext
  dart_coll --> snapshot
  dart_coll --> wire
  eval --> contract
  eval --> facts
  eval --> model
  model --> contract
  model --> facts
  model --> store
  python_coll --> facts
  python_coll --> pytext
  python_coll --> snapshot
  python_coll --> wire
  report --> contract
  report --> eval
  report --> facts
  report --> model
  rust_coll --> facts
  rust_coll --> snapshot
  rust_coll --> wire
  store --> facts
  typescript_coll --> facts
  typescript_coll --> snapshot
  typescript_coll --> wire
  wire --> facts
```

## 4. Level 3: operations and exchanged data types (Eval is the detailed case)

Only the Eval boundary is analysed at this level; the full text is `INTERFACE-INVENTORY.md`. Summary:

| Item | Actual | Proposed | Status |
|---|---|---|---|
| Public operations of Eval | 10 functions (+3 test-only counters) | 6 (`verify`, `decide_system`, `decide_reach`, `contract_hygiene`, `shape`, `rule_window_kinds`) | proposed, blocked |
| Consumers | core: 7 operations in production; report: 1 | core: 5 through two interfaces; report: `rules.shape` only | proposed |
| Exchanged types | 35 Eval types, 11 types of `model`, `contract`, `facts` in the signatures | 35 + `VerifyRequest`; all declared in `types[]` | proposed |
| Not analysed | the **inbound** side: Eval uses **126** symbols of `model` (64), `contract` (48), `facts` (14); `eval`→`model` is the largest edge into `model` (70 production symbols; 18 grants, 14 of them into model internals) | – | open: priority 2 (section 7) |

The operations of the other 16 crates are inventory only: 128 public functions in total, counted per crate by the level 2 command. No proposal.

## 5. Level 4: internal implementation

| Item | Count | Status |
|---|---|---|
| Internal parts (native) | 58 of 75 components | verified |
| Module-form publications (parts to parts, and public modules) | 910 of 1,207 names | verified (aggregate) |
| Grants inside crates | 147 of 353 | verified (aggregate) |
| Groups of parts with identical in-crate consumers | 7 | verified |

The 7 groups are candidates, not merges. Their responsibilities differ: `model-match` (shortest import paths, cycles) and `model-proof` (window observations, premise vocabulary); `report-build` (ruling errors, construct rows) and `report-frame` (the bytes of one engine frame); `py-declare` and `py-unparse`; `ts-resolve` and `ts-script-deps`. The parts carry the in-crate layering checks (`complete_requires`, module-level `no_component_cycles`): these checks stay (AD-3247; the constraint of this assignment).

Eval inside, actual (no proposal changes it):

```mermaid
flowchart TB
  root["eval root (lib.rs): 45 public names"] --> violation["eval-violation (2 files)"]
  root --> rules["eval-rules (22 files)"]
  root --> decide["eval-decide (26 files)"]
  rules --> violation
  decide --> rules
  decide --> violation
```

## 6. Actual and proposed architecture of the Eval boundary, and what the proposal removes

Actual: INTERFACE-INVENTORY.md section 1 (components and sequence). Proposed: INTERFACE-INVENTORY.md section 3. The removal list (each item names consumers and data types):

| # | Removes | Why | Consumers affected | Data types exchanged | Status |
|---|---|---|---|---|---|
| R1 | public `evaluate_tree` | no consumer outside Eval (`eval/src/lib.rs:251`) | none | `ModelTree` in, `Vec<Outcome>` out | proposed, blocked |
| R2 | public `evaluate` (becomes a test API) | tests only (`lib.rs:162`) | core tests, report tests | `Model`, `Option<&Reason>`, `Vec<Outcome>` | proposed, blocked |
| R3 | public `static_serving` | a wrapper of `archkeel_contract::declared_premise_id` (`eval/src/premises.rs:240`) | core `engine.rs:324,329` (calls the contract instead) | `Contract` in, `Option<&str>` out | proposed, blocked |
| R4 | `evaluate_verification` and `decide_run` as two public operations; two duties of core (`hygiene::rule_allowances`, the "no rule decided" gap) | core needs no intermediate rows for itself (INTERFACE-INVENTORY.md section 2) | core `rules.rs`; report tests | `VerifyRequest` (new), `Evaluated`, `RunGap` | proposed, blocked |
| R5 | 5 grants into Eval internals (`report-build` and `report-ruling` to `eval-decide` and `eval-violation`; `core-hygiene` to `eval-decide`) | an artifact of definition-owner grants; the uses are root paths | report, core | `Outcome`, `RunRows`, `Violation` family | proposed |
| R6 | 4 unrestricted report grants to Eval | report needs `rules.shape` only; today it may call anything | report | `Contract`, `Rule`, `Shape` | proposed |
| R7 | Cargo edge `typescript-collector` to `pytext` | no use (section 3.2) | none | none | proposed (open assignment) |
| R8 | candidates F in section 3.1 | no consumer | none | listed | proposed, blocked: owner reviews each |

**What the proposal does not touch:** the 58 internal parts and their checks; the 910 internal publications; the other 16 crates' APIs; the 25 shell, 15 studio and 5 browser components; the FACTS types and any FACTS dependency; the production signature of `decide_system`; the 7 internal grants of section 3.2; the Model-to-Eval inbound side; the cutover from the flat grammar.

## 7. Priority order for the other components (inventory)

Score = redundant export candidates (F) + grants into internal parts + grants without use from an internal source + Cargo edge without use. It is a ranking aid, **an aggregate**, not a verdict.

| Rank | Crate | F | D | grants out | into internals | no use (internal source) | edge without use | score |
|---|---|---|---|---|---|---|---|---|
| 1 | `core` | 0 | 0 | 56 | 14 | 3 | 0 | 17 |
| 2 | `report` | 1 | 0 | 30 | 11 | 3 | 0 | 15 |
| 3 | `eval` | 1 | 1 | 26 | 14 | 0 | 0 | 15 |
| 4 | `contract` | 6 | 4 | 0 | 0 | 0 | 0 | 6 |
| 5 | `rust-collector` | 3 | 1 | 15 | 0 | 0 | 0 | 3 |
| 6 | `dart-collector` | 1 | 0 | 17 | 0 | 1 | 0 | 2 |
| 7 | `typescript-collector` | 0 | 1 | 14 | 0 | 0 | 1 | 1 |
| 8 | `python-collector` | 1 | 0 | 21 | 0 | 0 | 0 | 1 |
| 9 | `facts` | 1 | 2 | 0 | 0 | 0 | 0 | 1 |
| 10 to 17 | `wire`, `store`, `snapshot`, `pytext`, `model`, `dart-grammar`, `collect`, `build-support` | 0 | 0 to 2 | 0 to 17 | 0 | 0 | 0 | 0 |

Order of work (proposed): (1) Eval boundary (this proposal); (2) `eval`→`model` and `report`→`model`: 21 grants into model internals and the 70 symbols that Eval takes from Model: the next typed interface; (3) `contract` exports; (4) collector exports (`rust-collector` type-reach types). `facts` (229 symbols, 195 used) and `model` (87 symbols, 84 used) show few redundant exports; their cost is breadth, not redundancy.

## 8. Filters, aggregates and limits (nothing hidden)

| Filter or aggregate | Effect | Effect on a violation |
|---|---|---|
| Production vs test split by text (`#[cfg(test)]`, harness feature, file names) | a use in test code does not count as use | `core-engine`→`collect` shows only because of it; the file:line is given |
| Usage matched by **symbol name** per crate | two crates cannot clash (the path names the crate); two items of one crate with one name would merge | an unused item could look used if another item has its name; not seen in the 585 |
| rustdoc without feature flags | the 3 `test-rule-count` functions are absent | none: they are test-only |
| 1,207, 353, 75 | aggregates over four levels (section 0) | each is split by level above |
| 495, 14, 62, 14 | disjoint classes of 585, per crate in the table | none hidden: every class has its list or its count per crate |
| `core` has no library | 71 authorized entries, 0 symbols | shown |
| Only Rust, `native/` | shell, Studio, browser contracts not measured | stated, not filtered |
| No existing rule reports the `pytext` edge, the 14 redundant exports or the 7 grants | these are not violations of an existing architecture rule | NOT VERIFIED whether `NATIVE-PUBLIC-HAS-A-USER` should have reported `evaluate_tree` (self-check not run) |

## 9. Owner decisions

1. Approve R1 to R4 and R8 as production changes, or keep the surface (REMAINING-DECISIONS.md item 1).
2. Decide whether a use through a public module path (677 occurrences, 19 of them outside `facts`, `snapshot` and `wire`; for example `tree::ComponentRelationship`) is allowed, or the crate root is the only public path (AD-608).
3. Decide whether the system document declares the 3 channels of level 1.
4. Decide whether the 5 internal-grant artifacts (R5) disappear with crate-level grants or stay until the cutover.
5. Decide the order of section 7.

## 10. Historical findings reconciled with this commit

The full table is in `FINDINGS-RECONCILED.md` (20 findings, 6 fields each). It is input for the lead's register, not a second register. Summary by cause group, each group one work item:

| Group | Cause | Findings | Status now | Level |
|---|---|---|---|---|
| A | Evaluation inputs and decisions cross component lines | D05, D09, D15, D33 | D05 closed; D09, D15 open; D33 partial | 3 (Core to Eval) |
| B | Soundness of rules over shared observations | D06, D07 | D07 closed; D06 partial | 3 |
| C | Ownership and relations calculated twice in Report | D10, D11, R14 | D10 open; D11 partial; R14 measurement needed | 2 and 3 (Model to Report) |
| D | Public interface without a consumer inventory | D21, D32 | D21 partial; D32 closed | 2 |
| E | Contract held twice in memory | D29, R02 | open | 2 and 4 |
| F | Assembly, codec and admission across FACTS, wire, store | D35 to D39 | D35 open; D36 to D39 partial | 2 and 4 |
| G | Shared query reached without a typed query | D52, D54 | D52 partial; D54 open | level 1 channel |

Counts: 3 closed, 9 partial, 6 open, 1 open (R02, same cause as D29), 1 measurement needed. Controls: 5 product scenarios, named Rust tests (all ok), 26 Python tests (`evidence/controls/`). Connection to this file: group A is the sequence of INTERFACE-INVENTORY.md section 2 and removal items R4, R5; group C is the "ownership lookup" that the directory design has to feed (OWNERSHIP.md); group D adds the test-only `save_reply` and `ingest_reply` to the 14 export candidates of section 3.1.
