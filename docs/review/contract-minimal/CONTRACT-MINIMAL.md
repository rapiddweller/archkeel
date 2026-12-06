# CONTRACT-MINIMAL: the revised minimal contract (owner decisions 1 to 5)

REVIEW ONLY. Review artifact, not for merge. AD-282 keeps working specs out of `main`.
This revision replaces the version of commit `2b7a68200`. Changes are in section 7.
Facts are for integration commit `a2deb2e0b` (PR base: `release/5.0`). `native/contract/**` and `native/core/src/contract_operation.rs` are identical on both.
Labels: **[today]** Core accepts it today (proved). **[approved]** approved extension, held; Core refuses it; its shape is a HYPOTHESIS. **[proposal]** my proposal. FACT / HYPOTHESIS / NOT VERIFIED.

## 1. What each example is

| Path | Label | Meaning |
|---|---|---|
| `examples/minimal/valid/` (7 nodes) | PROPOSED, real structure | Core to Eval: root, `eval` (provider), `core` and `report` (consumers), and the owners `model`, `contract`, `facts` of the exchanged types. Structural test passes, semantic test passes, 6 parts are UNKNOWN. |
| `examples/minimal/violations/` (33 folders) | PROPOSED | One violation each. 21 fail the structural test, 12 pass it and fail the semantic test. Each fails for the stated reason (section 5). |
| `examples/minimal/CORE-PROOF.json` | Core run | The valid tree as written: refused. The part that exists today: `completed`. |
| `examples/today-accepted`, `ext-*`, `bad-*`, `PROOF.json` | Core runs (unchanged from `2b7a68200`) | What Core accepts today and what it refuses. Not repeated: the revision does not change them. |

## 2. The tree

Directories are the component boundaries [today: Core reads one folder per component].

```text
.archkeel.json                  root `archkeel`: rules, scan area
native/                         (no node: not a component)
  eval/.archkeel.json           provider: 4 interfaces, 8 operations, 8 types
  core/.archkeel.json           consumer: grants + needs + presentation
  report/.archkeel.json         consumer: grant + need
  model/ contract/ facts/       owners of the 11 exchanged types
```

Not copied: the 120 flat components. The internal parts of a crate (`eval-rules`, `eval-decide`, `eval-violation`) are not components here (OWNERSHIP.md).

## 3. The nodes, line by line

Root (`examples/minimal/valid/.archkeel.json`, 699 bytes):

```jsonc
{ "schema": "archkeel-contract-5",           // [today] marker
  "id": "archkeel",                          // [today]
  "responsibilities": ["Check the architecture of a repository for coding agents."],   // [today]
  // no forbidden_responsibilities           // [proposal] optional. Core requires the key today (battery7 Q6)
  "scan": { "language": "rust", "roots": ["native"], "namespace": "native" },          // [today] measuring area only. Its namespace gives the identity prefix (native.archkeel_eval)
  "rules": [ { "id": "req-complete", "kind": "complete_requires",   "rationale": "…" },   // [today] kind. [proposal] no provenance, no decided_by: Core requires both today (battery7 Q1-Q3)
             { "id": "only-public",  "kind": "interface_boundary",  "rationale": "…" },
             { "id": "no-cycles",    "kind": "no_component_cycles", "rationale": "…" } ] }
```

`eval`, one operation (full file: 22,373 bytes):

```jsonc
{ "id": "decide-run", "name": "decide_run",                       // [proposal] unique id + name
  "parameters": [
    { "name": "models",                                           // [proposal]
      "shape": { "shape": "applied", "text": "Result<&ModelTree, &Reason>",       // [proposal] the FACTS TypeShape, unchanged: tag `shape`, `text`
                 "head": { "shape": "named", "text": "Result", "binding": { "binding": "imported", "target": "core::result::Result" } },
                 "args": [ { "shape": "named", "text": "&ModelTree",
                             "binding": { "binding": "defined", "target": "native.archkeel_model.tree.ModelTree" } },   // resolves to a declared type (S6)
                           { "shape": "named", "text": "&Reason", "binding": { "binding": "defined", "target": "native.archkeel_model.reason.Reason" } } ] } },
    … ],
  "returns": { "shape": "applied", "text": "Result<Evaluated<'m>, Option<RunGap>>", … },   // [proposal] the error type is argument 1: no `errors` list (S13 rejects one)
  "binding": { "language": "rust", "qualified_name": "native.archkeel_eval:decide_run" } }   // [today] qualified_name + language; no path
```

`core`, the real consumer (2,069 bytes):

```jsonc
{ "requires": [ { "component": "eval", "rationale": "…",             // [today] MAY USE
                  "through": ["verification.evaluate-verification", "verification.decide-run", "verification.decide-system",
                              "premises.decide-reach", "premises.static-serving", "hygiene.contract-hygiene",
                              "rule-metadata.rule-window-kinds"] },   // [today] key. [proposal] one form `interface.operation`, must resolve (S3). Today any text is accepted
                { "component": "model", … }, { "component": "contract", … }, { "component": "facts", … } ],
  "required_interfaces": [ { "provider": "eval", "interface": "verification", "operations": ["evaluate-verification","decide-run","decide-system"], "rationale": "…" }, … ],   // [approved] NEEDS BY DESIGN. Grants nothing (S18). A need without a grant is a contradiction (S5)
  "presentation": { "positions": [ { "id": "core", "x": 120, "y": 80 }, { "id": "eval", "x": 360, "y": 80 } ] } }   // [approved] layout only (S19)
```

## 4. What Core accepts today (proved)

`examples/minimal/CORE-PROOF.json`, prebuilt `archkeel-core`, operation `contract_v2`:

| Tree | Core |
|---|---|
| valid tree as written | **refused** `node fields mismatch` (keys `provides`, `types`, `required_interfaces`, `presentation` do not exist in the grammar) |
| the same tree without those four keys (the [today] part, 7 nodes, rule heads completed with `provenance` and `decided_by`) | **`completed`** |

Everything in section 3 tagged [proposal] or [approved] is NOT YET ACCEPTED by Core. Earlier proofs (`PROOF.json`): `through` naming a missing operation is `completed` today; `requires` naming a missing component is refused.

## 5. Two tests, kept apart

`evidence/scripts/make_minimal.py` runs both. Test 1 never calls test 2. Test 2 runs only on trees that pass test 1.

| Test | Tool | Scope | What it can say |
|---|---|---|---|
| **1 structural** | python `jsonschema` 4.25.1, Draft 2020-12, `contract.schema.json`, one node at a time. `ajv` 8.20.0 (non-strict, scratch) agrees on all 40 node checks. | keys, types, patterns, root-only, kind conditions, the FACTS `TypeShape` shape | "this node has a valid form" |
| **2 semantic** | `evidence/scripts/semantic_check.py`, a reference model of checks S1 to S10 | the whole tree, plus `Cargo.toml` of the directory | "this tree is consistent": ids, references, grants, needs, shape targets, ownership of bindings |

Results (`examples/minimal/RESULTS.json`):

| Valid tree | Structural errors | Semantic errors | UNKNOWN |
|---|---|---|---|
| 7 nodes | 0 | 0 | 6 (tuples, `impl Trait`, `T`: INTERFACE-INVENTORY.md 1.3) |

Structural violations (the structural test fails; the stated token is in the error):

| Id | Rule | Fails at |
|---|---|---|
| S01 S02 | no stored path or parent (decision 1) | `path`, `parent` |
| S03 | `public` is derived | `public` |
| S04 | package identity comes from metadata | `packages` |
| S05 S21 | no authorization text in the contract (decision 3) | `decided_by` on a node, on a rule |
| S06 S07 S08 | required key, marker, id slug | `id`, `schema` |
| S09 | rules only at the root | `rules` |
| S10 | an interface has an operation | `operations` |
| S11 | a type is a shape, not text | `shape` required, `type` unknown |
| S12 | the shape tag must be one of the FACTS tags | `shape` |
| S13 | no second error list | `errors` |
| S14 | a binding has no path | `binding` |
| S15 S16 | type kinds: enumeration has values only; opaque has neither | `types/n` |
| S17 | `through` has one form | `requires/0/through/0` |
| S18 | a need grants nothing | `required_interfaces/0` |
| S19 | presentation is layout only | `presentation` |
| S20 | the measuring area stays inside the repository | `scan/roots/0` |

Semantic violations (the structural test **passes**, the semantic test fails with the code):

| Id | Code | Reason |
|---|---|---|
| M01 | S1 | an operation id repeats in one interface |
| M02 | S3 | `through` names an operation that the provider does not declare |
| M03 | S5 | a need has no grant |
| M04 | S5 | the grant's `through` does not cover the need |
| M05 | S4 | a need names an operation that the interface does not have |
| M06 | S6 | a shape names a type that no node declares |
| M07 | S7 | a shape holds `definition_id`, an observed fact id |
| M08 | S8 | a signature names a type of `model` but `eval` has no grant to `model` |
| M09 | S9 | a binding lies outside the identity of the owning crate (`native.archkeel_eval`, from `Cargo.toml`) |
| M10 | S2 | `requires` names an unknown component |
| M11 | S2 | a component requires itself |
| M12 | S10 | a position names an unknown component |

All 33 fail for the stated reason: 0 mismatches (script output).

## 6. Rules the new contract keeps (decision: do not remove checks)

Kept without change: every rule of INTERFACE-INVENTORY.md 1.4. The directory contract adds checks; it removes none. The flat contracts stay the productive source until a proved cutover (AD-3247). Until then the 66 internal parts of the 8 multi-part crates are enforced only by the flat contract.

## 7. What changed against `2b7a68200`

| Before | Now | Why |
|---|---|---|
| own `TypeRef` (`ref`, `builtin`, `optional`, `many`) | the FACTS `TypeShape` (generated `$defs`) | decision 2: reuse. One type vocabulary for facts and contract. |
| `errors` list | dropped | the error is part of the return shape |
| `exposed` on a type | dropped | reach from an operation decides; INTERFACE-INVENTORY.md 1.2 |
| `Binding` | `CodeBinding` (the name `Binding` is the FACTS one) | name clash |
| types optional `binding` | `binding` required | the shape target must resolve to a declared type by its qualified name |
| 30 negative + 10 semantic examples, one tree of 6 nodes | 21 structural + 12 semantic violations, one tree of 7 nodes with the real Core-to-Eval boundary | decision 4 and the acceptance criteria |
| 11 semantic rules | 10 | `S7` (redundant `errors`) removed with `errors`; `S7` now guards observed ids |

## 8. Limits (found by building it)

1. **Size.** One `TypeShape` is verbose: `text`, `binding` and nesting. The `eval` node is 22,373 bytes for 8 operations (about 2.8 KB each). A typed writer writes it, not a person. If the owner wants a compact form, the writer must derive the shape from text, which is a second representation. NOT chosen.
2. **Observed fields in a design shape.** `Binding::Defined` carries an optional `definition_id`, a fact id. A design contract must never hold one (`contract` does not depend on `facts`, `native/contract/src/lib.rs:10`). The guard is semantic (S7, M07). The schema cannot forbid it without changing the generated `$defs`.
3. **Target names.** A `defined` target is the definition module path (`native.archkeel_model.reason.Reason`), as the collector writes it. A published name (`native.archkeel_model:Reason`) is the authorized path (AD-608). Using the module path puts internal module names into the contract. Open: REMAINING-DECISIONS.md.
4. **Parameter names.** Rust patterns such as `(namespace, sdk)` have no one name. The contract uses a design name (`namespace_and_sdk`). It is not bound to code.
5. **Unsupported forms.** Tuples, `impl Trait`, generic `T`: 3 of 10 functions. They are UNKNOWN, never PASS.
6. **Reuse needs a Rust dependency edge** (`contract` to `facts`) that does not exist and that `lib.rs:10` excludes on purpose. I changed no Rust. REMAINING-DECISIONS.md.

## 9. Not verified

- NOT VERIFIED: shapes were produced by `make_minimal.py`, a small parser that follows the collector code (`written_visit.rs:92-110`), not by the collector. The compiler facts were not run.
- NOT VERIFIED: that Core built from `release/5.0` gives the same `contract_v2` result (same sources, binary from the integration commit).
- NOT VERIFIED: the shape of the [approved] keys (source: the held `contract-ext` worktree, untouched).
