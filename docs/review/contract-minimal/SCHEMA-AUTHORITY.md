# SCHEMA-AUTHORITY: one grammar, one input schema (revised: Rust is the authority)

Revision (owner decision 4): Rust stays the grammar authority and the input schema is generated from it. Structural and semantic validation are two separate tests (section 2c). The type part of the schema is generated from the Rust types of FACTS, not written by hand.

Repository `archkeel-integration`, commit `a2deb2e0b`. The repository was not changed. All experiments ran in this folder.
Tags: **FACT** (file:line or command output) / **HYPOTHESIS** / **NOT VERIFIED**.
Inputs reused: `../contract-review/` (79 variants in `evidence/battery1-5.out`, `schema/node.schema.json`).

## 1. What is true today

| Question | Answer | Evidence |
|---|---|---|
| Is there an input schema for `.archkeel.json`? | **No.** The published schema describes the node as Core **writes it back** (output side). | `native/contract/src/node_schema.rs:420` (`impl JsonSchema for Node`); `schema/archkeel-core-contract-2.schema.json` |
| Where is the input grammar? | In hand-written Rust code, in at least **four** places that are kept independently | table below |
| Does the schema accept more than Core? | **Yes**: 22 of 79 variants. The reverse never happened. | `scripts/table79.py` (section 4) |

The four independent definitions of "which keys a node has":

| # | Definition | File:line | Role |
|---|---|---|---|
| 1 | `NODE_FIELDS` table: object, presence (Required / Optional / RootOnly), name | `native/contract/src/node.rs:171-204` | key check at read (`node_fields`, `node.rs:206-223`) |
| 2 | Value parsers per key (`id` slug, `public` form, `requires`, `scan`, `rules`, `declarations`) | `native/contract/src/node_parse.rs:27-95`, `read.rs`, `component.rs`, `uml.rs`, `node_uml.rs` | the real grammar |
| 3 | A **hand-written JSON block** with the node properties | `native/contract/src/node_schema.rs:373-410` | the output schema; a copy of 1 and 2 |
| 4 | serde types of rules and UML, used by `schemars` for `$defs` | `node_schema.rs:360-372` (`into_root_schema_for::<Contract>()`) | nested definitions |

FACT: the parser is **not** serde. It reads a custom `Json` value (`native/contract/src/json.rs:144`) so that it can tell "absent" from "null" from "empty" (AD-3403: "absent and empty `rules`, absent and null `public`, absent and empty `through` are not distinguished" by the typed model, so the node keeps `FieldPresence`: `node_parse.rs:100-107`).
FACT: `schemars =1.2.3` is already a workspace dependency (`native/Cargo.toml`, AD-345). The result schema is checked against the generated text by a unit test (`native/core/src/contract_result.rs:161-166`; I did not run it).
FACT: `serialize_node` already writes a typed node (`native/contract/src/node_write.rs:16`), but only for some rules and without non-null `declarations` (AD-3403, AD-3404).

## 2. Build-or-reuse (AD-3245 asks for this)

AD-3245 ("Evaluate existing tools before building a generic capability", accepted 2026-12-06) is **on `release/5.0`** (`docs/architecture/decisions/ad-3245-evaluate-existing-tools-before-building-generic-capability.md`). It is **not** in the integration commit `a2deb2e0b` that I read for code. AD-3246 exists in neither. The PR text must answer four questions; my answers are in the table that follows and in section 2a.

| Option | One source? | What I ran | Result | Verdict |
|---|---|---|---|---|
| **A. `schemars` on serde input types, parser moves to serde** | Rust types | Scratch crate `schemars-experiment/` (offline, own `target/`, 14 s). One `ChildNode` struct with `#[serde(deny_unknown_fields)]`. | Schemars gives `additionalProperties:false` and `required` correctly. It **loses**: the `const` schema marker, the slug pattern, the non-empty pattern, `uniqueItems`, and root-only (needs a second type). | Reject as the first step: it replaces a 3,462-line grammar area (`wc -l` of 12 files in `native/contract/src`) and loses presence tracking. |
| **B. Keep the parser. Generate the node schema from the `NODE_FIELDS` table plus typed value kinds. Keep schemars for `$defs`.** | `NODE_FIELDS` (+ existing serde types) | not run (needs Rust code) | HYPOTHESIS: removes the hand-written block (3), fixes the root-only gap (N4, N5, and the approved keys), makes the key set one table. | **Recommend.** Smallest change: the table and the schemars `$defs` already exist. |
| C. A hand-written JSON Schema file in `schema/` | the file | – | A fifth copy. | Reject. |
| D. TypeScript types from the schema with `json-schema-to-typescript` 16.0.0 | the schema | `js-experiment/run.mjs` | Generated `node.d.ts`, **1,315 lines**, from the existing `node.schema.json`. | Reuse at Studio build time (Studio already runs `npm`; the bundle is built, not committed, AD-3244). Do not commit the generated file. |
| E. `ajv` 8.20.0 in Studio | the schema | `js-experiment/run.mjs` | Strict compile **fails** (`missing type "string" for keyword "pattern"`, unknown format `uint64`). Non-strict compile works. The three real example nodes validate. | Not needed for authority. AD-3207 says Studio sends a typed request and Core validates. Use ajv only if Studio wants live field errors. NOT VERIFIED: that ajv agrees with Core on all 79 variants (I checked 3 files). |
| F. `typify` (schema to Rust) | – | not run: crate not in the local cargo registry (`~/.cargo/registry/src/*` has `schemars` 0.8.22 and 1.2.3 only) | NOT VERIFIED | Not needed: Rust is the authority, so nothing generates Rust. |

Dependency cost (FACT): option B adds no dependency. D adds a dev dependency to the Studio build only. E adds a runtime dependency to the Studio bundle (not recommended now).


### 2a. The four questions of AD-3245 (for the recommended option B and for D/E)

| # | Question | Answer | Evidence |
|---|---|---|---|
| 1 | Does an established deterministic implementation exist? | **Yes** for Rust types to JSON Schema (`schemars`, already used for the FACTS schema that carries `TypeShape`) (`schemars`, already pinned), JSON Schema to TypeScript (`json-schema-to-typescript` 16.0.0) and JSON Schema validation (`ajv` 8.20.0, python `jsonschema` 4.25.1). **No** for "one grammar table that also drives a parser with absent/null/empty presence" (this is ArchKeel's own semantic). | scratch experiments |
| 2 | Can it remove our own code completely? | **No** for the parser: `schemars` needs serde types, and the node parser is hand-written on a custom `Json` value to keep field presence (AD-3403). **Yes, partly** for the hand-written schema block (`node_schema.rs:373-410`) and for the TypeScript node types. | `json.rs:144`, `node_parse.rs:100-107` |
| 3 | Does it keep at least the same guarantees? | `schemars` on a plain serde struct **loses** the marker constant, the slug pattern, uniqueness and root-only (experiment output in section 3). `ajv` strict mode **fails** on the generated schema. `json-schema-to-typescript` keeps the shape but names the root type badly. | section 3 |
| 4 | Is the total cost lower, with dependencies, packaging and maintenance? | Option B: no new dependency, about 40 hand-written lines replaced by a table read. Option A: a rewrite of about 3,462 lines. D: one dev dependency in the Studio build. E: a runtime dependency in the Studio bundle. | `wc -l`; `studio/package.json` |

Per AD-3245 item 3: one answer is "no" for the replacement of the parser, so the **parser stays**. Per item 6: `ajv` and python `jsonschema` are used here as **test oracles** (`ajv` 8.20.0, non-strict, `evidence/scripts/ajv_check.mjs`: 7 of 7 valid nodes accepted, 21 of 21 structural violations rejected, 12 of 12 semantic violations accepted, the same as python `jsonschema`), never as a second source of truth.

### 2b. The proposed input schema and where each part comes from

`contract.schema.json` (draft 2020-12). Schema diff against `2b7a68200`: `evidence/schema-diff.txt` (summary below).

| Part | Source | Status |
|---|---|---|
| `$defs` `TypeShape`, `Binding`, `FactId`, `Family`, `Unproven`, `Unreadable` (6 defs) | **Generated.** `build_schema.py` takes the closure of `TypeShape` from `native/facts/schema/archkeel-facts-15.schema.json`. That file is generated by `schemars` from the Rust types of `archkeel-facts` and checked by a unit test (`native/facts/src/schema.rs`: "the committed file must equal `schema()`"). Not edited. | [today] generator; [proposal] reuse |
| `$defs` of the node (`Common`, `Interface`, `Operation`, `DataType`, `Grant`, `Need`, `Presentation`, `Scan`, `Rule`, `CodeBinding`, `Parameter`, `Field`) | **Hand-written** review text in `build_schema.py`. | [proposal]. It must become generated from the Rust grammar table (`NODE_FIELDS` + typed values) when the owner approves. Until then it is the only hand-kept part. |
| `x-semantic` (10 rules S1 to S10) | Text. The checks live in `semantic_check.py` (a reference model). | [proposal] |

Schema diff (script output):

```text
defs removed: TypeRef, builtin
defs added:   CodeBinding, FactId, Family, TypeShape, Unproven, Unreadable
defs changed: Binding, ChildNode, Common, DataType, Field, Grant, Interface, Need, Operation, Parameter, Presentation, RootNode, Rule, Scan, operationRef
  Field / Parameter: property `type` replaced by `shape`;  Operation: `errors` removed;  DataType: `exposed` removed
semantic rules: 11 -> 10;   file size 12,225 -> 29,053 bytes (the generated TypeShape closure is 13 KB of it)
```

Honest limit: the **observed** field `definition_id` is in the generated `Binding`. The schema cannot forbid it without editing generated text. The guard is the semantic check S7.

### 2c. Two separate tests

| | Test 1 structural | Test 2 semantic |
|---|---|---|
| Question | Does this node have a valid form? | Is this tree consistent? |
| Tool | python `jsonschema` against `contract.schema.json` (and `ajv`, scratch only) | `semantic_check.py` over all nodes and the directory's `Cargo.toml` |
| Input | one node | the whole tree |
| Runs on | every node | only a tree that passes test 1 |
| Result on the valid tree | 0 errors | 0 errors, 6 UNKNOWN |
| Violations | 21, all fail for the stated reason | 12, all pass test 1 and fail test 2 for the stated code |
| Where it will live | the generated schema (Rust authority) | Core (Rust). The Python file is only a model. |

Command and result: `uv run --locked python docs/review/contract-minimal/evidence/scripts/make_minimal.py <repo> docs/review/contract-minimal` prints `valid tree: structural errors 0 | semantic errors 0 | UNKNOWN 6` and `structural violations: 21 | semantic violations: 12 | not as stated: 0`.

### Recommendation (HYPOTHESIS, owner decides)

1. **Authority = Rust**, one table (`NODE_FIELDS`, extended with a typed value kind) for the node, and the FACTS types for the shape. The schema is **generated** from them (option B above). No hand-kept second definition after the cutover.
2. Two entry points (root, child). The path decides.
3. Structural validation is advice for editors and Studio. Core's semantic checks and the Eval verdict decide.
4. Whether `contract` may depend on `facts` is **not decided here** (REMAINING-DECISIONS.md, item 1). Without that edge the Rust grammar cannot hold a `TypeShape`, and the generated schema cannot include it.

## 3. What the scratch experiments show (evidence)

`schemars-experiment/` (scratch, outside the repository; `cargo build --offline --release`, 14.45 s):

```text
ChildNode { schema, id, responsibilities, forbidden_responsibilities, requires?, scan? }
  -> additionalProperties:false, required:[schema,id,responsibilities,forbidden_responsibilities]
  -> "schema": {"type":"string"}   (no const; the repo schema has {"const":"archkeel-contract-5"})
  -> "id":     {"type":"string"}   (no slug pattern; the repo schema has ^[a-z0-9][a-z0-9_-]*$)
```

`js-experiment/` (scratch, separate dir; `npm install --ignore-scripts`, packages `ajv@8.20.0`, `json-schema-to-typescript@16.0.0`):

```text
ajv strict compile FAILED: strict mode: missing type "string" for keyword "pattern" at "#/properties/rules/items/oneOf/0/properties/id"
ajv non-strict compile: OK
.archkeel.json valid ; native/eval/.archkeel.json valid ; native/core/.archkeel.json valid
generated node.d.ts lines: 1315
```

The generated type name is `ArchKeelDirectoryContractNodeArchkeelContract5` (a title issue; HYPOTHESIS: a `title` in the generated schema fixes it).

## 4. Structural vs semantic: the 79 variants plus targeted counter-examples

Method: `harness.py` writes a tree, runs prebuilt Core `contract_v2`, and runs the schema on each node. Raw: `../contract-review/evidence/battery1-5.out`; extra cases `battery6.out` (this folder). Classes are computed by `scripts/table79.py`.

| Class | Count | Meaning | Cases |
|---|---|---|---|
| **S** Schema and Core both reject | 16 | **Structural.** The schema is enough. | P5, P6, N1, N2, N3, N6, N10, N11, N12, N13, N14, N15, N16, S29, U16, R4 |
| **G** Only Core rejects, but a schema **can** say it | 14 | **Structural gap in the schema.** Fix by generating the schema from the grammar tables (kind, key, presence). | N4, N5 (root-only keys); P3, P4 (planned entity needs `presence` and `responsibilities`); S7 (relationship kind `requires`); S8 (entity kind `component`); S11, S12, S13, S25 (observed-only keys and values); U1, U2, U5, U6 (keys not allowed on this edge kind) |
| **X** Only Core rejects, needs the whole graph or tree | 8 | **Semantic.** Stays in Core. | N7 (unknown component), N8 (self-require), N9 (duplicate id), S9 (unknown relationship target), S10 (unknown parent), S17 (same name in `public` and `planned`), P2, S1 (independent provenance) |
| **M** Both accept, but decision B wants a check | 11 | **Missing semantic check** (nobody checks) | S2, S3 (`public` vs UML operation), S4 (`through` names nothing), S5 (UML call without `requires`), S21 (requires an ancestor), S22 (cycle), S23 (duplicate `requires`), S24 (`publishes` from a non-component), S30 (dotted `through`), U10 (method not under an interface), U14 |
| **V** Both accept, input is valid | 30 | Fine | P0, P1, P7, S6, S14-S16, S18-S20, S26-S28, U3, U4, U7-U9, U11-U13, U15, R1-R3, R5, R6, M1-M3 |
| **!** Schema rejects what Core accepts | **0** | – | none in 79 |

Checked: 16 + 14 + 8 + 11 + 30 = 79. `S`+`G`+`X` = 38 inputs Core refuses; the schema catches 16 today and could catch 30 (16 + 14).

Targeted counter-examples (`battery6.out`, prebuilt Core, this folder; schema column NOT RUN, they are file-system and cross-file cases):

| Case | Core | Class |
|---|---|---|
| T1 `id` differs from the folder name | accepted | **M** by decision A (identity and folder are independent; no check) |
| T2 technical subfolder without node | accepted | V (not a component, as rule A says) |
| T3 `.archkeel.json` is a symlink (inside the repo) | refused `unsafe_path` ("Escape") | file-system check, not schema |
| T4 `.archkeel.json` is a symlink outside the repo | refused `unsafe_path` | file-system |
| T5 component folder is a symlink to a directory outside the repo | component **not seen** (`requires unknown component`) | file-system / X |
| T6 `scan.roots` contains `..` | refused `scan.roots must be safe repository paths` | **S** (schema has the path pattern) |
| T7 `scan.roots` is absolute | refused (same text) | **S** |
| T8 two components with the same `scan.roots` | accepted | **M** (no ownership overlap check; decision A) |
| T9 `through` names an operation that no interface declares | accepted | **M** (same as S4; decision B) |
| T10 no root node | refused `missing_root` | X (tree) |
| T11 the root is not a Git repository | accepted by `contract_v2` | not a contract concern; matters for revision binding (AUTHORIZATION.md) |

## 5. Plain answer to the owner's question

- **Structural (schema can reject): 30 of 79 inputs.** 16 are rejected today; 14 more are only a schema gap.
- **Only semantic checks can reject: 8 of 79**, plus 11 cases (and T1, T8, T9) that **no one checks yet** and that decisions A and B need.
- The "one schema" goal needs the 14 `G` cases moved from hand-written Core code into the generated grammar. It does not need Core to give up any semantic check.

## 6. Not verified

- NOT VERIFIED: option B in code. It is a design. No Rust was changed.
- NOT VERIFIED: that the committed result schema still equals the generated text (unit test not run).
- NOT VERIFIED: the shape of the approved extensions (`presentation`, `required_interfaces`, child `declarations`). The only source is the held `contract-ext` worktree, which I did not touch. Prebuilt Core refuses all three (see `examples/PROOF.json`, `ext-*`).
