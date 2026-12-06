# CONTRACT-MINIMAL: the grammar of marker `archkeel-contract-6` (revision 7, corrected grammar for approval)

REVIEW ONLY. Review artifact, not for merge. Proposal only: no production grammar, Rust, Studio or setting is changed.
Revision 7: **allowed access, required use and observed use are three different things** (section 3b). The grant carries the first (`through`, `modules`, `uses`, now with no default) and the second (`obligation: required`); the third is a fact that the reader derives. `through` is **required** (no default): a provider that gains an operation never widens a grant (`evidence/reachability.json`). `required_interfaces` stays removed, because it restated the provider, not because "a need is observed use" (that sentence is withdrawn). Revision 6: `omittable`, the error model (`errors` raise or reject, `result` returned, the rejected type is `Error` with the message as text), `lifecycle` on a grant. Revision 5 appliedAuthority: the Rust types in `evidence/grammar-v6/src/main.rs` read the files and generate `contract.schema.json`. Rules and declarations come from today's `archkeel_contract` crate (SCHEMA-AUTHORITY.md).

## 1. Final field inventory

Owner = who writes the field. Consumer = the code that reads it **in the proposal** (Core reads none of it today: marker 6 is refused). Enforcement = what checks it: **S** structural (Rust reader, schema generated from it), **M** semantic (reference model SM1 to SM17; product: Core), **C** Core with collected facts (SM14), **E** Eval (not built), **–** none (documentation).

| Field | Purpose | Owner | Consumer | Required | Enforcement |
|---|---|---|---|---|---|
| `schema` | the marker `archkeel-contract-6` (layout: `archkeel-layout-1`) | author | Core (fail closed on a wrong generation) | required | S |
| `id` | component id, a slug, unique in the tree; **not tied to the folder name** | author | every reference | required | S, M (SM1) |
| `responsibilities` | what the component does | author | Studio, Eval hygiene | required (may be empty) | S |
| `forbidden_responsibilities` | what it must not do (free text) | author | Report and Studio display only | optional | S; **not enforced** |
| `layer` | layer name | author | `layer_order` | optional | S, M (SM12) |
| `lifecycle` | `planned` on a component, operation, type or constant: declared, not yet in code; absent = built. One declaration, one state | author | `component.rs:57-65`, interface lifecycle | optional | S, M (SM17) |
| `decided_by` | `architect` or `agent` (a record, not proof) | author | display | optional | S |
| `provides[]` | interfaces: `id`, `operations[]` | provider | Eval (`interface_boundary`), consumers | optional | S, M (SM1) |
| operation | `name` (the code name), `signature {parameters[{name,type,omittable}], returns}` (both or none), `errors` (raised or rejected, never returned), `binding`, `lifecycle`, `async` | provider | consumers, Eval | `name` required | S, M (SM1, SM6, SM7), C (SM14) |
| `types[]` | `record` (fields, each with optional `omittable`: the key may be absent) / `enumeration` (values; a value can carry typed fields) / `opaque`; `name`, `binding`, `lifecycle`, **`methods[]`** | provider | consumers | optional | S, M (SM1, SM6, SM11) |
| `methods[]` | **the operation model again**: `name`, `signature`, `errors`, `async`, `lifecycle`, `binding`. No second model for methods | provider | consumers named in `uses` | optional | S, M |
| `constants[]` | authorized values: `name`, `type`, `binding`, `lifecycle` | provider | consumers | optional | S, M, C |
| `modules[]` | whole-module ports (module path, no colon) | provider | consumers (TypeScript, browser) | optional | S, M (SM16), C |
| `requires[]` | **one grant per provider**: `component`, `rationale`, `through` (**required**: the operations; `[]` = type-only grant), `modules` (ports), `uses` (`{type, members[]}`), `obligation` (`required`: the consumer must use this provider by design; absent: allowed only), `lifecycle` (`planned`), `decided_by` | consumer | Eval (`complete_requires`), Studio | optional | S, M (SM2, SM3, SM15, SM16), E (observed use against the grant) |
| ~~`required_interfaces[]`~~ | **removed**: it restated what the grant already says (provider, interface, operations). Allowed access = the grant; required use = `obligation`; observed use = a fact, derived | – | – | – | – |
| `scan` | measuring area: `language`, `roots[]`, `namespace` (any string), `tsconfig`. **Root only; one language** | author | collector | optional | S; vocabulary: collector |
| `rules[]` | the 13 existing kinds, typed; head `id, kind, rationale, provenance, decided_by` | author | Eval | optional (root) | S (the typed definitions of `archkeel_contract`) |
| `declarations` | window approvals, premises, budgets, reach, public API, module object grants: as today | author | Eval, Core | optional (root) | S |
| `.archkeel.layout.json` | `positions[{id,x,y}]`. Presentation only | Studio | Studio | optional | S, M (SM9). **Outside the authorization identity, inside the document revision** |

Derived, never written: `path`, `parent`, `public`, `packages`. Removed against revision 3: child `scan`, interface `name`, operation and type `id`, node-level `planned`, `presentation` in the node. A key never carries `null`: leave it out.

## 2. Bindings (owner qualification 3)

A binding is the link from a declared name to a public item in code: `module.path:Name`.

1. **Derived** when the declared identity (component directory + name) and the language rules give exactly one public item. No `binding` key is written.
2. **Explicit** when they give none or more than one (a re-export, a module with several exports, a TypeScript module, a runtime-registered name). The `binding` key is then required.
3. Checks: the grammar refuses a bare module path as the binding of an item (`ItemBinding` needs a colon: structural). SM13: no two declarations of one tree share a binding. SM14 (Core, needs the collected facts, not run by the reference model): the derived binding is unique; an explicit binding that equals the derived one is refused (one source of truth); every binding and every module port names something the collector sees.
4. A module path is a name only in `modules[]` (a module port). The two module-path bindings of revision 2 (`InsideMount`, `Facts`) are now refused as item bindings.

Examples: `examples/minimal` writes no binding for Eval (Rust: one public item per name at the crate root). `examples/studio` writes explicit bindings (TypeScript: `studio.studio.src.shell.use_x2d_design_x2d_scope_x2e_ts:useDesignScope`).

## 3. Access semantics: what a grant gives (owner corrections 5 and 6)

One grant per provider (SM2). The provider decides what it publishes; the consumer decides what it may use. A grant has three separate parts, each default-closed where it is narrower than "everything":

| Part | Written as | Default when absent | Rule |
|---|---|---|---|
| operations | `through: ["interface.operation", …]`; **`through: []` = a type-only grant** | **no default: `through` is required**; an absent `through` is refused (structural) | the list is the whole access; `[]` reaches none. A provider that gains an operation does not widen any grant |
| module ports | `modules: ["module.path", …]` | **none** (closed); there is no "all ports" default | a port is open only if the grant lists it (SM16). A port is never a way around `through` |
| type members | `uses: [{"type": "T", "members": ["m", …]}, …]` | **no member** | a grant lets the consumer **name and pass** each type of the provider. It authorizes **no method, field or variant** unless `uses` lists it (SM15) |

Members: a **method** is listed in the type's `methods`; a **field** is a field of a `record`; a **variant** is a value of an `enumeration`. `uses` lists only members that the provider type declares, and each type once. Constants are authorized by the provider's `constants[]` and read through the grant; they have no members.

**A type-only grant** (a consumer holds a provider's types and no operation): `{"component": "model", "rationale": "…", "through": []}`. Valid: `native/report/.archkeel.json` has it for `model`. Negative: the same `through: []` on the grant to `eval` while a consumer calls `rules.shape` is a violation of `complete_requires` measured by Eval (S6): an acceptance case, not a contract-only check (`MAP-PAGE.md` section 8).
The rule for module ports is stated once, in the table above: **a port never bypasses a restricted `through`.**

Examples (`examples/minimal`, files `native/report/.archkeel.json` and `native/core/.archkeel.json`):
- `report` has `through: ["rules.shape"]`: it may call `shape`; it may not call `decide_run`.
- `report` may name every Eval type. For `Outcome` it lists `uses: [{"type": "Outcome", "members": ["rule", "result", "gap", "decision", "violations", "declared_reach", "kind"]}]`. `Outcome` also has the method `unused_allowances` (its signature is `impl Iterator`, so it stays undeclared: a coverage gap); `report` does not list it, so `report` may not call it. `core` lists exactly that one (`core/src/hygiene.rs:182`). Methods are declared with the operation model, from the real signatures (`evidence/scripts/gen_methods.py`).
- `report` names `RunPass` and `RejectedApproval` with no `uses` entry: it may pass them on and use no member (the code does only that, INTERFACE-INVENTORY.md section 7).
- Module port (`examples/studio`): `studio-shell` has `through: ["interface.derivedInterfaceId"]` to `design-interface` and lists the module port in `modules`. Without that list an observed import of the port is a violation measured by Eval (S6); the contract-only check SU04 existed only because of the removed need list.
Negative cases: SV21 member not declared; SV22 type not in the provider; SV23 type listed twice; SU05 a port the provider does not declare; ST39 to ST44 malformed `uses`.
The use is **measured**, not declared: `uses` states what the consumer may use. Eval compares it with the observed use (not built; ENFORCEMENT-MATRIX.md). A member listed in `uses` was taken from the cited read lines (INTERFACE-INVENTORY.md section 7); where I could not see the exact members (for example the fields of `UnusedItem`), the entry lists all declared members and says so there.

## 3b. Allowed, required and observed (owner correction of A12)

Three different statements; none equals another:
- **Allowed access** is a **grant** (`requires[]` with `through`, `modules`, `uses`). It is written by a person.
- **Required use** is a positive architectural obligation: `obligation: required` on the grant entry. The consumer must use this provider by design. Absent: the grant only allows. It adds no second list: the grant already names the provider, the interfaces and the operations. `obligation` is satisfied by at least one observed use through the grant.
- **Observed use** is a fact that the collector reports and the reader derives. It is stored nowhere in the contract.

| Combination | Meaning | Expected result | Check |
|---|---|---|---|
| grant, no obligation, **no observed use** | allowed, unused | **fine**; at most a finding of kind `unused` (not a violation) | S6 (`unused` finding); unsupported today |
| grant with `obligation: required`, **no observed use** | the intent is not met | **FAIL** (violation of intent); **UNKNOWN** when the evidence is missing (collector gap); **never PASS** | S6 as a **new clause of `complete_requires`** (X9, needs approval: no rule kind of the 13 checks an obligation today) |
| **observed use, no grant** | unauthorized access | **FAIL** (`Unrequired`, `has_grant = false`) | `complete_requires`: **exists today at component level** (flat contracts); with `through` and ports: S6 |
| grant with obligation and observed use | allowed and required | PASS | S6 |

Valid examples: `examples/minimal` `native/core/.archkeel.json` has `obligation: required` for `eval` (Core must use Eval; Core calls `decide_system` at `system.rs:58`); `native/report/.archkeel.json` holds an allowed-only grant to `model` (type-only, nothing observed or required). `examples/map-page` `workspace` has `obligation: required` for `studio-api` (the workspace must reach the API through `fetchMapPage`, not over HTTP directly).
Negative examples: contract-only: SV32 an obligation on a grant that reaches nothing (SM18); ST49 an unknown obligation value. Measured (acceptance cases, S6, `MAP-PAGE.md` section 8): `core` loses its call to `eval` → `obligation` unmet → FAIL (UNKNOWN if the collector has a gap); `dom` imports `fetchMapPage` with no grant → FAIL. **Unsupported:** a rule that says "use X more than N times"; an obligation on a member (`uses`); anything not decidable from the collected facts.

**A provider gains an operation.** The consumer's access stays as its `through` says. `evidence/reachability.json`: `eval` goes from 8 to 9 operations by adding `verification.new_operation`; the narrow grants of `core` (7) and `report` (1) are unchanged and neither reaches the new operation. Under the old default (an absent `through` meant every operation) the same change widened both from 8 to 9 silently. Negative case: a consumer that calls `new_operation` is **unauthorized** (`Unrequired`) until its grant lists it; this is a measured case (S6), because only observed use can contradict a grant.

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
Enumeration variants carry **typed** fields: each field is `{name, type}`; the type is a reference in the same closed form. A variant field without `type` is refused (ST37); a type that does not resolve is refused by SM6 (SV20). `Violation` (14 variants) is the real case.

**Asynchronous operations (owner correction 9).** `async: true` on an operation says the caller gets the reply later (a `Promise`, a future, an HTTP reply). `returns` is the type of the **reply value**, not of the promise. A failure is **not** a returned `result`: the promise **rejects**, stated as `errors`. The rejected value is a TypeScript `Error` whose message is the reply text, so the declared type is `Error` (a record with `message: text`), not a bare `text` (`studio-api.ts:22,383`). The server side of the HTTP route replies with a status (400 or 409) and a text body (`core_explorer_http.py:262-299`): `HttpError {status, body}`. `result<T, E>` is only for a function that **returns** a Rust-style result. Example: `report-placement.layout.layout` (`Promise<ElkNode>`, `studio/src/whiteboard/layout.ts:9`) is `async` and returns `ElkNode`; `shell-http.http.api_request` is `async`, returns `Row` and has `errors: [HttpError]`; `shared-query.query` raises `ValueError` (`explorer_source.py:35-41,99-103`). No promise type exists; none is needed.

## 5. Structural and semantic checks stay apart

| Test | What it checks | Where it lives |
|---|---|---|
| structural | keys, nesting, kinds, constraints on one file | the Rust reader; the schema is generated from the same types |
| semantic SM1 to SM13, SM15 to SM17 | names unique, references resolve, grants, types in scope, layout names a component | reference model `evidence/scripts/semantic_check.py`; product: Core |
| semantic SM14 | bindings against the collected facts | Core only |

The semantic test never runs the schema and gives no verdict word. Core's `eval` is the only producer of verdicts.

## 6. Two identities (owner qualification 8 and correction 7)

| Identity | Covers | Moving a box | Renaming a folder, moving a node | Used by |
|---|---|---|---|---|
| **authorization identity** | the **canonical content** of every `.archkeel.json` **and its relative path**, so also **which directory holds which node** (the directory ownership). Layout files and formatting are outside | **no change** | **changes** | the **Git review binds this** (what a person authorized) |
| **document revision** | every byte of every file of the tree, layout files included | changes | changes | the **writer checks this** before it saves (stale-edit check) |

Reference definition (`evidence/scripts/layout_digest.py`): sha256 over the sorted pairs (relative directory of the node, canonical JSON of the node with sorted keys). It is a reference, not product code. Measured on `examples/minimal` (`evidence/layout-digest.json`):

| Change | Authorization identity | Document revision |
|---|---|---|
| add a layout file, move a box | unchanged | changes |
| reformat a node file (same content) | unchanged | changes |
| add a responsibility | changes | changes |
| rename `native/eval` to `native/evaluation` (same content) | **changes** | changes |
| move a node into a sub-folder (same content) | **changes** | changes |
| two nodes swap directories (same content, other owners) | **changes** | changes |

The id of a component is still independent of its folder name (Core accepts that today). Today's Core digest is neither identity: it hashes the raw bytes of the node files (a reformat changes it), has no path in the canonical form and excludes layout. The canonical authorization identity does not exist in product code (proposed).

## 6b. Several scan languages: the system composition

A single node **cannot** mix languages: `scan` is root-only and holds one `language`. A system with several languages is a **composition of parts**, and this mechanism exists today:
- `docs/architecture/architecture-system.json:5-75` lists the parts (`shell`, `core`, `studio`, `report-explorer`). Each part has its own `config`, e.g. `docs/architecture/shell.toml` (Python), `studio/archkeel.toml:3` (TypeScript), `docs/architecture/browser.toml`, `native/archkeel.toml` (Rust). Each config holds one `scan.language` and its own contract.
- `architecture-system.json:76-84` lists the `interfaces` between parts: `id`, `source` part, `target` part, `schema`. One exists today (`core-frame-protocol`, shell to core). Core joins the parts in `native/core/src/system.rs:58-90` and reads the interfaces at `system.rs:397`.
In marker 6 a part is one root `.archkeel.json` with one language. **The Studio→Python edge** crosses two parts: `studio` (TypeScript) and `shell` (Python). It is declared by a system interface `studio` → `shell` (not declared today: decision B8), and each part's tree states its half (`studio-api` the grant, `shell-http` the interface). The edge is **not measured as an import**: the TypeScript collector sees the string-dispatched `fetch("/api/v1/" + operation)`, and the Python route is no public item. So it stays a coverage gap (Eval: UNKNOWN), never PASS. `examples/studio` puts both halves in one tree as an **illustrative union** to validate the grammar; in the composition each part has its own tree and a cross-part reference is resolved at system level (a check that does not exist yet).

## 7. Reader and migration (owner correction 10)

The production design has **one reader, for marker 6**, with typed Rust definitions for the whole grammar: the node, the 13 rule kinds with their typed parameters and the declarations. These are the typed definitions that `archkeel_contract` already has; they move under the marker-6 reader. The production design has **no reader of marker 5** and no compatibility path.
In the scratch crate the rule and declaration values are checked by calling today's `parse_node` on a marker-5 probe node. That is a **stand-in for the evidence only**; it must not become a production path.
Migration instead: the flat contracts stay as the bounded input of the merge gate until cutover test CT1 shows the same verdicts and violation identities (RECONCILIATION.md section 5). Then a flat input is replaced by a marker-6 tree, never read by a second reader.

## 8. Tests run on the examples

Trees: `examples/minimal` (Root, Core, Eval, Report, owners; current Eval API plus one planned operation), `examples/studio` (Studio, its HTTP interface to the Python shell, the shared placement), and two slices for the proposal. Command: `evidence/scripts/make_minimal_v6.py`.

| Test | Result |
|---|---|
| 1 structural, jsonschema | 38 valid files in 5 trees (minimal, studio, two slices, map-page): 0 errors |
| 2 semantic reference model | 0 errors; 3 coverage notes in `examples/minimal` (`report.ruling.render_ruling`, `Outcome.unused_allowances`, `Inventory.violations`: no signature) |
| 3 Rust reader | all 38 valid files read |
| structural violations | 47 minimal + 3 studio + 2 map-page: each fails for the stated field and keyword; the Rust reader refuses all 52 (ST48 grant without `through`, ST49 unknown obligation, MP05 grant without `through` are new) |
| semantic violations | 24 minimal + 2 studio + 3 map-page: the schema accepts all 29 (it cannot state them); the reference model reports each under the stated SM code (SV32 is new: SM18) |
| second validator `ajv` 8 | same results, and the same answer on 5 text probes |
| compatibility with the frozen grammar (`compat_check.py`) | the 36 valid files of the earlier freeze `e62b5e7`: after removing `required_interfaces` only, **26 of 36** are accepted (10 files hold a grant without `through`, which is now refused); after also adding an explicit `through: []` to those grants, **36 of 36** (schema and Rust reader). The edit is mechanical only for the check: an absent `through` meant every operation, so each real grant needs a human decision on its operation list |
| prebuilt Core | marker 6 refused (breaking); the part that exists today (marker 5, new keys removed) completes |
| parity with today's parser | SCHEMA-AUTHORITY.md section 3: 97 cases, 88 equal, **8** deliberate differences (the new one: an absent `through` is refused), 0 unexplained |
| example versus source (`evidence/sigcheck.md`, qualified identities) | 79 items at `a2deb2e0b`: **52 match** exactly (operations, methods, records, enumerations), **10 GAP**, 14 opaque handles, 3 planned not compared, **0 mismatch**. A GAP is never a pass: a generic (`decide_system`, `SystemOutcome<T>`), an `impl Iterator` result (`unused_allowances`, `Inventory.violations`), an inferred or unverifiable type (`useDesignScope`, `derivedInterfaceId`, the HTTP route) or an undeclared signature gives a coverage gap, and Eval would report UNKNOWN. 5 of 5 negative controls give the expected MISMATCH or GAP (wrong component, unqualified name, `shape` with `RuleKind`, generic, missing signature). Earlier runs found and fixed 3 mismatches (`rule_execution_counts` is test-only; `contract_hygiene` takes destructured tuples; `HygieneRows.findings` holds a 4-tuple alias) |

Current versus proposed: an item is **CURRENT** when it exists in code at `a2deb2e0b` and the check compared it with the source; **PROPOSED** when it carries `lifecycle: planned` (`verify`, `VerifyRequest`). Python and TypeScript items are checked with `ast` and a regex on the named line (`useDesignScope` has an inferred return type that cannot be compared).

Not verified: a Core that reads marker 6 (does not exist); SM14; the declared members against the real member reads (needs the type comparison, ENFORCEMENT-MATRIX.md 6b).
