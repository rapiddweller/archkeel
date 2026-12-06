# CONTRACT-MINIMAL: the proposed minimal contract (decisions A to D)

REVIEW ONLY. This is a review artifact, not for merge. AD-282 keeps working specs out of `main`.
Base for facts: integration commit `a2deb2e0b` (`lead/react-studio-int`). The PR base is `origin/release/5.0` (`6e8881267`).
`native/contract/**` and `native/core/src/contract_operation.rs` are byte-identical on both (`git diff --stat` is empty). Other files may differ (the integration branch is 78 commits ahead). File:line references are to `a2deb2e0b`.
Tags: **FACT** (file:line or command output) / **HYPOTHESIS** / **NOT VERIFIED**.
Line tags in the JSON: **[E]** Core accepts it today (proved) / **[A]** approved extension, held (shape = HYPOTHESIS, Core refuses it) / **[N]** new proposal, with the reason.

## 1. What each example is (fixture vs real)

| Path | Label | Meaning |
|---|---|---|
| `examples/today-accepted/` | PROPOSED, real structure | Our crates as components. Uses only grammar that Core accepts. **Proved**: Core `contract_v2` returns `completed`. |
| `examples/proposed/positive/` | PROPOSED, real structure | The full minimal contract. **Valid against `contract.schema.json`** (python `jsonschema` and `ajv`). **NOT YET ACCEPTED by Core**: it refuses the new keys (`node fields mismatch`). |
| `examples/proposed/core-subset/` | PROPOSED, real structure | The part of the proposal that Core accepts today. **Proved**: `completed`. |
| `examples/proposed/negative/` (30), `semantic/` (10) | PROPOSED | One negative example per rule; see section 7. |
| `examples/ext-*`, `examples/bad-*` | PROPOSED | Refusal proofs for approved-but-unbuilt keys and for unchecked strings. |
| `native/architecture-contract.json` (not copied) | **REAL** | The flat contract that the self-check uses. |
| `fixtures/archkeel-target/` (not copied, not on `release/5.0`) | **FIXTURE** | The earlier target fixture. Used only as the shape source of the review. |

Core ran on `examples/today-accepted` etc. with the prebuilt `native/target/release/archkeel-core`, request `contract_v2` (as `src/archkeel/cli/core_target.py:249-258`). Raw results: `examples/PROOF.json`, `examples/RESULTS.json`, `evidence/battery6.out`, `evidence/battery7.out`.

## 2. Who really calls Eval (no invented `orchestration`)

FACT (code): the caller is the **crate `archkeel-core`** (`native/core`).

| Call | File:line | Eval function |
|---|---|---|
| reach decision | `native/core/src/engine.rs:297` | `archkeel_eval::decide_reach(contract, &facts, settings)` |
| static serving premise | `native/core/src/engine.rs:324`, `:329` | `archkeel_eval::static_serving` |
| rule rows | `native/core/src/rules.rs:81` | `archkeel_eval::evaluate_verification(models, hold, test_scope, uml, fixed)` |
| run decision | `native/core/src/rules.rs:109` | `archkeel_eval::decide_run(rows, models, gap, named, test_scope)` |
| system verdict | `native/core/src/system.rs:58` | `archkeel_eval::decide_system` |

FACT (flat contract): 9 components require `eval`: `report`, `report-payload`, `report-check`, `report-build`, `report-ruling`, `core`, `core-engine`, `core-hygiene`, `core-frame`. Only `report-payload` and `core-hygiene` use `through` (`native.archkeel_eval:Conformity`, `…:contract_hygiene`, `…:RunRows`).
FACT: `engine.rs` and `rules.rs` belong to the flat part `COMP-NATIVE-CORE-ENGINE`. That part is a **file set** in `native/core/src/`, not a directory (OWNERSHIP.md). So in the directory form the real caller is the crate component `native/core` (`id: core`). The finer part cannot be a directory.

## 3. The three nodes (tagged)

Root (`/.archkeel.json`):

```jsonc
{
  "schema": "archkeel-contract-5",            // [E] generation marker. Open: a breaking change may need a new value.
  "id": "archkeel",                           // [E] stable identity
  "responsibilities": ["Check the architecture of a repository for coding agents."],   // [E]
  // no forbidden_responsibilities             // [N] optional (required today; Core refuses a missing key, battery7 Q6). 7 of 16 fixture nodes wrote [].
  "rules": [                                  // [E] root only
    { "id": "req-complete", "kind": "complete_requires",  "rationale": "A component uses another only where requires says so." },   // [E] kind. [N] no decided_by, no provenance: Core requires both today (battery7 Q1-Q2)
    { "id": "only-public",  "kind": "interface_boundary", "rationale": "A component is used only through its provided interfaces." }, // [E] kind
    { "id": "no-cycles",    "kind": "no_component_cycles","rationale": "Components stay acyclic." }                                    // [E] kind
  ]
  // no layer, public, planned, packages, path, parent, decided_by   // [N] derived or dropped, see FIELD-COMPARISON.md
}
```

`eval` (`/native/eval/.archkeel.json`, the provider):

```jsonc
{
  "schema": "archkeel-contract-5",                    // [E]
  "id": "eval",                                       // [E] folder name equals id here; Core does not enforce it (T1)
  "responsibilities": ["Decide the verdict of each rule of a model."],   // [E]
  "forbidden_responsibilities": ["Reconstruct source facts."],          // [E] free text; no code reads it for a verdict (ENFORCEMENT-MATRIX.md)
  "provides": [                                       // [N] interface defined ONCE at the provider (decision B). Replaces `public`, UML `publishes`, and UML interface/method entities.
    { "id": "verification", "name": "Verification",   // [N] stable id + name. In Rust a group of crate-root functions: no trait exists (HYPOTHESIS: acceptable)
      "operations": [
        { "id": "static-serving", "name": "static_serving",                     // [N] unique operation identity
          "parameters": [ { "name": "contract", "type": { "ref": "contract.contract" } } ],   // [N] type = reference, not text (today: "&Contract")
          "returns": { "builtin": "text", "optional": true },                   // [N] optionality as a field (today: "Option<&str>")
          "binding": { "language": "rust", "qualified_name": "native.archkeel_eval:static_serving" } },   // [E] binding exists today as qualified_name + language on every entity
        { "id": "decide-reach", "name": "decide_reach",
          "parameters": [ { "name": "contract", "type": { "ref": "contract.contract" } },
                          { "name": "facts",    "type": { "ref": "facts.facts" } },
                          { "name": "settings", "type": { "ref": "model.settings" } } ],
          "returns": { "ref": "model.trojan-horses" },
          "binding": { "language": "rust", "qualified_name": "native.archkeel_eval:decide_reach" } } ] } ],
  "requires": [                                       // [E] MAY USE (grant)
    { "component": "model",    "rationale": "Read the model and its scope proof (AD-363)." },    // [E]
    { "component": "contract", "rationale": "Read the typed rules of the contract (AD-359)." },  // [E]
    { "component": "facts",    "rationale": "Read typed facts (AD-370)." } ]                    // [E] (a type ref to another component needs this grant: S11)
}
```

`core` (`/native/core/.archkeel.json`, the real caller):

```jsonc
{
  "schema": "archkeel-contract-5", "id": "core",      // [E]
  "responsibilities": ["Run one request: scan, model, evaluate, report."],   // [E]
  "forbidden_responsibilities": ["Decide a verdict."],                       // [E]
  "requires": [
    { "component": "eval", "rationale": "Ask Eval to decide the rules of the run (AD-370).",   // [E]
      "through": ["verification.decide-reach", "verification.static-serving"] },               // [E] key. [N] value form interface.operation, must resolve (S3). Core accepts any text today (bad-through-unknown-operation: completed)
    { "component": "model",    "rationale": "Derive the model of the run (AD-363)." },          // [E]
    { "component": "contract", "rationale": "Parse the contract bytes (AD-359)." },            // [E]
    { "component": "facts",    "rationale": "Link frame locations to evidence (AD-422)." } ],  // [E]
  "required_interfaces": [                            // [A] NEEDS BY DESIGN. Grants nothing.
    { "provider": "eval", "interface": "verification",
      "operations": ["decide-reach", "static-serving"],
      "rationale": "The run needs the reach decision and the static serving premise." } ],
  "presentation": { "positions": [ { "id": "core", "x": 120, "y": 80 } ] }   // [A] stored whiteboard position only
}
```

The real `core` also calls `evaluate_verification`, `decide_run` and `decide_system`. They are **not** in the example (section 5, limits). The grants of the example are a subset of the real grants of `COMP-NATIVE-CORE-ENGINE` (it also requires `store`, `model-run`, `report`, and more).

## 4. Proof: what Core accepts today

`examples/PROOF.json` (prebuilt Core, `contract_v2`):

| Variant | Core | Reading |
|---|---|---|
| `today-accepted` (root, `native/eval`, `native/core`, `native/model`) | `completed` | The [E] lines work in the real directory shape, with an intermediate folder `native/` that has no node. |
| `today-accepted-no-calls-edge` | `completed` | |
| `proposed/core-subset` (the [E] part of the proposal, 6 nodes) | `completed` | |
| `proposed/positive` (all [N] and [A] lines) | **refused** `node fields mismatch` | NOT YET ACCEPTED: keys `provides`, `types`, `required_interfaces`, `presentation` do not exist in the grammar. |
| `ext-child-declarations`, `ext-required-interfaces`, `ext-presentation` | refused `node fields mismatch` | Approved extensions are not built (HYPOTHESIS for their shape). |
| `bad-through-unknown-operation` | **`completed`** | `through` is an unchecked string today. Decision B wants it resolved. |
| `bad-requires-unknown-component` | refused `unknown_reference` | Core resolves `requires.component` today. |

Extra counter-examples (`evidence/battery6.out`): id may differ from the folder (T1 accepted); a technical subfolder without a node is not a component (T2); a symlinked `.archkeel.json` is refused `unsafe_path` (T3, T4); a symlinked component folder is not followed (T5); `scan.roots` with `..` or an absolute path is refused (T6, T7); two components with the same scan root are accepted (T8); a non-Git root is accepted (T11).

## 5. How simple is it in JSON? (the test the owner asked for)

**Simple and unambiguous in JSON (checked with the schema):**

1. Grant and need are two lists. `required_interfaces` has no `through` and no permission key: N23 is rejected. A need without a matching grant is **not** a field. It is a semantic contradiction (M03).
2. `public` and `publishes` are not written (N03). They derive from `provides`.
3. A type is a reference or a closed builtin, never a string (N14). Optionality and cardinality are two booleans.
4. A directory node stores no path, parent or package (N01, N02, N04).
5. `presentation` can hold only positions (N25).
6. `through` has one form: `interface-id.operation-id`, always local to the provider (N21, N22).

**Not expressible in JSON Schema (needs a Core check, S1 to S11):** every reference that crosses a file (unique ids, `through` resolves, need has a grant, type ref resolves, grant exists for a type reference, redundant `errors`). The 10 files in `examples/proposed/semantic/` are **accepted by the schema on purpose**: they show where the schema ends.

**Not expressible in the proposed type language (limits, measured on Eval's public functions):**

| Eval function | Expressible? | Why not |
|---|---|---|
| `evaluate`, `evaluate_tree`, `decide_reach`, `static_serving`, `rule_window_kinds`, `shape` | yes (6 of 10) | refs, `Option` as `optional`, `Vec` as `many` |
| `evaluate_verification` | **no** | parameter `Option<(String, &UmlTarget)>` is a tuple |
| `decide_run` | **no** | parameter `&BTreeMap<String, Reason>` is a map |
| `decide_system<T>` | **no** | generic parameter and `impl IntoIterator<Item = (…)>` |
| `contract_hygiene` | **no** | tuple parameters `(&str, &[String])`, `(&[InsideMount], Option<usize>)` |

HYPOTHESIS: the minimal type language needs a tuple form, a map form and generics to describe the real surface. Each form adds grammar the owner did not ask for. The alternative is to publish such operations as a declared `record` type that wraps the tuple, which changes the Rust code. The owner decides (section 8).
FACT: 2 numbers from the flat contracts show the cost of "derive `public` from operations": of 1,398 `public` names in the four flat contracts, **811 are types, 507 are function-like, 46 are constants and 34 are whole modules**. Only 36 % are operations. Types need the `types[].exposed` flag (N). Constants and whole-module exports have **no form** in the proposal (80 names; open).

## 6. The schema in one table

`contract.schema.json` (draft 2020-12, 46 checks): two entry points, `#/$defs/RootNode` and `#/$defs/ChildNode` (the path decides which applies). Every property has `x-tag` E / A / N. All objects are closed. Section `x-semantic` lists the 11 rules that JSON cannot state.

| Check | Count | Result |
|---|---|---|
| Positive examples (6 nodes of the proposed tree) | 6 | all accepted |
| Negative examples, one per rule (`negative/N01` to `N30`) | 30 | all rejected, each for the intended cause (path and message checked) |
| Semantic examples (`semantic/M01` to `M10`) | 10 | all accepted by the schema, by design |
| Second validator (`ajv` 8.20.0, non-strict, scratch dir) | 46 | agrees with python `jsonschema` 4.25.1 on 46 of 46 |

Strict `ajv` fails on the **Core-generated** node schema (`pattern` without `type`, format `uint64`; SCHEMA-AUTHORITY.md). `contract.schema.json` was only run non-strict. NOT VERIFIED: strict mode.

## 7. One negative example per rule

| File | Rule it tests | Rejected at |
|---|---|---|
| N01, N02 | A: no stored path or parent | `path`, `parent` |
| N03 | B: `public` is derived | `public` |
| N04 | A: identity from metadata, no `packages` | `packages` |
| N05 | B: planned = interface without binding | `planned` |
| N06, N30 | D: no authorization text in the contract | `decided_by` on a node, on a rule |
| N07 to N09 | required key, marker, id slug | `id`, `schema` |
| N10, N11 | root-only keys | `rules`, `declarations` in a child |
| N12 | unique responsibilities | `responsibilities` |
| N13 | an interface has an operation | `operations` |
| N14, N15 | B: a type is a reference, closed | `type` |
| N16 | operation id slug | `operations/0/id` |
| N17 | A: binding has no path | `binding` |
| N18 to N20 | type kinds: record / enumeration / opaque | `types/0` |
| N21, N22 | B: `through` form | `requires/0/through/0` |
| N23, N24 | B: a need grants nothing, has a reason | `required_interfaces/0` |
| N25, N26 | B: presentation is layout only | `presentation` |
| N27, N28 | A: scan is a measuring area inside the repository | `scan/roots/0` |
| N29 | rule kinds modelled | `rules/3/kind` |

## 8. Open points for the owner (not decided here)

1. Type language: add tuple, map and generic forms, or wrap such operations in declared records (section 5).
2. Constants and whole-module exports (80 names today): drop, or give them a form.
3. `layer`: keep until the `layer_order` rule has a replacement (it reads `layer`, `native/eval/src/direction.rs:270,291`).
4. Schema marker: keep `archkeel-contract-5` or bump (the proposal tightens rule heads and `through`).
5. Core checks S1 to S11: none exist for the new keys. The Core change is the real work.

## 9. Not verified

- NOT VERIFIED: the shape of `[A]` keys (`required_interfaces`, `presentation`, child `declarations`). Source: the held `contract-ext` worktree, untouched. Prebuilt Core refuses all three.
- NOT VERIFIED: that Core built from `release/5.0` gives the same `contract_v2` results. The contract crate and operation file are identical; I did not build or run that binary. The prebuilt binary comes from the integration commit.
- NOT VERIFIED: the 6-of-10 count uses signatures read from `native/eval/src/*.rs`, not a tool.
