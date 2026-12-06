# PROPOSAL-FOR-APPROVAL: contract grammar `archkeel-contract-6`, corrected (revision 8)

REVIEW ONLY. PR #2473 is closed; the evidence stays on the branch `review/contract-minimal`. No production code. **Approved by the owner:** A11 `omittable`, A13 error model, A14 refinement as `lifecycle: planned` (reported as GAP), A15 no marker 7. **Accepted with named coverage gaps:** A16 (section 6). **Corrected here, for approval:** A12 (allowed, required, observed), A17 (`obligation`), A18 (`through` required). Details: `MAP-PAGE.md`, `CONTRACT-MINIMAL.md`, `ENFORCEMENT-MATRIX.md`.

## 1. The corrected grammar

1. **`omittable`** (approved): the key or argument may be absent. `optional<T>` = the value may be null.
2. **Allowed, required, observed are three different things.** `required_interfaces` stays removed, **because it restated what the grant already says** (provider, interface, operations); the sentence "a need is observed use" is **withdrawn**. **Allowed access** = the grant. **Required use** = a positive architectural obligation: **`obligation: required`** on the grant entry (absent: allowed only); it adds no second list and is met by at least one observed use through the grant. **Observed use** = a fact that the reader derives; it is stored nowhere. `lifecycle: planned` on a grant is a grant not yet in code.
3. **`through` is required, with no default** (A18, defect candidate with evidence): an absent `through` used to mean every operation, so a provider that gained an operation widened every grant silently. Now the list is the whole access; `through: []` is a type-only grant; a module port is open only if the grant lists it. Evidence (`evidence/reachability.json`): `eval` goes from 8 to 9 operations; the narrow grants of `core` (7) and `report` (1) stay unchanged and cannot reach the new operation; under the old default both widened silently (8 → 9).
4. **Error model** (approved): `errors` = raise or (with `async`) reject; `result<T,E>` = returned. The rejected type of `fetchMapPage` is the JavaScript `Error` (message = text), not a bare `text`; the route replies with `HttpError {status, body}`; `query` raises `ValueError`. Checked against the real `throw`, `raise`, `reject` sites (`MAP-PAGE.md` section 4).
5. **Refinement** (approved): `view` keeps the source type `string`; `MapView` is a separate declaration with `lifecycle: planned`; nothing references it, so the reader reports a GAP.
6. **Marker** (approved): no marker 7, because nothing uses marker 6 yet. The two breaking changes (the need list, the required `through`) are made before any use.

## 2. Final field inventory

S structural (Rust reader, generated schema) · M semantic (reference model; product: Core) · C Core with collected facts · E Eval (not built). Core reads none of it today.

| Field | Purpose | Owner | Consumer | Required | Derivable? | Enforcement |
|---|---|---|---|---|---|---|
| `schema`, `id`, `responsibilities` | marker; slug id (not tied to the folder); duties | author | Core, all references | required | no | S, M |
| `forbidden_responsibilities` | duties the component must not take (free text) | author | display | optional | no (intent) | S; not enforced |
| `decided_by` | role word (a record, not proof) | author | flat hygiene, Studio badge | optional | yes after O1/O2; kept until then | S |
| `layer` | layer name | author | `layer_order` | optional | no (intent) | S, M |
| `lifecycle: planned` (component, operation, type, constant, grant) | declared, not yet in code | author | `component.rs:57-65` | optional | partly (absence); `planned` is intent | S, M |
| operation: `name`, `signature`, `errors`, `binding`, `async` | an authorized callable and its shape | provider | consumers, Eval | `name` | shape: yes (observed), kept as the authorized shape of exchanged public items; `binding`: yes where unique | S, M, C, E |
| parameter / field: `name`, `type`, `omittable` | one argument or member | provider | consumers | `name`, `type` | as shape | S, M |
| `types[]` (`record` / `enumeration` / `opaque`), `methods[]` (= operation model) | authorized data types, defined once, referenced elsewhere | provider | consumers | optional | as shape | S, M, E |
| `constants[]`, `modules[]` | authorized values; whole-module ports | provider | consumers | optional | no | S, M, C |
| `requires[]` (one per provider): **`through` (required)**, `modules`, `uses`, **`obligation`**, `lifecycle` | **allowed** access; **required** use (`obligation`) | consumer | Eval (`complete_requires`, `interface_boundary`) | `component`, `rationale`, **`through`** | no (authorization, intent) | S, M, E |
| ~~`required_interfaces[]`~~ | removed: it restated the grant | – | none in product | – | – | – |
| `scan` (language, roots, namespace, tsconfig) | measuring area; root only, one language | author | collector | optional | no | S |
| `rules[]`, `declarations` | the 13 rule kinds typed; window approvals, premises, budgets | author | Eval | optional (root) | no | S |
| `.archkeel.layout.json` | box positions | Studio | Studio | optional | no | S, M |
| (never written) `path`, `parent`, `public`, `packages`; observed use, exports, publication and type-reference edges | containment, ownership, observed surface and relations | – | Model, Eval | – | **yes** | – |

**Intent in the contract; facts derived by the reader.** Intent: `id`, duties, `layer`, `lifecycle`, the authorized provided interface, grants, obligations, rules, `scan`. Derived: containment, ownership, the observed public surface (an **inventory**, compared with the provided interface, never copied into it), edges, observed use, counts. An export that is not provided is reported **observed, unauthorized**; a provided operation without an exported symbol is a claim without a symbol (FAIL if built, UNKNOWN without export evidence, allowed with `lifecycle: planned`). On Eval: 10 functions exported, 8 provided; 35 types exported and 35 provided, but not the same 35 (`MAP-PAGE.md` section 11).

## 3. The three combinations (A12)

| Combination | Result | Check |
|---|---|---|
| grant, no obligation, no observed use | fine: allowed, unused (at most an `unused` finding) | S6; unsupported today |
| `obligation: required`, no observed use | **FAIL** (violation of intent); **UNKNOWN** when evidence is missing; **never PASS** | S6, new clause of `complete_requires` (X9, needs approval); unsupported today |
| observed use, no grant | **FAIL** `Unrequired`: unauthorized access | component level today (flat contracts); operation level S6 |
Valid: `core` → `eval` with `obligation: required`; `report` → `model` allowed-only; `workspace` → `studio-api` with `obligation: required`. Negative (contract-only): SV32 obligation on a grant that reaches nothing; ST48 grant without `through`; ST49 unknown obligation. A provider that gains an operation: a call to it is unauthorized until the grant lists it (measured, S6).

## 4. The real `fetchMapPage` (full: `MAP-PAGE.md`, `examples/map-page/`)

```json
{
 "schema": "archkeel-contract-6",
 "id": "studio-api",
 "responsibilities": ["Call the Python shell over HTTP and check the reply (studio/src/studio-api.ts)."],
 "layer": "foundation",
 "provides": [{
   "id": "map",
   "operations": [{
     "name": "fetchMapPage",
     "binding": "studio.studio.src.studio_x2d_api_x2e_ts:fetchMapPage",
     "async": true,
     "signature": {
      "parameters": [{"name": "parent", "type": "text"}, {"name": "view", "type": "text"}, {"name": "cursor", "type": {"optional": "text"}}, {"name": "limit", "type": "number"}],
      "returns": "studio-model.MapResponse"},
     "errors": ["Error"]}]}],
 "types": [{"kind": "record", "name": "Error", "fields": [{"name": "message", "type": "text"}]}],
 "requires": [{"component": "studio-model", "rationale": "Name the map records that the reply carries.", "through": []}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "workspace",
 "responsibilities": ["Hold the workspace state; load a whole map scope page by page (studio/src/app/map-scope.ts)."],
 "layer": "foundation",
 "requires": [{"component": "studio-api", "rationale": "Fetch one page of the map.", "through": ["map.fetchMapPage"], "obligation": "required"},
  {
   "component": "studio-model",
   "rationale": "Name the map records; read the counters, the cursor and the ids of a page (map-scope.ts:14-34).",
   "through": [],
   "uses": [{"type": "MapResponse", "members": ["snapshot", "total", "group_total", "stub_total", "edge_total", "items", "groups", "stubs", "edges", "next_cursor", "scope_complete"]},
    {"type": "StudioItem", "members": ["id"]},
    {"type": "MapEdge", "members": ["id"]}]}]}
```
`MapResponse`, generated from `studio-model.ts:120-141` (20 fields, four nullable/absent states; `view` keeps the source type `text`):
```json
   {"name": "snapshot", "type": "text"}
   {"name": "parent", "type": "text"}
   {"name": "view", "type": "text"}
   {"name": "items", "type": {"list": "StudioItem"}}
   {"name": "groups", "type": {"list": "StudioItem"}}
   {"name": "scope_chain", "type": {"list": "StudioItem"}}
   {"name": "stubs", "type": {"list": "StudioItem"}}
   {"name": "edges", "type": {"list": "MapEdge"}}
   {"name": "scope_counts", "type": "ScopeCountsByClass"}
   {"name": "next_cursor", "type": {"optional": "text"}}
   {"name": "total", "type": {"optional": "number"}}
   {"name": "group_total", "type": "number"}
   {"name": "stub_total", "type": "number"}
   {"name": "edge_total", "type": "number"}
   {"name": "scope_complete", "type": "bool"}
   {"name": "coverage", "type": {"optional": "StudioCoverage"}, "omittable": true}
   {"name": "module_overview", "type": "bool", "omittable": true}
   {"name": "module_total", "type": {"optional": "number"}, "omittable": true}
   {"name": "scope_truncated", "type": "bool", "omittable": true}
   {"name": "declared_uml", "type": {"optional": "DeclaredUml"}, "omittable": true}
```
`StudioItem`, `MapEdge`, `DeclaredUml` and the types they use are declared in full (31 types); `TypeShape` is referenced as `facts.TypeShape`. Findings, not fields: `coarse`, `total` (`int` in Python's type, `null` for a target), the key that `isMapPage` accepts as missing and Python always sends.

## 5. Minimal Core, Eval, Report (slice; full: `examples/minimal`)

```json
{
 "schema": "archkeel-contract-6",
 "id": "core",
 "responsibilities": ["Run one request."],
 "requires": [{
   "component": "eval",
   "rationale": "Fold the part verdicts into the system verdict.",
   "through": ["verification.decide_system"],
   "obligation": "required",
   "uses": [{"type": "Conformity", "members": ["Unknown"]}, {"type": "SystemOutcome", "members": ["status"]}]}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "eval",
 "responsibilities": ["Decide the verdict of each rule and of the run."],
 "requires": [{"component": "contract", "rationale": "Read the typed rules.", "through": []}],
 "provides": [{
   "id": "verification",
   "operations": [{
     "name": "decide_system",
     "signature": {"parameters": [{"name": "parts", "type": {"list": {"tuple": [{"optional": "Conformity"}, {"optional": {"result": ["unit", "text"]}}]}}}], "returns": "SystemOutcome"}},
    {"name": "verify", "lifecycle": "planned"}]},
  {"id": "rules", "operations": [{"name": "shape", "signature": {"parameters": [{"name": "contract", "type": "contract.Contract"}, {"name": "rule", "type": "contract.Rule"}], "returns": "Shape"}}]}],
 "types": [{"kind": "enumeration", "name": "Conformity", "values": ["Pass", "ConditionalPass", "Unknown", "Fail"]},
  {
   "kind": "record",
   "name": "SystemOutcome",
   "fields": [{"name": "status", "type": "Conformity"}, {"name": "parts", "type": {"list": "Conformity"}}, {"name": "scope", "type": {"optional": {"result": ["unit", "text"]}}}]},
  {
   "kind": "record",
   "name": "Shape",
   "fields": [{"name": "kind", "type": "contract.RuleKind"}, {"name": "direction", "type": "Direction"}, {"name": "source", "type": {"list": "text"}}, {"name": "target", "type": {"list": "text"}}]},
  {"kind": "opaque", "name": "Direction"},
  {"kind": "opaque", "name": "Evaluated"},
  {"kind": "opaque", "name": "RunGap"}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "report",
 "responsibilities": ["Render the ruling."],
 "requires": [{"component": "eval", "rationale": "Draw the shape of a rule.", "through": ["rules.shape"], "uses": [{"type": "Shape", "members": ["kind", "direction", "source", "target"]}]},
  {"component": "contract", "rationale": "Name the rule kind of a shape. A type-only grant: no operation is reachable.", "through": []}]}
```

## 6. Named coverage gaps (A16: accepted, not fixed)

| Gap | What the contract cannot say | Evidence | Reported as |
|---|---|---|---|
| **CG1 tag key** | the key that tags a sum on the wire (`kind` on `MapEdge.provenance`, `source_file`; `shape` on `TypeShape`) | `studio-model.ts`, `type-shape.ts:2-47` | enumerations with carrying values; the tag is not declared: a coverage gap |
| **CG2 untagged union** | a union of unlike types (`StudioItem.planned`: `boolean \| string[] \| null`) | `studio-model.ts:17`; Python `explorer_map_nodes.py:27` | opaque `StudioItemPlanned`: a coverage gap |
| **CG3 value constraints** | `limit` 1..200, text up to 4096, the cursor pattern, `scope_complete === (next_cursor === null)`, `items.length <= limit` | `explorer_source.py:35-41,99-103`; `studio-api.ts:355,369-378` | stay in code; the contract does not claim them |
| **CG4 name-to-reply dispatch** | the link from `request("map", …)` to `query(operation="map")` and to the reply type | `studio-api.ts:382`, `explorer_queries.py:305` | a window (a string-driven branch): approved or turned into a door, never described by a type |
Also reported as a GAP: a planned refinement (A14), a declared rejection that the source type does not state, an inferred or unverifiable TypeScript type.

## 7. Validation (numbers)

| Check | Result |
|---|---|
| Structural: Rust reader, schema, `ajv` | **38 valid files, 0 errors**; **52 of 52** violations refused for the stated field and keyword |
| Semantic: reference model | **29 of 29** violations found under the stated code (SM4, SM5 retired; SM18, SM19 new); valid trees 0 errors |
| Compatibility with the earlier freeze `e62b5e7` | 36 valid files: **26** accepted after removing the need list only; **36** after giving every grant an explicit `through` (a human decision for each real grant) |
| Parity with today's Core (old forms) | **97 cases: 88 equal, 8 deliberate** (the new one: an absent `through` is refused), **0 unexplained**; 1,398 real `public` entries fit |
| Example versus source | **79 items: 52 exact, 10 GAP, 0 mismatch**, 14 handles, 3 planned not compared; 5 of 5 negative controls |
| Reachability | the provider adds an operation: narrow grants 7 → 7 and 1 → 1; old default 8 → 9 for both |
| Identity | 10 of 10 checks |

**Not proved (production gaps):** Core refuses marker 6; Model and Eval read no tree; SM14, the obligation check (X9) and the cross-part check do not exist; members, optionality and signatures are not compared with observed use (S8; NOT VERIFIED that the TypeScript collector reports optionality); the Rust written-site route and the D52, R02 measurements were not run; the canonical identity and C1–C7 are not built or established.

## 8. Decisions that remain for the owner

**Grammar (recommend: approve all, then freeze):** A12 corrected (the need list stays removed; allowed, required and observed are separate) · A17 `obligation: required` on a grant · A18 `through` required, no default (breaking; before any production use) · accept the `refines` defect candidate as **not applied** · accept CG1 to CG4 as named coverage gaps (A16).
**New check, needs approval before it enters a cutover:** X9, the obligation clause of `complete_requires`.
**Component:** whether Python and TypeScript define `MapResponse` once as a checked-in schema (Data owner); group B of `REMAINING-DECISIONS.md`.
**Implementation and migration:** each of the 353 flat grants needs an explicit operation list (345 have none) when translated; otherwise as in `IMPLEMENTATION-PLAN.md`.
**Production authorization:** unchanged: O2 before O1.
