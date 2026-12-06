# CONTRACT-MINIMAL: the grammar of marker `archkeel-contract-6` (revision 4)

REVIEW ONLY. Review artifact, not for merge. Proposal only: no production grammar, Rust, Studio or setting is changed.
Revision 4 follows the independent review (comment 7453576593) and the owner qualifications. Marker 6 is a **breaking** change: Core refuses marker 6 today (`examples/CORE-PROOF.json`). The statement "additive" of revision 3 (REMAINING-DECISIONS item 12) is withdrawn.
Authority: the Rust types in `evidence/grammar-v6/src/main.rs` read the files and generate `contract.schema.json`. Rules and declarations come from today's `archkeel_contract` crate (SCHEMA-AUTHORITY.md).

## 1. Final field inventory

Tag: **today** = exists in marker 5 and keeps its meaning; **new** = proposal. Required = key must be present.

| Field | Where | Required | Meaning | Tag |
|---|---|---|---|---|
| `schema` | all files | yes | the marker `archkeel-contract-6` (layout file: `archkeel-layout-1`) | today, new value |
| `id` | all files | yes | component id, a lower-case slug, unique in the tree. **Not tied to the folder name** (Core accepts that today: battery 1) | today |
| `responsibilities` | all | yes (may be empty) | what the component does; unique non-blank texts | today |
| `forbidden_responsibilities` | all | no | what it must not do (free text; Eval does not read it) | today, now optional |
| `layer` | all | no | layer name; read by `layer_order` only; must appear in that rule (SM12) | today |
| `planned` | all | no | planned public entries, as today | today |
| `decided_by` | all | no | `architect` or `agent` | today |
| `provides[]` | all | no | interfaces: `id`, `operations[]` | new |
| `provides[].operations[]` | | `name` | `name` (the code name), optional `signature {parameters[{name,type}], returns}`, optional `errors[]`, optional `binding` | new |
| `types[]` | all | no | authorized non-callable exports: `record` (`fields`), `enumeration` (`values`; a value is a name or `{name, fields}`), `opaque`; each with `name`, optional `binding` | new |
| `constants[]` | all | no | authorized values: `name`, `type`, optional `binding` | new |
| `modules[]` | all | no | whole-module ports: a module path (no colon) | new |
| `requires[]` | all | no | one grant per provider: `component`, `rationale`, optional `through[]`, optional `decided_by` | today (`through` now `interface.operation`) |
| `required_interfaces[]` | all | no | a need: `provider`, `interface`, optional `operations[]`, `rationale`. A need grants nothing; SM5 compares it with the grant | new (approved extension) |
| `scan` | **root only** | no | measuring area: `language`, `roots[]`, `namespace`, optional `tsconfig` | today (child `scan` removed) |
| `rules[]` | root only | no | the **complete existing catalog** (13 kinds) with its typed parameters; each rule has `id`, `kind`, `rationale`, `provenance` (min 1), `decided_by` and the fields of its kind | today (verbatim) |
| `declarations` | root only | no | window approvals, premises, budgets, public API, module object grants, reach (typed): verbatim from today | today (verbatim) |
| layout file `.archkeel.layout.json` | beside a node | no | `positions[{id, x, y}]`; presentation only; outside the authorization identity | new |

Removed against revision 3: stored `path`, `parent`, `public`, `packages` (derived); the `binding` object (now one string `binding`); interface `name` and `layer`; operation and type `id` (the code name is the identity); `declarations` of window approvals were **restored** (owner qualification 7), not removed; `presentation` inside the node (now the layout file).
A key never carries `null`: leave it out.

## 2. Bindings (owner qualification 3)

A binding is the link from a declared name to a public item in code: `module.path:Name`.

1. **Derived** when the declared identity (component directory + name) and the language rules give exactly one public item. No `binding` key is written.
2. **Explicit** when they give none or more than one (a re-export, a module with several exports, a TypeScript module, a runtime-registered name). The `binding` key is then required.
3. Checks: the grammar refuses a bare module path as the binding of an item (`ItemBinding` needs a colon: structural). SM13: no two declarations of one tree share a binding. SM14 (Core, needs the collected facts, not run by the reference model): the derived binding is unique; an explicit binding that equals the derived one is refused (one source of truth); every binding and every module port names something the collector sees.
4. A module path is a name only in `modules[]` (a module port). The two module-path bindings of revision 2 (`InsideMount`, `Facts`) are now refused as item bindings.

Examples: `examples/minimal` writes no binding for Eval (Rust: one public item per name at the crate root). `examples/studio` writes explicit bindings (TypeScript: `studio.studio.src.shell.use_x2d_design_x2d_scope_x2e_ts:useDesignScope`).

## 3. Access semantics: what a grant gives (owner qualification 5)

One grant for each provider (SM2). The provider decides what it publishes; the consumer decides what it may use.

| Item | A grant to the provider gives | `through` narrows it? | Measured how |
|---|---|---|---|
| operation | the right to call the operation | **yes**: `through: ["interface.operation", …]`; without `through`, every operation of every interface of the provider | `interface_boundary` and `complete_requires` (Eval, flat today) |
| type | the right to use every type the provider authorizes in `types[]` (name, fields, values; for an `opaque` type its accessors) | **no**: `through` narrows operations only | observed use of a type that has no grant is a violation; an authorized type with no use is `unused_public` |
| constant | the right to read every constant the provider authorizes | no | same |
| module port | the right to import the module object | no | `declarations.module_object_grants` today (typed, root only) |

Example (`examples/minimal`): `report` has a grant to `eval` with `through: ["rules.shape"]`. It may call `shape`. It may name every Eval type, because a grant covers types. It may not call `decide_run`: the call is outside `through`. A **need** states what the consumer intends to use (`required_interfaces`); a need that no grant covers is a visible contradiction (SM5).
Use of a type is measured, not declared: the contract states what is authorized; the code states what is used.

## 4. Types: the minimum (owner qualifications 6 and 10)

No generic type system. The closed set of forms: builtin name (`bool integer number text bytes unit`), a type of this component (`Name`), a type of another component (`component.Name`), `optional`, `list`, `map`, `result`, `tuple`.

What a type needs when two components exchange it:

| The consumer | The declaration | Example (Eval example) |
|---|---|---|
| only passes or stores the value | `opaque` | `RejectedApproval`, `RunPass`, `RunGap` |
| calls accessor methods | `opaque`; the accessors are authorized with the type and are not listed | `Outcome`, `Decision`, `RuleResult` |
| reads fields | `record` with **at least the fields it reads** | `Shape` (4), `Cyclic` (7), `RunRows` (4) |
| matches values | `enumeration` with the values | `Conformity`, `WindowKind` |
| matches values that carry data | `enumeration` whose values carry `fields` | `Violation` (14 values), `RunScope` |

Table of the 27 Report-facing Eval types and their reads: INTERFACE-INVENTORY.md section 7. The contract keeps them all declared while the code couples to them.
No generics: `decide_system` is generic in Rust. The example declares its one instantiation. A second instantiation needs a second declaration, or generics (open decision).
An operation without a `signature` is **undeclared**. That is a coverage gap. The contract-only test reports it as a coverage note. Only Eval turns missing evidence into UNKNOWN. There is **no** `UNSUPPORTED` result class (AD-3247, `AGENTS.md`). An unsupported rule is refused. In the example, `report.ruling.render_ruling` is undeclared on purpose (1 coverage note).
A signature is both keys or none: `signature {parameters, returns}`. A half signature cannot be written (violation ST16).

## 5. Structural and semantic checks stay apart

| Test | What it checks | Where it lives |
|---|---|---|
| structural | keys, nesting, kinds, constraints on one file | the Rust reader; the schema is generated from the same types |
| semantic SM1 to SM13 | names unique, references resolve, grants and needs, types in scope, layout names a component | reference model `evidence/scripts/semantic_check.py`; product: Core |
| semantic SM14 | bindings against the collected facts | Core only |

The semantic test never runs the schema and gives no verdict word. Core's `eval` is the only producer of verdicts.

## 6. Two identities (owner qualification 8)

| Identity | Covers | Changes when a box moves | Used by |
|---|---|---|---|
| **authorization identity** | the canonical content of every `.archkeel.json` of the tree (layout files excluded) | **no** | the **Git review binds this** (what a person authorized) |
| **document revision** | every byte of every file of the tree, layout files included | yes | the **writer checks this** before it saves (stale-edit check) |

Measured with today's Core (`evidence/layout-digest.json`): a layout file changes neither Core's contract digest nor the set of files it covers (7 files with and without the layout file). But today's digest hashes the **raw bytes** of the node files: a reformat of one file changes it. So today's digest is a document revision for node files, not an authorization identity. The authorization identity needs a canonical form; it does not exist yet (proposed; AUTHORIZATION.md section 5).

## 7. Tests run on the examples

Trees: `examples/minimal` (Root, Core, Eval, Report, owners; current Eval API), `examples/studio` (Studio, its interface, the shared placement). Command: `evidence/scripts/make_minimal_v6.py`.

| Test | Result |
|---|---|
| 1 structural, jsonschema on each valid file | minimal 8 of 8, studio 4 of 4: 0 errors |
| 2 semantic reference model on each tree | 0 errors; 1 coverage note in minimal (`report.ruling.render_ruling`) |
| 3 Rust reader (`serde` plus the validating types; rules and declarations through `archkeel_contract::parse_node`) | all valid files read |
| structural violations | minimal 36, studio 2: each fails for the stated field and keyword; the Rust reader refuses 38 of 38; no violation is accepted by the reader |
| semantic violations | minimal 20, studio 3: the schema accepts all 23 (it cannot state them); the reference model reports each under the stated SM code |
| second validator (`ajv` 8) | the same results as the python validator, and the same answer on 5 text probes (U+FEFF, U+0085, U+00A0, U+001C, `a`) |
| prebuilt Core on the valid tree | marker 6 refused (breaking, `CORE-PROOF.json`); the part that exists today (keys removed, marker 5) completes |
| parity with today's parser | SCHEMA-AUTHORITY.md section 3: 95 cases, 87 equal, 7 deliberate differences, 0 unexplained |

Not verified: a Core that reads marker 6 (does not exist); SM14; the declared fields against the real field reads (needs the type comparison, ENFORCEMENT-MATRIX.md 6b).
