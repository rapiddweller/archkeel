# FIELD-COMPARISON: old fields vs the proposed minimal contract (revision 4)

Revision 4 (marker `archkeel-contract-6`, breaking): bindings, `decided_by`, `layer`, `planned`, window approvals and the complete typed rule catalog are **kept**; constants and module ports are **modeled**; the type form is the contract's own (no FACTS dependency); presentation is a separate layout file. Rows that revision 3 marked *drop* or *derive* and that the owner qualifications reverse are marked **(revision 4)**. Status words: implemented / verified / proposed / blocked.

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
| `layer` | Layer name | author | Eval `layer_order` (`direction.rs:270,291`); Studio rank; atlas | optional | not tied to a `layer_order` rule in a tree | Only input of one rule | **keep (revision 4)**; SM12 checks that it appears in the rule | AD-588 (layers, parts, crossings) |
| `public` | Names others may use | author | Eval (`interface_boundary`: `published.rs`, `provider_door.rs`, `interface_lifecycle.rs`), Report topology, Studio | optional | form check; not matched to code or operations | The narrow door at the provider (AD-2220) | **replace (revision 4)** by explicit lists: `provides` (operations), `types`, `constants`, `modules`; the flat `public` is derived from them. 1,398 real entries fit (`evidence/public-forms.json`) | AD-2220, AD-608 (`AGENTS.md` "Interfaces and ports") |
| `planned` | Names not built yet | author | Eval `interface_lifecycle.rs`; Core `component.rs:57-65` | optional | cannot repeat a `public` name (`graph.rs:291`) | Marks an unbuilt interface | **replace (revision 5)** by `lifecycle: planned` on the declaration (component, operation, type, constant): one declaration, one state, no second list | interface lifecycle (AD number NOT VERIFIED) |
| `requires[]` | Grants (MAY USE) | author | Eval (`requires.rs`, `complete_requires`), Report, Studio | optional | target exists; not self (`directory_tree.rs:185-200`); cycles, ancestors, duplicates accepted (S21-S23) | The only allow-list | **keep** | AD-327, AD-616 |
| `requires[].component` | Provider id | author | same | required | must exist | Grant target | **keep** | – |
| `requires[].rationale` | Why | author | Studio; reviewers | required | non-blank | Reviewable grant | **keep** | – |
| `requires[].through` | Operations the grant covers | author | Flat: Eval reads `through` as module and `module:Name` ports (`requires.rs:29,48`). Tree: Studio matches the last dot segment (`declared-interface.ts:138-160`) | optional | text only; **no match to any operation** (battery items accepted) | Narrow a grant to an interface | **keep, tighten**: one form `interface.operation` that must resolve (SM3); narrows operations only, never types (CONTRACT-MINIMAL.md section 3) | AD-2220; semantics differ between flat and tree today |
| `requires[].decided_by` | Role label of the grant | author | none found beyond display | optional | role value only | A record, not proof | **keep (revision 4)** as `architect` or `agent`, optional. A role string is no authorization (AD-2665); the Git review is | AD-2665, AD-2405, AD-1810 |
| `scan` | Measuring area: language, roots, namespace, tsconfig | author | Core display only for a tree. Flat: scan config in `archkeel.toml` | optional | safe-path patterns | Where the collector looks. **Not** ownership (decision A). | **keep, root only (revision 4)**; a child `scan` is refused | AD-776, AD-3239 |
| `decided_by` (node) | Role that decided the component | author | Eval hygiene `hygiene_refs.rs:305`; Studio badge | optional | `architect` or `agent` text | A record | **keep (revision 4)**, optional; not proof | AD-1810, AD-2405, AD-2665 |
| `rules` | Architecture rules (root only) | author | Eval (all of them) when read from the flat contract; Core summary for a tree | root, optional | `parse_rules`; component names resolve (`directory_tree.rs:227`) | The applicable rules | **keep verbatim (revision 4)**: the complete catalog of 13 kinds with typed parameters; the head stays `id, kind, rationale, provenance, decided_by` as today. Judged by today's reader | AD-2260, AD-327 |
| `declarations` | Premises, budgets, window patterns, reach, public API, module object grants | author | Core summary; Eval (windows, premises); Studio | root, optional | today's reader | Window approvals, premises, budgets | **keep verbatim, root only (revision 4)**. The UML part is replaced by `provides` and `types` | AD-1810, AD-2260, AD-3233 |
| `packages`, `exact_modules` | Binding to modules | author (flat only) | Model ownership (`ownership.rs:29-35`) and Eval | flat only | – | Binds code to a component | **derive** from the directory rule and metadata [N]. No mapping (decision 1). Parts that a folder cannot express: the owner decides (OWNERSHIP.md section 7) | AD-327, AD-588 |
| `provenance` (component) | Cited documents | author (flat) | Core `provenance.rs` reads each cited path (regular file, in the repository); the frame binds its bytes | flat: required | path must be readable, else the run is refused | Evidence that a document supports the entry | **keep once per component or rule** [N]; **drop** on every UML entity and edge | AD-466 |
| `inside` | Mount of a child contract | author (flat) | Model `tree.rs`, Eval `evaluate_tree` | flat only | – | Contract tree in the flat form | **drop** [N]: the directory is the containment | AD-385 |
| `path`, `parent` | – | – | – | **rejected** today (N15, N16) | `node fields mismatch` | – | stay rejected (decision A) | – |

## 2. Declared UML (root only today; replaced by `provides` and `types`)

| Field | Meaning | Consumer | Enforcement today | Verdict |
|---|---|---|---|---|
| entity `id` | Reference target | Studio, Publisher | unique in the tree | **replace (revision 4)**: the code name is the identity (`interface id`, operation `name`, type `name`) |
| entity `kind` (16 kinds) | interface, class, method, … | Studio | `component` refused (S8) | **drop**: three structures (`Interface`, `Operation`, `DataType`) replace the kind switch |
| `qualified_name` + `language` | Binding to code | Studio | non-empty | **keep (revision 4)** as one string `binding` (`module.path:Name`); derived where unique, explicit otherwise (CONTRACT-MINIMAL.md section 2) |
| `presence` | planned or referenced | Core (must not be `defined`) | refused when missing (P3) | **derive** (binding absent = planned) [HYPOTHESIS] |
| entity `responsibilities` | Purpose per entity | Core requires one for planned | P4 | **drop** per entity; the interface sits in a component that already states them |
| entity/edge `provenance` | Source path | Core requires ≥1 (`graph_check.rs:56`) | P2, S1; 10 of 10 fixture entities say `README.md` | **drop** (identical proof repeated) |
| `parent_id` | Method belongs to class | Studio | method needs a classifier parent; not forced to an interface (U10) | **derive**: an operation sits inside its `interface` |
| `visibility` | public / private | Studio | none (U8) | **drop**: an operation listed under `provides` is public by definition |
| `signature` (parameters, returns) | Operation shape; types are **text** | Studio | non-operation refused | **replace** by `signature {parameters[{name, type}], returns}`: both keys or none |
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
| `provides[]` Interface (`id`, `operations`) | Interface defined once at the provider | provider | none (Core refuses the key) | optional | none | Decision 5; 14 flat grants to Eval become 2 | proposed, blocked |
| Operation (`name`, `signature?`, `errors?`, `binding?`) | One callable, identified by its code name | provider | none | – | schema, semantic model, serde reader | the 8 current Eval operations | proposed |
| `type` = declared form (name, `optional`, `list`, `map`, `result`, `tuple`) | Type expression | provider | none | – | generated schema; S6, S8 | nesting, optionality, `Result`, references; no observed data | proposed |
| `types[]` (`kind`, `name`, `values?`, `fields?`, `binding?`) | Explicit authorization of a non-callable export | owner | none | optional | schema (kind conditions generated from one Rust enum); SM1, SM6 | 36 Eval types in the example; sum types carry fields in their values | proposed |
| `binding` (string) | The authorized public item of the code | owner | later: public-surface check | optional | schema (colon required), SM13; SM14 in Core | the only link to code; no path, no definition path | proposed, blocked |
| ~~`required_interfaces[]`~~ (removed, revision 6) | NEEDS BY DESIGN; grants nothing | consumer | none | optional | none | separate from MAY USE | approved (held), blocked |
| layout file `positions[]` | Whiteboard positions, in `.archkeel.layout.json` | Studio | none | optional | none | layout; no verdict; outside the authorization identity, inside the document revision | proposed (replaces the held in-node field) |
| `errors[]` | A declared error when `returns` does not describe it | provider | none | optional | S7 | the owner's rule; no Eval operation uses it | proposed |
| ~~`shape`, `text`, `definition_id`, evidence, gaps~~ | observed `TypeShape` data | – | – | – | no key exists (violations S13, S17) | observed data is not normative | dropped |
| ~~`exposed`~~ | – | – | – | – | – | reach decides; `types[]` authorizes | dropped |

## 3b. New in revision 4

| Field | Meaning | Status |
|---|---|---|
| `lifecycle` (`planned`) on a declaration | not yet in code; replaces `planned` | proposed |
| `async` on an operation | the reply comes later | proposed |
| `methods[]` on a type, `uses[]` and `modules[]` on a grant, `modules[]` on a grant | explicit access to type members and module ports | proposed |
| `constants[]` (`name`, `type`, `binding?`) | an authorized value (46 in the flat contracts) | proposed |
| `modules[]` (module paths) | a whole-module port (34; Studio and browser TypeScript) | proposed |
| enumeration value with `fields` | a sum type that a consumer matches (`Violation`, `RunScope`, …) | proposed |

## 4. Summary by verdict (revision 4)

| Verdict | Fields |
|---|---|
| keep | `schema` (new value), `id`, `responsibilities`, `forbidden_responsibilities` (optional), `layer`, `decided_by` (node, grant), `requires` (+`component`, `rationale`, tightened `through`), `scan` (root only), `rules` (verbatim), `declarations` (verbatim, root only), `binding` |
| derive | `publishes`, `references`, `parent_id`, `packages`, `exact_modules`, entity `presence`, the flat `public` list |
| replace | `planned` (now `lifecycle`), `public` (explicit lists), entity `id` (code name), `signature` (typed), `presentation` (layout file) |
| drop | `visibility`, UML `kind` switch, per-entity `responsibilities` and `provenance`, `modifiers`, observed ids, dead edge fields, `inside` |
| open | `scopes`, `provenance` placement |

## 5. Revision 6

`required_interfaces` is removed because it restated the grant (`MAP-PAGE.md` section 6; allowed access = the grant, required use = `obligation`, observed use = a fact); `through` is required with no default; `obligation` is added; `omittable` is added on fields and parameters; `lifecycle` is added on a grant; the types of the real `MapResponse` are declared in full.
