# CONTRACT-MINIMAL: the revised minimal contract (revision 3)

REVIEW ONLY. Review artifact, not for merge. AD-282 keeps working specs out of `main`. Proposal only: no implementation.
This revision replaces revision 2 (`bda7cf45b`). The dependency of the contract on FACTS is gone: the type form is the contract's own (section 3).
Code facts: integration commit `a2deb2e0b`. PR base: `release/5.0` (`native/contract/**` and `native/core/src/contract_operation.rs` are identical on both).

Status words: **implemented** (in product code today), **verified** (checked by a command I ran, named), **proposed** (design, not built), **blocked** (needs a production change or an owner decision that I may not make). FACT / HYPOTHESIS / NOT VERIFIED as before.

## 1. What is in this folder

| Path | Status |
|---|---|
| `examples/minimal/valid/` (7 nodes: root, `eval`, `core`, `report`, `model`, `contract`, `facts`) | proposed; verified against the schema (structural), the semantic model, and a Rust reader |
| `examples/minimal/violations/` (24 structural + 14 semantic) | proposed; each fails for the stated reason (verified, section 5) |
| `examples/minimal/CORE-PROOF.json` | verified: prebuilt Core refuses the tree as written and accepts the part that exists today |
| `evidence/grammar-experiment/` | the grammar as Rust types; schemars generates the schema from it (scratch crate, not product code) |
| `examples/today-accepted`, `ext-*`, `bad-*`, `PROOF.json` | verified in revision 1; unchanged |

## 2. The tree (boundaries that responsibilities and real communication need)

```text
.archkeel.json              root `archkeel`: rules, scan area
native/                     (no node: not a component)
  eval/.archkeel.json       provider: 2 interfaces, 6 operations, 37 types
  core/.archkeel.json       consumer of eval, report, model, contract, facts
  report/.archkeel.json     consumer of eval (rules.shape only)
  model/ contract/ facts/   owners of the 11 foreign types that Eval's signatures name
```

7 directories, not 120 components. The reason for each: `eval`, `core`, `report` are the provider and its two consumer crates; `model`, `contract`, `facts` own the types that Eval's signatures name and that Eval's grants cover. Eval's internal parts (`eval-rules`, `eval-decide`, `eval-violation`) are not components here: nobody outside the crate needs them, and their checks stay in the flat contract (OWNERSHIP.md).

## 3. The compact declared type form [proposed, verified in the example]

A type expression is a bare name, or one object with one key. No FACTS type is used. `native/contract` keeps its rule: no dependency on `archkeel-facts` (`native/contract/src/lib.rs:10`).

| Form | JSON | Carries | Example from Eval |
|---|---|---|---|
| name | `"model.reason"` | a builtin (`bool integer number text bytes unit`) or a reference to a declared type: `id` in this component, `component.id` in another | `"evaluated"` |
| optional | `{"optional": T}` | optionality | `{"optional": "model.reason"}` |
| list | `{"list": T}` | cardinality, nesting | `{"list": "window-kind"}` |
| map | `{"map": [K, V]}` | nested mapping | `{"map": ["text", "model.reason"]}` |
| result | `{"result": [T, E]}` | a declared error | `{"result": ["evaluated", {"optional": "run-gap"}]}` |
| tuple | `{"tuple": [T, T, …]}` | a fixed product (2 or more) | `{"tuple": ["text", "model.uml-target"]}` |

What it reuses from the FACTS type semantics (INTERFACE-INVENTORY.md): optionality, cardinality, nested collections, the `Result` error, references to declared types.
What it does **not** store: an observed definition id, compiler evidence, collection gaps (`unproven`, `unreadable`), an internal definition path, source text, derived data (`family`, `open_end`, the node `text`). The schema has no key for any of them (violations S13, S17).
Not modelled, by choice: reference, mutability, lifetime (`&T`, `&mut T`, `'a`). They are not communication semantics.
`errors` exists, but only when `returns` is not a `result` (check S7, violation M07). No Eval operation uses it.

A reference is not source text and not a path: `model.reason` names the declared type `reason` of component `model`. Its authorized code name sits once, in the `binding` of that type.

**Bindings** (`{"language", "name"}`): `name` is an **authorized public name** that exists in the flat contract's `public` lists: `native.archkeel_eval:decide_reach`. It is never an internal definition path (`native.archkeel_eval.premises.decide_reach`): the schema requires a colon (violation S16), and the example takes each name from the flat contract, not from the source. 2 items have no authorized public name today: `HygieneRows` (Eval) and `FixedRuntimeLoadRule` (contract, public only through a module path). They stay **unbound**, and the example says so (blocked: needs a root re-export, a production change).

## 4. The nodes [proposed]; boundaries to Core marked

Root (`examples/minimal/valid/.archkeel.json`, 639 bytes):

```json
{"schema": "archkeel-contract-5", "id": "archkeel",
 "responsibilities": ["Check the architecture of a repository for coding agents."],
 "scan": {"language": "rust", "roots": ["native"], "namespace": "native"},
 "rules": [{"id": "req-complete", "kind": "complete_requires", "rationale": "A component uses another only where requires says so."},
           {"id": "only-public", "kind": "interface_boundary", "rationale": "A component is used only through its provided interfaces."},
           {"id": "no-cycles", "kind": "no_component_cycles", "rationale": "Components stay acyclic."}]}
```

`eval` (9,883 bytes with 37 types; the operations):

```json
"provides": [
 {"id": "verification", "name": "Verification", "operations": [
   {"id": "verify", "name": "verify", "parameters": [{"name": "request", "type": "verify-request"}],
    "returns": {"result": ["evaluated", {"optional": "run-gap"}]}},
   {"id": "decide-system", "name": "decide_system", "binding": {"language": "rust", "name": "native.archkeel_eval:decide_system"}},
   {"id": "decide-reach", "name": "decide_reach", "parameters": [{"name": "contract", "type": "contract.contract"},
      {"name": "facts", "type": "facts.facts"}, {"name": "settings", "type": "model.settings"}],
    "returns": "model.trojan-horses", "binding": {"language": "rust", "name": "native.archkeel_eval:decide_reach"}}]},
 {"id": "rules", "name": "Rules", "operations": [ "contract-hygiene", "shape", "rule-window-kinds" ]}],
"types": [{"kind": "enumeration", "id": "conformity", "name": "Conformity", "values": ["Pass", "ConditionalPass", "Unknown", "Fail"],
           "binding": {"language": "rust", "name": "native.archkeel_eval:Conformity"}},
          {"kind": "record", "id": "verify-request", "name": "VerifyRequest", "fields": ["8 fields of the request"]}, "…35 more…"]
```

- `verify` has **no binding**: it does not exist in code (proposed, blocked).
- `decide-system` has **no signature**: its Rust signature uses a generic `T` and `impl IntoIterator`. The grammar has no form for them and I do not change a production signature to fit it. The semantic test reports **UNSUPPORTED** for the signature rule. It never reports PASS (check S11).
- The 35 existing types are authorized exports; each has a consumer or is reached through one (INTERFACE-INVENTORY.md 1.2). The list is reviewed, not copied from the 45 public names.

`core`, the real consumer (1,518 bytes): grants `eval` through 5 operations (`verification.verify`, `.decide-system`, `.decide-reach`, `rules.contract-hygiene`, `.rule-window-kinds`), `model`, `contract`, `facts`, `report`; **needs** `verification` (3 operations) and `rules` (2); a `presentation`.
`report` (539 bytes): grants `eval` through `rules.shape` only; needs `rules.shape`. It cannot call anything that decides.

Three statements stay apart (decision 5): **may use** = `requires` (the only grant); **needs by design** = `required_interfaces` (grants nothing: violation S21; a need without a covering grant is a contradiction: M03, M04); **uses provably** = measurement, not in the contract.

## 5. Fields: purpose, owner, consumer, status

Owner = who writes it. Consumer = code that uses it for something (not parsing).

| Field | Purpose | Owner | Consumer | Status |
|---|---|---|---|---|
| `schema` | grammar marker | author | Core parser | implemented, verified |
| `id` | stable identity | author | Core (unique), every grant, need and position; Studio | implemented, verified |
| `responsibilities` | what the component does | author | Studio; Eval hygiene (`hygiene_refs.rs:296`) | implemented |
| `forbidden_responsibilities` | a real boundary, optional | author | display only (no Eval read) | implemented; optional = proposed |
| `layer` | layer name | author | rule `layer_order` | implemented; open |
| `scan` | measuring area and the identity prefix | author | collector configuration, S9 | implemented (not ownership) |
| `provides[].id, .name` | interface, defined once at the provider | provider | consumers (`through`), derived public surface | proposed |
| `…operations[].id, .name` | unique operation | provider | same | proposed |
| `…parameters[].name, .type` | typed input | provider | S6, S8; later a comparison with the observed signature | proposed |
| `…returns`, `…errors` | typed result; error only if not in `returns` | provider | S6, S7 | proposed |
| `…binding.language, .name` | the authorized public name of the code | provider | derived `public`; public-surface check by Eval | proposed, blocked (Eval does not read directory nodes) |
| `types[]` (`kind`, `id`, `name`, `values`/`fields`, `binding`) | explicit authorization of a non-callable export, and its structure where a consumer reads it | owner of the type | S1, S6, public-surface check | proposed |
| `requires[].component, .rationale` | MAY USE | consumer | Eval `complete_requires` (flat today) | implemented, verified |
| `requires[].through` | operations the grant covers: `interface.operation` | consumer | S3, S5 | implemented as free text; form and resolution proposed |
| `required_interfaces[]` | NEEDS BY DESIGN, grants nothing | consumer | S4, S5 | approved extension (held); shape = HYPOTHESIS |
| `presentation.positions[]` | layout | Studio | Studio only; no verdict | approved extension (held) |
| `rules[]` (root) | applicable rules | root author | Eval (flat today) | implemented, verified |
| `declarations` (root) | legacy, opaque: premises, window patterns, budgets | author | Eval | implemented; not modelled here |

Not in the grammar (and why): `public`, `publishes` (derived from `provides` and `binding`); `planned` (an element without `binding` is planned); `packages`, `exact_modules`, `path`, `parent` (the directory and the metadata decide); `decided_by`, `approved_by` (no authorization proof, AUTHORIZATION.md); `provenance` on interfaces and types; observed data.

## 6. Tests

`evidence/scripts/make_minimal.py` runs three tests that never call each other.

| Test | Tool | Valid tree | Violations |
|---|---|---|---|
| **1 structural** | python `jsonschema` 4.25.1 (Draft 2020-12) on the generated schema, one node at a time. `ajv` 8.20.0 (non-strict, scratch) agrees on all 45 node checks. | 0 errors | 24 of 24 fail for the stated reason |
| **2 semantic** | `semantic_check.py` (reference model of S1 to S12), whole tree plus `Cargo.toml` | 0 errors, 1 UNSUPPORTED (`decide-system`) | 14 of 14 pass test 1 and give the stated code |
| **3 Rust reader** | serde types of `evidence/grammar-experiment`, same files | 7 of 7 read | 17 of 24 structural violations refused; 7 accepted (below) |

Structural violations (S01 to S24): stored `path` or `parent`; `public`; `packages`; `decided_by` on a node and on a rule; missing `id`; wrong marker; id not a slug; `rules` in a child; interface without operation; **a type written as source text** (S11); **an unknown type form** (S12); **an observed id in a type** (S13); tuple of one; binding with a `path`; **binding that is a definition path** (S16); **binding with source text** (S17); enumeration with `fields`; record without `fields`; bare `through`; a need that carries `through`; presentation with a relation; scan root with `..`.
Semantic violations (M01 to M14): duplicate operation id (S1); `through` names no operation (S3); need without grant (S5); need not covered by `through` (S5); need names no operation (S4); type name not declared (S6); **`errors` repeats a `result`** (S7); type of another component without a grant (S8); binding outside the owning crate (S9); unknown component and self-require (S2); unknown position (S10); builtin name as type id (S12); **signature not declared → UNSUPPORTED** (S11).

**Unsupported and unknown stay apart.** UNSUPPORTED = the grammar or the checker has no rule for this element (`decide-system`'s signature). UNKNOWN = evidence is missing at measurement (for example no compiler facts for a signature). The contract-only test cannot produce UNKNOWN. Neither is PASS.

**Limit found by test 3.** 7 violations that only a *constraint* catches (slug and path patterns, `minItems`) pass serde: `schemars` attributes describe the constraint, serde does not enforce it. A Rust parser must enforce each constraint **from the same attribute**, or the constraint exists twice. Open decision (REMAINING-DECISIONS.md).

## 7. What Core accepts today [verified]

`examples/minimal/CORE-PROOF.json`, prebuilt `archkeel-core`, operation `contract_v2`: the valid tree as written is **refused** (`node fields mismatch`: `provides`, `types`, `required_interfaces`, `presentation`). The same tree without those four keys is **`completed`**. Everything tagged proposed or approved is NOT YET ACCEPTED.

## 8. Limits

1. `decide-system` has no declared signature (generic `T`, `impl IntoIterator`). 1 of 6 operations.
2. 2 types have no authorized public name (`HygieneRows`, `FixedRuntimeLoadRule`).
3. Constants (46 in the four flat contracts) have no form; Eval has none.
4. A reference such as `model.reason` is only as good as the declared type behind it; whether the declared type matches the observed `TypeShape` is a comparison that Model would run once it reads directory nodes. Not built.
5. Shapes of the approved keys are a HYPOTHESIS (held `contract-ext` worktree, untouched).
6. NOT VERIFIED: Core built from `release/5.0` (same sources; binary from the integration commit).
