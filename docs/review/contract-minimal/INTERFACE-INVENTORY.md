# INTERFACE-INVENTORY: the Eval reference case (revision 3)

REVIEW ONLY. Review artifact, not for merge. Proposal only: nothing here is implemented.
Provider: crate `archkeel-eval` (`native/eval`). Consumers: `archkeel-core` (`native/core`) and `archkeel-report` (`native/report`).
Code facts: integration commit `a2deb2e0b`. Standards: AD-3245 (build or reuse), AD-3247 (interface architecture).

Status words, used in every table:

| Word | Meaning |
|---|---|
| **implemented** | exists in product code today |
| **verified** | I checked it with a command or a test that I ran (named in the row) |
| **proposed** | design only, not built |
| **blocked** | needs a production change or an owner decision that I may not make |

Tools (deterministic, no build): `cargo metadata --offline --no-deps`; text of `native/eval/src/*.rs`; every `archkeel_eval::` reference in other crates, split into production and test code (`evidence/scripts/interface_inventory.py` → `evidence/interface-inventory.json`); `evidence/scripts/eval_deps.py` → `evidence/eval-deps.json`.

## 1. Current architecture [implemented, verified]

```mermaid
flowchart LR
  subgraph consumers
    core["core (crate archkeel-core)"]
    report["report (crate archkeel-report)"]
  end
  core -- "evaluate_verification, decide_run, decide_reach,<br/>static_serving, decide_system,<br/>contract_hygiene, rule_window_kinds" --> eval
  report -- "shape + 27 type names" --> eval
  core -- "answer_sections, render_ruling" --> report
  eval["eval (crate archkeel-eval)<br/>48 root items: 35 types, 13 functions"]
  eval -- "uses 64 model, 48 contract, 14 facts symbols" --> deps["model, contract, facts"]
  core --> deps
```

The run sequence (FACT: `native/core/src/rules.rs:56-125`):

```mermaid
sequenceDiagram
  participant C as core (rules.rs)
  participant E as eval
  participant R as report
  C->>E: evaluate_verification(models, tree_hold, test_scope, uml, fixed)
  E-->>C: RunRows (public fields: rules, uml, builtins, approvals)
  C->>C: hygiene::rule_allowances(paths, rows): unused allowances become named.rules holds
  C->>R: answer_sections(graph, root model, rows.rules, requested)
  C->>C: no rule decided and no uml and no named rule: set contract gap NoDecidedRule
  C->>E: decide_run(rows, models, contract_gap, named.rules, test_scope)
  E-->>C: Result<Evaluated, Option<RunGap>>
  C->>R: render_ruling(models, named, evaluated)
```

### 1.1 Public API of `archkeel-eval`

| Item | Count | Source | Status |
|---|---|---|---|
| Root items | 48 = 35 types + 13 functions (3 functions behind feature `test-rule-count`) | `eval/src/lib.rs:140-290` | verified |
| Re-exports from private modules | 15 modules feed 42 of the 48 (35 types, 7 functions); 6 functions are defined in `lib.rs` | `pub use` lines | verified |
| Flat `public` list (`COMP-NATIVE-EVAL`) | 45 = the 48 minus the 3 gated functions (difference 0) | `native/architecture-contract.json` | verified |
| `pub` items in private modules that no root line re-exports | 2 structs: `HygieneRows` (return type of public `contract_hygiene`) and `UnusedItem`. They cannot be named by a consumer. | `eval_deps.py` | verified |
| Crates that depend on Eval | 2 (`core`: normal and dev; `report`: normal) | `cargo metadata` | verified |
| Internal dependencies of Eval | 126 imported symbols: `model` 64, `contract` 48, `facts` 14 | `eval_deps.py` (regex over non-test `use` lines) | verified |
| Crate edges across `native/` | 44 normal Cargo edges; every one has a flat grant. 48 crate-level grants: the 4 extra are the build-dependencies of the 4 collectors on `build-support`. | `eval_deps.py` | verified |
| Flat grants that name Eval | 14 = 9 to `eval` + 5 into Eval internals (`eval-decide`, `eval-violation`). Only 2 use `through`. | flat contract | verified |
| Flat `public` of the 3 internal Eval parts | 88 names (`eval-rules` 33, `eval-decide` 44, `eval-violation` 11): crate-internal structure, used by sibling parts | flat contract | verified |

### 1.2 Consumers and use (production and test split)

| Function | Core | Report | Status |
|---|---|---|---|
| `evaluate_verification` | production (`rules.rs:81`) | test | in use |
| `decide_run` | production (`rules.rs:109`) | test | in use |
| `decide_system` | production (`system.rs:58`) | – | in use |
| `decide_reach` | production (`engine.rs:297`) | – | in use |
| `static_serving` | production (`engine.rs:324,329`) | test | in use, **a wrapper** (below) |
| `contract_hygiene` | production | – | in use |
| `rule_window_kinds` | production | – | in use |
| `shape` | – | production | in use |
| `evaluate` | tests | tests | **no production consumer** |
| `evaluate_tree` | none | none | **no consumer outside Eval** |
| 3 counters (feature `test-rule-count`) | tests | – | not in release |

Types: 35 root types. 29 are named by production code (report 27, core 3, `Verdict` by both). 6 are named by no consumer (`ApprovalRejection`, `Direction`, `OversizedFile`, `RunGap`, `ScopeComplete`, `SystemOutcome`). Each of the 6 is reachable from a public signature or from a field of a returned type. **0 of 35 are removable today.**

`static_serving` is one line: `declared_premise_id(contract, PremiseName::StaticPagesServedFromTheirDirectory)` (`eval/src/premises.rs:240`). Both names come from `archkeel_contract`, which `core` already uses. FACT. HYPOTHESIS: `core` can call the contract directly.

## 2. What happens between `evaluate_verification` and `decide_run` (the sequence, decided from the code)

| Step in `core` | What it reads from Eval's intermediate result | Whose duty it is |
|---|---|---|
| `rule_allowances(paths, rows)` (`core/src/hygiene.rs:168`) | `outcome.unused_allowances()` of every rule of every model | Eval already computes the allowance rows. Turning them into a hold is a **decision input**. Core re-reads Eval's rows and hands the hold back to Eval through `named.rules`. **Eval's duty.** |
| the "no rule decided" check (`rules.rs:96-107`) | `rows.rules` all empty, `rows.uml` none | A verdict-relevant gap (`NoDecidedRule`) derived from Eval's own rows. **Eval's duty.** |
| `answer_sections(…, &evaluated.rules, …)` (`rules.rs:92`) | `rows.rules` read-only, for the Explorer sections | **Report's duty.** It only needs the rows; `render_ruling` already takes them from `Evaluated::into_parts()`. Core is a courier. |

Answer: **core does not need the intermediate rows for itself.** Two of three uses are Eval's own decisions. The third is report's input, and `Evaluated` carries the same rows after `decide_run`.
FACT (regex over non-test code): `core` and `report` construct no `Conformity` or `Verdict`. `core/src/system.rs:155` compares a status with `Unknown` (a read). `report` matches `RuleVerdict` values; `ruling_rows.rs:313-318` checks that a FAIL has an explanation (a check, not a change). NOT VERIFIED by the compiler.

Duties (proposed split, from the code and from the responsibilities of the flat components):

| Component | Duties | Never |
|---|---|---|
| **eval** | evaluate each rule; fold decisions and window approvals; turn unused allowances and an empty rule set into holds; decide the run and the system verdict; decide the window reach | read source, parse the contract file |
| **core** | read the request and the contract bytes; build the model; collect **input** holds (base missing, tests excluded); call Eval once per run; pass the result to report | read Eval's rows to decide anything; construct a verdict |
| **report** | render the ruling and the sections from the decided result; draw the shape of a rule | decide, rebuild or change a verdict |

## 3. Proposed architecture [proposed, blocked: production changes]

```mermaid
sequenceDiagram
  participant C as core
  participant E as eval
  participant R as report
  C->>E: verify(VerifyRequest)
  E-->>C: Result<Evaluated, Option<RunGap>>
  C->>R: answer_sections(Evaluated)
  C->>R: render_ruling(Evaluated)
```

```mermaid
flowchart LR
  core -- "may use: verification.verify, .decide-system, .decide-reach<br/>rules.contract-hygiene, .rule-window-kinds" --> eval
  report -- "may use: rules.shape" --> eval
  eval["eval provides 2 interfaces, 6 operations, 37 declared types"]
  eval --> deps["model, contract, facts"]
```

One typed request and result for the related pair (evidence section 2): `verify(request: VerifyRequest) -> Result<Evaluated, Option<RunGap>>`. `VerifyRequest` holds the 8 inputs that `core` passes to the two calls today: `models`, `uml`, `fixed_runtime_load`, `tree_hold`, `test_scope`, `input_holds`, `contract_gap`, `allowance_paths`. No new facade or wrapper: the request is the union of the two argument lists.

### 3.1 Why two interfaces and not four (the hypothesis, checked)

| Candidate interface | Operations | Distinct consumer set? | Verdict |
|---|---|---|---|
| verification | `verify`, `decide_system` | core | keep |
| reach | `decide_reach` | core | **merge into `verification`**: same consumer, same duty (a decision) |
| hygiene | `contract_hygiene` | core | **merge into `rules`**: read-only inspection of the contract, not a verdict |
| rule-metadata | `shape`, `rule_window_kinds` | core and **report** | keep as `rules` |

Real duties and consumers give two: `verification` (decides; only core may call it) and `rules` (reads rules; core and report). The split that matters is **report may call `rules.shape` and nothing that decides**. Today 4 of the 5 report grants to Eval have no `through` (7 of the 9 grants to `eval` have none). Alternative: one interface `evaluator`, 6 operations. Choose it when the owner accepts that report may then call `verify`.

### 3.2 Proposed public operations

| Operation | Purpose | Consumers | Parameters | Result | Errors | Status |
|---|---|---|---|---|---|---|
| `verification.verify` | Evaluate every rule of the contract tree and decide the run; fold in unused-allowance holds and the empty-rule-set gap | core | `request: VerifyRequest` | `result<Evaluated, optional<RunGap>>` | in the return type (`RunGap`: "could not prove the passing run", `rules.rs:116`) | proposed, blocked (merges `evaluate_verification` and `decide_run`; moves two duties out of core) |
| `verification.decide-system` | Fold the part verdicts of a system into the system verdict | core (`system.rs:58`) | an iterator of `(Option<Conformity>, Option<Result<(), T>>)` | `SystemOutcome<T>` | none | **implemented, signature not declared**: generic `T` and `impl IntoIterator` have no form in the grammar. Result: UNSUPPORTED, never PASS. |
| `verification.decide-reach` | Decide which approved windows reach the observed sites; feeds the model | core (`engine.rs:297`) | `contract`, `facts`, `settings` | `TrojanHorses` | none | implemented, verified (signature) |
| `rules.contract-hygiene` | Report placeholders and unused allowances of the contract text | core | `contract`, `(namespace, sdk)`, `tree?`, `(mounts, index)`, `documents?`, `compares_baseline` | `HygieneRows` | none | implemented. `HygieneRows` has **no public name** (blocked: needs a root re-export) |
| `rules.shape` | Give the direction and the sides of a rule for the topology | report | `contract`, `rule` | `Shape` | none | implemented, verified (signature) |
| `rules.rule-window-kinds` | Name the windows that a rule kind reads | core | `kind: RuleKind` | `list<WindowKind>` | none | implemented, verified (signature) |

No operation declares `errors`: the only fallible one (`verify`) describes its error in the return type.

### 3.3 Current public items that become private or can go

| Item | Today | Proposal | Status |
|---|---|---|---|
| `evaluate_verification`, `decide_run` | public, called back to back | private steps of `verify` | proposed, blocked |
| `static_serving` | public wrapper of two contract names | remove; `core` calls the contract | proposed, blocked |
| `evaluate_tree` | public, no consumer | remove | proposed, blocked |
| `evaluate` | public, tests only | test API (`#[cfg(test)]` or the test feature) | proposed, blocked |
| `RunRows` | named by core | stays public (reached through `Evaluated` for report); core stops naming it | proposed |
| `HygieneRows`, `UnusedItem` | `pub` without a root name | give `HygieneRows` a root name, or keep it unnameable and declare it unbound | blocked |
| 35 root types | all reachable | **keep all 35** | verified |

Function count: 10 public → 6 operations. Type count: 35 → 35 + `VerifyRequest`.
The 3 internal parts' 88 `public` names are not copied: they are crate structure. Their checks stay in the flat contract.

## 4. What the non-callable exports need (the 64 percent)

The four flat contracts publish 1,398 names: 811 types, 507 functions, 46 constants, 34 whole modules.

| Class | Count | What the contract needs | Status |
|---|---|---|---|
| callable (operations) | 507 | derived from `provides[].operations[].binding`. `public` is not written. | proposed |
| types | 811 | **explicit authorization** in `types[]`: id, name, kind, binding (the authorized public name). A structure (`fields`, `values`) only where a consumer reads it. For Eval: 35 types, 1 enumeration (`Conformity`, 4 values), 1 new record. What is *needed* is derived by reach and checked against this list. | proposed, verified in the example |
| constants | 46 | same authorization needed; **no Eval case** and no grammar yet | blocked (open decision) |
| whole modules | 34 | the folder is the module; Studio and shell are outside this boundary | open |

## 5. Rules the new contract keeps [implemented]

`NATIVE-INTERFACE-BOUNDARY`, `NATIVE-REQUIRES-COMPLETE`, `NATIVE-LAYER-ORDER`, `NATIVE-NO-COMPONENT-CYCLES`, `NATIVE-NO-MODULE-CYCLES`, `NATIVE-PUBLIC-HAS-A-USER` (types wait for signature facts), `NATIVE-ASSIGNMENT-COMPLETE`, `NATIVE-NEUTRAL-EVAL-NO-PROFILE`, 17 `NATIVE-EXTERNAL-*`, `NATIVE-FILE-SIZE`. The directory contract adds checks and removes none. The flat contract stays productive until a proved cutover (AD-3247).

## 6. Not verified

- NOT VERIFIED: the production and test split is text analysis (`#[cfg(test)]` spans, file names), not a compiler fact.
- NOT VERIFIED: that `answer_sections` gives the same result after `decide_run` as before it. The code suggests yes (`decide_run` only reads the rows) but I ran no test.
- NOT VERIFIED: why `NATIVE-PUBLIC-HAS-A-USER` does not report `evaluate_tree`. I did not run the self-check.
- NOT VERIFIED on `release/5.0`: the code facts are from `a2deb2e0b`.
