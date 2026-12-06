# FIELD-COMPARISON: old fields vs the proposed minimal contract (revision 3)

Revision 3: the type of a parameter, return and field is the contract's own **compact declared type form** (the dependency on FACTS is gone). `errors` returns, but only when `returns` is not a `result`. `types[]` is the explicit authorization of non-callable exports. No file mapping for ownership. Authorization is the protected Git review. Status words: implemented / verified / proposed / blocked.

REVIEW ONLY. Review artifact, not for merge.
"Old" = the accepted grammar of `.archkeel.json` today (`archkeel-contract-5`, `native/contract/src/node.rs:171-204`) and the fields of the flat contract (`native/architecture-contract.json`, `schema_version 6`).
"Consumer" = code that reads the field **and uses it for something**, from `grep` of non-test Rust in `native/{eval,model,report,core}/src` and the Studio TypeScript. Parsing is not use.
Verdict words: **keep** (stays as it is), **derive** (not written; computed from another source), **drop** (not in the proposal), **open** (the owner must decide). Nothing is removed until the consumers and decision records are known: the last column lists them.
Tags: FACT / HYPOTHESIS / NOT VERIFIED. Tag [E]/[A]/[N] as in CONTRACT-MINIMAL.md.

Key finding that frames this table (FACT): only `contract_v2` reads a directory node (`native/core/src/contract_operation.rs:50`). Model and Eval read the **flat** contract. A "consumer" below means Eval, Model, Report or Core when it reads the flat field, or Studio when it reads the published directory node. See ENFORCEMENT-MATRIX.md.

## 1. Component node

| Field | Meaning | Owner (writes / checks) | Consumer | Req. today | Enforcement today | Why needed | Verdict | Decision records affected |
|---|---|---|---|---|---|---|---|---|
| `schema` | Grammar generation marker | `node_parse.rs:31-38` | Core | required | exact match | Fail closed on a wrong generation | **keep** | AD-3403 (`contract_schema` marker) |
| `id` | Stable identity | author; unique check `directory_tree.rs:177-221` | Core, Studio, every `requires` | required | slug; unique; not tied to the folder (T1) | Rename-safe key for references | **keep** | AD-3403 |
| `responsibilities` | What the component does | author | Studio inspector; Eval hygiene (`hygiene_refs.rs:296`: an architect-decided component needs one substantive text) | required | non-blank, unique | Design communication; one real check | **keep** | – |
| `forbidden_responsibilities` | What it must not do | author | Report/Core frames and Studio **display** only. **No Eval code reads it** (grep `native/eval/src`, `native/model/src` finds none) | required (battery7 Q6) | none beyond shape | A real boundary statement when relevant. A free text is not enforced. | **keep, make optional** [N]. Do not claim enforcement. | – |
| `layer` | Layer name | author | Eval `layer_order` (`direction.rs:270,291`); Studio rank; atlas | optional | not tied to a `layer_order` rule in a tree (S14, R5) | Only input of one rule | **open** (keep until the rule has a replacement) | AD-588 (layers, parts, crossings) |
| `public` | Names others may use | author | Eval (`interface_boundary`: `published.rs`, `provider_door.rs`, `interface_lifecycle.rs`), Report topology, Studio | optional | form check; not matched to code or operations | The narrow door at the provider (AD-2220) | **derive** from `provides` and from the reach of the shapes [N]. Today's names: 811 types, 507 functions, 46 constants, 34 whole modules (measured): 64 % are not operations; what each class needs: INTERFACE-INVENTORY.md 1.2 | AD-2220, AD-608 (`AGENTS.md` "Interfaces and ports") |
| `planned` | Names not built yet | author | Eval `interface_lifecycle.rs`; Studio | optional | cannot repeat a `public` name (`graph.rs:291`) | Marks an unbuilt interface | **derive** [N, HYPOTHESIS]: an interface or operation without `binding` is planned. Flat contract: 0 of 75 components write `planned`. | interface lifecycle (AD number NOT VERIFIED) |
| `requires[]` | Grants (MAY USE) | author | Eval (`requires.rs`, `complete_requires`), Report, Studio | optional | target exists; not self (`directory_tree.rs:185-200`); cycles, ancestors, duplicates accepted (S21-S23) | The only allow-list | **keep** | AD-327, AD-616 |
| `requires[].component` | Provider id | author | same | required | must exist | Grant target | **keep** | – |
| `requires[].rationale` | Why | author | Studio; reviewers | required | non-blank | Reviewable grant | **keep** | – |
| `requires[].through` | Operations the grant covers | author | Flat: Eval reads `through` as module and `module:Name` ports (`requires.rs:29,48`). Tree: Studio matches the last dot segment (`declared-interface.ts:138-160`) | optional | text only; **no match to any operation** (S4, T9 accepted) | Narrow a grant to an interface | **keep, tighten**: one form `interface.operation` that must resolve [N] | AD-2220; semantics differ between flat and tree today |
| `requires[].decided_by` | Role label of the grant | author | none found beyond display (`contract_operation.rs`) | optional | role value only | – | **drop** [N]. A role string is no authorization (AD-2665) | AD-2665, AD-2405, AD-1810 |
| `scan` | Measuring area: language, roots, namespace, tsconfig | author | Core display only for a tree. Flat: scan config in `archkeel.toml` | optional | safe-path patterns | Where the collector looks. **Not** ownership (decision A). | **keep** as measuring area; ownership comes from directories | AD-776, AD-3239 |
| `decided_by` (node) | Role that decided the component | author | Eval hygiene `hygiene_refs.rs:305`; Studio badge | optional | `architect` or `agent` text | – | **drop** from the grammar [N]; authorization is the Git review (AUTHORIZATION.md). Flat: 75 of 75 components write it. | AD-1810, AD-2405, AD-2665 |
| `rules` | Architecture rules (root only) | author | Eval (all of them) when read from the flat contract; Core summary for a tree | root, optional | `parse_rules`; component names resolve (`directory_tree.rs:227`) | The applicable rules | **keep**. Rule head: today `id, rationale, provenance, decided_by` are all required (battery7 Q1-Q3). Proposal: `id, kind, rationale` | AD-2260, AD-327 |
| `declarations` | Premises, budgets, window patterns, UML | author | Core summary; Publisher (UML only); Studio | root, optional | UML graph checks | Legacy carrier of declared interfaces | **open**: UML part replaced by `provides`/`types`; premises and window patterns stay (outside this review) | AD-1810, AD-2260, AD-3233 |
| `packages`, `exact_modules` | Binding to modules | author (flat only) | Model ownership (`ownership.rs:29-35`) and Eval | flat only | – | Binds code to a component | **derive** from the directory rule and metadata [N]. No mapping (decision 1). Parts that a folder cannot express: the owner decides (OWNERSHIP.md section 7) | AD-327, AD-588 |
| `provenance` (component) | Cited documents | author (flat) | Core `provenance.rs` reads each cited path (regular file, in the repository); the frame binds its bytes | flat: required | path must be readable, else the run is refused | Evidence that a document supports the entry | **keep once per component or rule** [N]; **drop** on every UML entity and edge | AD-466 |
| `inside` | Mount of a child contract | author (flat) | Model `tree.rs`, Eval `evaluate_tree` | flat only | – | Contract tree in the flat form | **drop** [N]: the directory is the containment | AD-385 |
| `path`, `parent` | – | – | – | **rejected** today (N15, N16) | `node fields mismatch` | – | stay rejected (decision A) | – |

## 2. Declared UML (root only today; replaced by `provides` and `types`)

| Field | Meaning | Consumer | Enforcement today | Verdict |
|---|---|---|---|---|
| entity `id` | Reference target | Studio, Publisher | unique in the tree | **keep** as `provides[].id`, `operations[].id`, `types[].id` |
| entity `kind` (16 kinds) | interface, class, method, … | Studio | `component` refused (S8) | **drop**: three structures (`Interface`, `Operation`, `DataType`) replace the kind switch |
| `qualified_name` + `language` | Binding to code | Studio | non-empty | **keep** as `binding` (once the code exists) |
| `presence` | planned or referenced | Core (must not be `defined`) | refused when missing (P3) | **derive** (binding absent = planned) [HYPOTHESIS] |
| entity `responsibilities` | Purpose per entity | Core requires one for planned | P4 | **drop** per entity; the interface sits in a component that already states them |
| entity/edge `provenance` | Source path | Core requires ≥1 (`graph_check.rs:56`) | P2, S1; 10 of 10 fixture entities say `README.md` | **drop** (identical proof repeated) |
| `parent_id` | Method belongs to class | Studio | method needs a classifier parent; not forced to an interface (U10) | **derive**: an operation sits inside its `interface` |
| `visibility` | public / private | Studio | none (U8) | **drop**: an operation listed under `provides` is public by definition |
| `signature` (parameters, returns) | Operation shape; types are **text** | Studio | non-operation refused | **replace** by `parameters[{name, type}]` and `returns`, in the compact type form [proposed] |
| `annotation` | Field type text | Studio | none | **replace** by `fields[].type` (compact type form), only where a consumer reads the field |
| `modifiers`, `initializer`, `file_path` | Source detail | none found | enum or path check | **drop** |
| `evidence_ids`, `record_ids`, `definition_contexts` | Observed ids | – | **always refused** (S11) | **drop** |
| relationship `publishes` | component to interface | Studio, Publisher | accepted | **derive** from `provides` |
| relationship `calls` | component to operation | Studio | accepted; not checked against `requires` (S5) | **replace** by `required_interfaces` [A] |
| relationship `references` | operation to type | Studio | target must exist | **derive** from the type names in the signatures |
| relationship `through`, `decided_by`, `resolution`, `candidate_*`, `evidence_ids` | permission and observed data | – | **always refused** here (U1, U2, U5, U6) | **drop** (dead in a tree) |
| `scopes[]` | Completeness of a UML view | not verified | accepted (S26) | **open** (NOT VERIFIED that anything reads it) |
| `reason`, `expression` | Free text on an edge | no reader found | none (U3, U4) | **drop** |

## 3. New fields of the proposal

| Field | Meaning | Owner | Consumer today | Req. | Enforcement today | Why needed | Status |
|---|---|---|---|---|---|---|---|
| `provides[]` Interface (`id`, `name`, `operations`) | Interface defined once at the provider; `public` and `publishes` derive from it | provider | none (Core refuses the key) | optional | none | Decision 5; 14 flat grants to Eval become 2 | proposed, blocked |
| Operation (`id`, `name`, `parameters?`, `returns?`, `errors?`, `binding?`) | One callable, unique id | provider | none | – | schema, semantic model, serde reader | the 6 production operations of Eval | proposed |
| `type` = compact form (name, `optional`, `list`, `map`, `result`, `tuple`) | Type expression | provider | none | – | generated schema; S6, S8 | nesting, optionality, `Result`, references; no observed data | proposed |
| `types[]` (`kind`, `id`, `name`, `values?`, `fields?`, `binding?`) | Explicit authorization of a non-callable export | owner | none | optional | schema (kind conditions generated from one Rust enum); S1, S6 | 35 Eval types; `Conformity` has 4 closed values | proposed |
| `binding` (`language`, `name`) | The authorized public name of the code | owner | later: public-surface check | optional (absent = planned or unnamed) | schema (colon required), S9 | the only link to code; no path, no definition path | proposed, blocked |
| `required_interfaces[]` | NEEDS BY DESIGN; grants nothing | consumer | none | optional | none | separate from MAY USE | approved (held), blocked |
| `presentation.positions[]` | Whiteboard positions | Studio | none | optional | none | layout; no verdict | approved (held) |
| `errors[]` | A declared error when `returns` does not describe it | provider | none | optional | S7 | the owner's rule; no Eval operation uses it | proposed |
| ~~`shape`, `text`, `definition_id`, evidence, gaps~~ | observed `TypeShape` data | – | – | – | no key exists (violations S13, S17) | observed data is not normative | dropped |
| ~~`exposed`~~ | – | – | – | – | – | reach decides; `types[]` authorizes | dropped |

## 4. Summary by verdict

| Verdict | Fields |
|---|---|
| keep | `schema`, `id`, `responsibilities`, `forbidden_responsibilities` (optional), `requires` (+`component`, `rationale`, tightened `through`), `scan`, `rules`, `binding` (from `qualified_name`+`language`) |
| derive | `public`, `planned`, `publishes`, `references`, `parent_id`, `packages`, `exact_modules`, entity `presence` |
| drop | `decided_by` (node, grant, rule), `visibility`, UML `kind` switch, per-entity `responsibilities` and `provenance`, `modifiers`, observed ids, dead edge fields, `inside` |
| open | `layer`, `declarations` (premises, window patterns), `scopes`, constants and whole-module exports (80 names), `provenance` placement |
