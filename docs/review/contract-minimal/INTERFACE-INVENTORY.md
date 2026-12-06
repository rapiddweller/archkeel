# INTERFACE-INVENTORY: the Eval reference case (revision 4)

Revision 4 adds section 7 (the Eval types that `core` and `report` touch: current API versus proposed API, with the code line of each read) and corrects sections 3.2, 3.3 and 4 to the marker-6 grammar. Sections 3.2 and 3.3 describe a **proposed** Eval API (`verify`, `VerifyRequest`). The examples of `PROPOSAL-FOR-APPROVAL.md` declare the **current** API of `a2deb2e0b` (8 operations, section 7.1), because a contract must not run ahead of the code.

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
| `verification.decide-system` | Fold the part verdicts of a system into the system verdict | core (`system.rs:58`) | an iterator of `(Option<Conformity>, Option<Result<(), T>>)` | `SystemOutcome<T>` | none | **implemented**. The Rust signature is generic (`T`, `impl IntoIterator`). The grammar has no generics (no shown requirement). The example declares the one instantiation that exists: `parts: list<tuple<optional<Conformity>, optional<result<unit, text>>>>` (`core/src/system.rs:58-67`). A second instantiation would need a new declaration, or generics (open decision). If a signature is left undeclared, the gap is a coverage gap, and only Eval can turn it into UNKNOWN (AD-3247); the contract-only test emits no verdict word. |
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

The four flat contracts publish 1,398 names: 811 types, 507 functions, 46 constants, 34 whole modules. Marker 6 gives each kind its own list, so no kind is excluded from the contract (owner qualification 4).

| Class | Count | Grammar (marker 6) | Authorization | Status |
|---|---|---|---|---|
| callable (operations) | 507 | `provides[].operations[]`: `name`, optional `signature`, optional `binding` | explicit: the operation is declared | proposed, verified in the examples |
| types | 811 | `types[]`: `record` (fields), `enumeration` (values; a value can carry fields), `opaque` | explicit; a grant covers the provider's authorized types (CONTRACT-MINIMAL.md section 4) | proposed, verified in the examples |
| constants | 46 | `constants[]`: `name`, `type`, optional `binding` (example: none in Eval; `archkeel.cli.core_words:CAUSE_FIXES` in the shell is the real case) | explicit | proposed, verified in the schema; no real contract converted |
| whole modules | 34 (32 are Studio or browser TypeScript) | `modules[]`: a module path, no colon (example: Studio shell) | explicit; a module port is the only place where a module path is a name | proposed, verified in the Studio example |

Real forms of today: Studio and the browser contract publish module paths in `public` (for example `studio.studio.src.shell.ArchitectureTree_x2e_tsx`). The shell publishes `module:Name` items, including constants. 2 of the 50 Eval bindings of revision 2 were module paths (`InsideMount`, `Facts`): marker 6 refuses a module path as the binding of an item.

## 5. Rules the new contract keeps [implemented]

`NATIVE-INTERFACE-BOUNDARY`, `NATIVE-REQUIRES-COMPLETE`, `NATIVE-LAYER-ORDER`, `NATIVE-NO-COMPONENT-CYCLES`, `NATIVE-NO-MODULE-CYCLES`, `NATIVE-PUBLIC-HAS-A-USER` (types wait for signature facts), `NATIVE-ASSIGNMENT-COMPLETE`, `NATIVE-NEUTRAL-EVAL-NO-PROFILE`, 17 `NATIVE-EXTERNAL-*`, `NATIVE-FILE-SIZE`. The directory contract adds checks and removes none. The flat contract stays productive until a proved cutover (AD-3247).

## 6. Not verified

- NOT VERIFIED: the production and test split is text analysis (`#[cfg(test)]` spans, file names), not a compiler fact.
- NOT VERIFIED: that `answer_sections` gives the same result after `decide_run` as before it. The code suggests yes (`decide_run` only reads the rows) but I ran no test.
- NOT VERIFIED: why `NATIVE-PUBLIC-HAS-A-USER` does not report `evaluate_tree`. I did not run the self-check.
- NOT VERIFIED on `release/5.0`: the code facts are from `a2deb2e0b`.

## 7. The Eval types that `core` and `report` touch: current API versus proposed API

REVIEW ONLY. Added after owner qualification 10 and the follow-up clarification. Commit `a2deb2e0b`, non-test code only.
Method: every `archkeel_eval::` path in `native/core/src` and `native/report/src` (`evidence/scripts/report_reads.py` collects the names), then the lines that read the type (field, variant, accessor) were read by hand and are listed in the table. A type that a consumer reaches without naming it (through the result of a function or through a variant) is marked **T**. `evidence/scripts/eval_types_table.py` prints the table.
Limits (stated, not hidden): (1) a read through a local variable of an inferred type is found only where I read the code around the named type; (2) a method call counts as an accessor, and the accessor list is the one that I saw; (3) `report/src` also has local types of the same name (`Shape` in `html_frame.rs:37`, `Inventory` in `explorer.rs:128`): they are not Eval's and are not counted.

### 7.1 Functions

| Consumer | Functions named | Types named | Types reached without a name |
|---|---|---|---|
| `core` | 7 in production: `evaluate_verification` (`rules.rs:81`), `decide_run` (`rules.rs:109`), `decide_system` (`system.rs:58`), `decide_reach` (`engine.rs:297`), `static_serving` (`engine.rs:324,329`), `contract_hygiene` (`hygiene.rs:106`), `rule_window_kinds` (`capability.rs:303`). A 8th, `rule_execution_counts` (`scan.rs:443,447`), is called only under `#[cfg(test)]` and is public only with the feature `test-rule-count` (`eval/src/lib.rs:274-276`): it is not part of the contract | 3: `Conformity`, `RunRows`, `WindowKind` | 5 |
| `report` | 1: `shape` (`explain.rs:149`) | 26 in production code + `Verdict` in a doc comment = 27 | 3 |

### 7.2 Counts per consumer (type rows of 7.3)

core: touches 8 types; names 3; reaches without naming 5; reads fields or variants 5; accessors only 1; passes or stores only 2
  report: touches 29 types; names 26; reaches without naming 3; reads fields or variants 21; accessors only 6; passes or stores only 2

Report: of the 26 types named in production code, 18 are read field by field or variant by variant, 6 only through accessor methods, 2 only passed on or stored. Reading through `Violation` and `RunRows` reaches 3 more types (`OversizedFile`, `UnusedItem`, and `RunRows`' fields). The count of 28 in the independent review includes `shape`.

### 7.3 Table (type, current consumers and use, proposed status, coupling change, code line of the read)

Codes: N names it, T reaches it without naming it, F reads fields or variants, A accessor methods, P passes or stores only. A type whose structure a consumer reads is declared with the fields (minimum: the fields read) or with its values; an accessor type is `opaque` and its accessors are authorized with the type (they are not listed).

| Type | Declared form in the example | Core: use and line | Report: use and line | Current API | Proposed status | Coupling change |
|---|---|---|---|---|---|---|
| `Violation` | enumeration, 14 values with fields | – | N F `report/src/sections.rs:85-154`, `violation_detail.rs:296-310` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Cited` | record, 7 fields | – | N F `report/src/sections.rs:225,311,340-341` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `CycleStep` | record, 7 fields | – | N F `report/src/violation_detail.rs:74-83` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Cyclic` | record, 7 fields | – | N F `report/src/sections.rs:170` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Layered` | record, 10 fields | – | N F `report/src/sections.rs:283` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Published` | record, 5 fields | – | N F `report/src/sections.rs:218` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `ConstructViolation` | record, 9 fields | – | N F `report/src/construct.rs:11-20` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `OversizedFile` | record, 4 fields | – | T F `report/src/sections.rs:86-90` (via `Violation::FileSize`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `UnusedItem` | record, 7 fields | – | T F `report/src/sections.rs:154`, `violation_detail.rs:310` (via `Violation::UnusedPublic`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `UmlDiff` | record, 4 fields | – | N F `report/src/violation_detail.rs:165-171` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `UmlResult` | record, 2 fields | – | N F `report/src/ruling_rows.rs:293,308` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `UmlOutcome` | enumeration, 3 values with fields | – | N F `report/src/ruling_rows.rs:294-302` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RuntimeLoad` | record, 3 fields | – | N F `report/src/ruling_rows.rs:136-150` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Inventory` | record, 4 fields | – | N F `report/src/ruling_rows.rs:164-199` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `WindowDecision` | record, 2 fields (the two read) | – | N F `report/src/ruling_rows.rs:226`, `assumed.rs:40` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RulePremise` | enumeration, 2 values with fields | – | N F `report/src/assumed.rs:33,38` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `EvidenceOrigin` | enumeration, 3 values | – | N F `report/src/violation_detail.rs:194-196` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RunScope` | enumeration, 2 values (one with a field) | – | N F `report/src/topology_projection.rs:43-44`; re-exported `lib.rs:119` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Shape` | record, 4 fields | – | N F `report/src/explain.rs:149` (destructures all four) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Conformity` | enumeration, 4 values | N F `core/src/system.rs:155` | N F `report/src/ruling.rs:471`; re-exported as `Status` `head.rs:7` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `WindowKind` | enumeration, 8 values | N F `core/src/capability.rs:314,322` (builds the values) | – | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RunRows` | record, 4 fields | N F `core/src/hygiene.rs:170,179`, `rules.rs:90,100,101` | T F `report/src/ruling.rs:323-332` (after `into_parts`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `HygieneRows` | record, 3 fields | T F `core/src/hygiene.rs:114-123` | – | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `SystemOutcome` | record, 3 fields | T F `core/src/system.rs:63-67` | – | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Outcome` | opaque (accessors go with the type) | T A `core/src/hygiene.rs:182` (`unused_allowances`) | N A `report/src/ruling_rows.rs:87-120` (`rule`, `result`, `gap`, `decision`, `violations`, `declared_reach`, `kind`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Decision` | opaque (accessor) | – | N A `report/src/ruling_rows.rs:98` (`reason`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RuleResult` | opaque (accessor) | – | N A `report/src/ruling_rows.rs:92` (`conformity`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RunOutcome` | opaque (accessors) | – | N A `report/src/report.rs:20,25`, `ruling.rs:343-344` (`status`, `pass`, `scope`, `scope_holds`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Evaluated` | opaque (accessor) | T P `core/src/rules.rs:109-116` | N A `report/src/ruling.rs:312` (`into_parts`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `WindowApprovals` | opaque (accessors) | – | N A `report/src/ruling_rows.rs:224`, `rule_publication.rs:57` (`get`, `rejected`) | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RejectedApproval` | opaque | – | N P `report/src/rule_publication.rs:26,57` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RunPass` | opaque | – | N P `report/src/report.rs:24` | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `RunGap` | opaque | T P `core/src/rules.rs:117` (printed with `{:?}`) | – | public in `archkeel-eval` | stays public; declared | unchanged: the code still couples to it |
| `Verdict` | not declared | – | doc comment only, `report/src/lib.rs:27`; no production use | public in `archkeel-eval` | stays public; not declared (no production coupling) | unchanged: the code still couples to it |

### 7.4 What the table says about the proposal

1. **The proposal removes no type from the contract and changes no code.** Every row says: unchanged coupling, keep the declaration. The 27 Report-facing types stay declared; the earlier example that declared 33 of 35 Eval types opaque is withdrawn.
2. **The current API and the proposed API differ in the operations only.** Current (`a2deb2e0b`): 8 functions in production (7 named by `core`, `shape` by `report`). Proposed by section 3.2: `verify` replaces `evaluate_verification` and `decide_run`; `static_serving` and two test-only functions go. That is a production change (REMAINING-DECISIONS.md, list D). Until the owner adopts it, the examples declare the 9 current operations.
3. **A shorter declared list is valid only after a code change.** If the owner wants Report to stop reading `Violation`, `Cited`, `Cyclic` and the others, Eval must publish an accessor or a projection (for example one `violation_rows` result). Then Report no longer names the types and the declaration can shrink. Until then the declaration stays.
4. **Four sum types forced one grammar addition.** `Violation`, `RulePremise`, `RunScope`, `UmlOutcome` are matched by variant and carry data. The enumeration value can carry fields (`Variant`, in the grammar). Without it these four could be declared only as `opaque`, which would hide the read.

### 7.5 Members: what each consumer may use (revision 5)

A grant lets a consumer name and pass every type of the provider. It authorizes no member by default. The examples list the members in `uses` (CONTRACT-MINIMAL.md section 3): `report` has 27 entries, `core` has 6 (`examples/minimal`). Rules for the lists: the members are those seen in the lines of table 7.3; where the exact fields read are not visible in those lines, the entry lists all declared members (`UnusedItem`, `Layered`, `Cyclic`, `CycleStep`, `Cited`, `Published` are destructured whole in the cited lines, so all fields are read; for `ConstructViolation` only `id`, `source`, `construct`, `selector` were seen). `RunPass` and `RejectedApproval` have no entry: the consumer only passes them. `Conformity` lists only `Fail` for `report` (`ruling.rs:471`) and only `Unknown` for `core` (`system.rs:155`). The declared type list is **not** shortened: all 27 Report-facing types stay declared with their fields, values or methods, because the code still couples to them.
