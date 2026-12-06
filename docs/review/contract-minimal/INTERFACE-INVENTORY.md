# INTERFACE-INVENTORY: Core to Eval, current and target

REVIEW ONLY. Review artifact, not for merge.
Provider: crate `archkeel-eval` (`native/eval`). Consumers: crates `archkeel-core` (`native/core`) and `archkeel-report` (`native/report`).
Facts are for integration commit `a2deb2e0b`. `native/eval/**`, `native/core/**` and `native/report/**` were not read on `release/5.0` (NOT VERIFIED there).
Labels: **[today]** exists today. **[approved]** approved extension, not built. **[proposal]** my proposal. FACT / HYPOTHESIS / NOT VERIFIED as before.
Tools (deterministic, no build): `cargo metadata --offline --no-deps`; text of `native/eval/src/lib.rs`; every `archkeel_eval::` reference in the other crates, split into production and test code by `#[cfg(test)]` spans and file names (`evidence/scripts/interface_inventory.py`, output `evidence/interface-inventory.json`).

## 1. Current architecture [today]

```text
 archkeel-core ──normal──► archkeel-eval ──► archkeel-model, archkeel-contract, archkeel-facts
 archkeel-core ──dev─────►        ▲
 archkeel-report ─normal──────────┘
```

| Item | Count | Source |
|---|---|---|
| Crates that depend on `archkeel-eval` | 2 (`core`: normal and dev; `report`: normal) | `cargo metadata` |
| Root public items of `archkeel-eval` | 48 = 35 types + 13 functions (3 of them behind feature `test-rule-count`) | `eval/src/lib.rs:140-290` |
| `public` list of the flat component `COMP-NATIVE-EVAL` | 45 = 35 types + 10 functions. It equals the 45 root items without the 3 feature-gated ones (difference: 0). | `native/architecture-contract.json` |
| Flat grants that name Eval | **14**: 9 to `eval` (`core`, `core-engine`, `core-hygiene`, `core-frame`, `report`, `-payload`, `-check`, `-build`, `-ruling`) and **5 to Eval internals** (`report-build` and `report-ruling` to `eval-decide` and `eval-violation`; `core-hygiene` to `eval-decide`) | same, `requires` |
| Grants that use `through` | 2 of 14: `report-payload` (`Conformity`), `core-hygiene` (`contract_hygiene`, `RunRows`). One port uses a deep path (`native.archkeel_eval.decide:Outcome`), which AD-608 does not accept as a public path. | same |

### 1.1 Functions: authorized, used, redundant

"Used" = a reference in production code of another crate (test code counted apart).

| Function | Core | Report | Verdict |
|---|---|---|---|
| `evaluate_verification` | production (`core/src/rules.rs:81`) | test | needed |
| `decide_run` | production (`rules.rs:109`) | test | needed |
| `decide_system` | production (`system.rs:58`) | – | needed |
| `decide_reach` | production (`engine.rs:297`) | – | needed |
| `static_serving` | production (`engine.rs:324,329`) | test | needed |
| `contract_hygiene` | production (`hygiene.rs`) | – | needed |
| `rule_window_kinds` | production | – | needed |
| `shape` | – | production | needed |
| `evaluate` | **tests only** (core, report) | tests only | public for tests: **redundant as production interface** |
| `evaluate_tree` | **no reference outside Eval** | – | **redundant** (FACT by grep of `native/{core,report}`, `src`, `tests`) |
| `rule_execution_count`, `rule_execution_counts`, `construct_assessment_count` | core tests | – | feature `test-rule-count`: not in release, not in the flat `public` list |

Result: **8 of 10** public functions have a production consumer. 2 are redundant by consumers (`evaluate`, `evaluate_tree`).
NOT VERIFIED: why the existing rule `NATIVE-PUBLIC-HAS-A-USER` (AD-670, "a public function … that no other component uses") does not report `evaluate_tree`. I did not run the self-check. The rule keeps its own exclusions; this stays a question for the owner of the rule.

### 1.2 Types: what the 64 percent need

The four flat contracts publish 1,398 names: 811 types, 507 functions, 46 constants, 34 whole modules. 891 (64 %) are not operations.

| Class | Count | Evidence of need | What the contract must say | Verdict |
|---|---|---|---|---|
| **Type** | 811 | Eval: 35 root types. 29 are named by production code (27 by `report`, 3 by `core`; `Verdict` by both). 6 are named by no consumer (`ApprovalRejection`, `Direction`, `OversizedFile`, `RunGap`, `ScopeComplete`, `SystemOutcome`) but each is **reachable from a signature or from a field of a returned type** (inventory: `reachable_from_signature`). So 0 of 35 can be removed. | Identity, owner, binding. A structure only where a consumer must read it: an enumeration (`Conformity`: 4 values) or a record. Opaque otherwise. **Not** a flag `exposed`: reach decides. | **derive**. The rule `NATIVE-PUBLIC-HAS-A-USER` defers types ("a type waits for the signature facts of the Rust collector"). Those facts exist now (`TypeShape`). The same reach computation can finish that rule. HYPOTHESIS, not built. |
| **Constant** | 46 (native 35, shell 11); none in Eval | Top holders: `rs-text` 5, `py-module` 5, `facts` 4, `shell-init` 4 | A constant is a value, not an operation. The existing rule already covers "function, constant or static" users (AD-670). | **no new grammar**. Open: does a constant belong in a provided interface? |
| **Whole module** | 34 (Studio 27, browser 5, native 2) | TypeScript components bind by module file | Nothing: in the directory model the folder is the module. A `public` entry for a whole module lists no operation. | **open** (Studio and Explorer are outside this boundary) |

### 1.3 Data exchanged on the boundary [today]

From `native/eval/src/*.rs`. Owner = crate that defines the type. "Shape coverage" = whether the Rust collector can write the type as a `TypeShape` (read from `tools/rustc-facts/src/written_visit.rs:92-110`; NOT run: the compiler facts need the pinned nightly).

| Operation | Parameters | Returns | Owners of the types | Shape coverage |
|---|---|---|---|---|
| `evaluate_verification` | `Result<&ModelTree,&Reason>`, `Option<&Reason>` ×2, `Option<(String,&UmlTarget)>`, `Option<&FixedRuntimeLoadRule>` | `RunRows` | model, contract, eval | 1 tuple part: unsupported |
| `decide_run` | `RunRows`, `Result<&ModelTree,&Reason>`, `bool`, `&BTreeMap<String,Reason>`, `Option<&Reason>` | `Result<Evaluated,Option<RunGap>>` | eval, model | full |
| `decide_system<T>` | `impl IntoIterator<Item=(Option<Conformity>,Option<Result<(),T>>)>` | `SystemOutcome<T>` | eval | `impl Trait` and `T`: unsupported |
| `decide_reach` | `&Contract`, `&Facts`, `&Settings` | `TrojanHorses` | contract, facts, model | full |
| `static_serving` | `&Contract` | `Option<&str>` | contract | full |
| `contract_hygiene` | `&Contract`, `(&str,&[String])`, `Option<&ModelTree>`, `(&[InsideMount],Option<usize>)`, `Option<&[(String,String)]>`, `bool` | `HygieneRows` | contract, model, eval | 3 tuple parts: unsupported |
| `shape` | `&Contract`, `&Rule` | `Shape` | contract, eval | full |
| `rule_window_kinds` | `RuleKind` | `Vec<WindowKind>` | contract, eval | full |

Type semantics that these 10 public signatures use (regex count over the signature text):

| Semantic | Functions | FACTS carries it? |
|---|---|---|
| Optionality `Option<T>` | 6 | yes: `Applied` with head `Option`; for Python `Union` with `Nothing` |
| Declared error `Result<T,E>` | 3 | yes: argument 1 of the return shape, flagged by `returns_error_index` (`facts/src/data/symbols.rs`, `rust/src/claims/signature_shapes.rs`) |
| Cardinality `Vec<T>`, `[T]` | 4 | `Vec<T>`: yes (`Applied`). A slice `[T]` is peeled to `T` by the collector: **the cardinality is lost** |
| Mapping `BTreeMap<K,V>` | 1 | `Applied` only; the `Collection`/`Mapping` family is a Python form |
| Reference `&T` | 8 | peeled: ownership and mutability are not in the shape |
| Lifetime `'m` | 2 | dropped (only type arguments are read) |
| Tuple | 3 | **no form**: `unproven` `unsupported_form` |
| `impl Trait`, generic `T` | 1 | **no form** |

Result: with `TypeShape`, **7 of 10** public functions are fully covered (`evaluate`, `evaluate_tree`, `decide_run`, `decide_reach`, `static_serving`, `shape`, `rule_window_kinds`). **3 of 10** contain a part that the collector itself marks unsupported (`evaluate_verification`, `decide_system`, `contract_hygiene`). In the example contract these 3 give 6 parts reported as UNKNOWN, never PASS (`evidence`: `examples/minimal/RESULTS.json`, `valid.unknown`).
(My first review counted 6 of 10 with an own type language. The difference: `decide_run` is covered because `Applied` carries `BTreeMap` and `Result`.)

### 1.4 Existing rules that the new contract must keep [today]

| Rule (flat contract) | Kind | Effect on this boundary |
|---|---|---|
| `NATIVE-INTERFACE-BOUNDARY` | `interface_boundary` | A component is used only through its `public` names; the crate root is the one public path (AD-608). |
| `NATIVE-REQUIRES-COMPLETE` | `complete_requires` | Absence of a grant forbids the use. |
| `NATIVE-LAYER-ORDER` | `layer_order` | `evaluation` sits above `model`, below `report` and `core`. |
| `NATIVE-NO-COMPONENT-CYCLES`, `NATIVE-NO-MODULE-CYCLES` | `no_component_cycles` | The module level sees cycles inside Eval. |
| `NATIVE-PUBLIC-HAS-A-USER` | `unused_public` | Functions, constants, statics need a user; types wait for signature facts. |
| `NATIVE-ASSIGNMENT-COMPLETE` | `complete_assignment` | Every module has one owner. |
| `NATIVE-NEUTRAL-EVAL-NO-PROFILE` | `forbidden_dependency` | `eval` never names `Profile`. |
| `NATIVE-EXTERNAL-*` (17), `NATIVE-FILE-SIZE` | scope and size | unchanged |

## 2. Target architecture [proposal]

```text
 core ──requires: eval (through 7 operations)──►  eval
 report ─requires: eval (through shape)─────────►  eval
 eval provides 4 interfaces (8 operations); no grant names an internal part
```

| Item | Current | Target |
|---|---|---|
| Grants from `core` and `report` to Eval | 14 (5 into internals) | **2 crate grants** with `through`, 0 into internals |
| Public operations with a production consumer | 8 of 10 | 8 |
| Public operations without one | 2 (`evaluate_tree`; `evaluate` for tests) | 0: delete `evaluate_tree`; gate `evaluate` as a test API. **Code change, owner decides.** |
| Interfaces | none declared; 45 loose names | 4, grouped by the module that defines the operation and by purpose: `verification` (3), `premises` (2), `hygiene` (1), `rule-metadata` (2) |
| Types | 35 loose names | 8 declared types of Eval (`Conformity` as an enumeration, 7 opaque); reach decides what else is public |
| Needs (`required_interfaces`) | none | `core`: 4 entries; `report`: 1 entry. Each has a matching grant. |

Alternative to 4 interfaces: one interface `evaluator` with 8 operations. Choose it when the owner prefers the smallest count. Trade-off: unrelated responsibilities share one name (AD-3247: "do not merge unrelated responsibilities to reduce the count"). Both validate with the same schema.

The tree that expresses the target: `examples/minimal/valid/` (7 nodes: root, `eval`, `core`, `report`, and the owners `model`, `contract`, `facts` of the exchanged types). Proof of what is accepted and what is not: `CONTRACT-MINIMAL.md` section 4.

## 3. Not verified

- NOT VERIFIED: the production and test split is a text analysis (`#[cfg(test)]` spans and file names), not a compiler fact. Macro-generated uses and `use` aliases are not seen. I checked that no `archkeel_eval as` alias exists in `native/core/src` and `native/report/src`.
- NOT VERIFIED: the shape coverage is read from the collector code, not produced by running it.
- NOT VERIFIED: whether other consumers exist outside `native/` (`src/archkeel` is Python and cannot call the crate).
