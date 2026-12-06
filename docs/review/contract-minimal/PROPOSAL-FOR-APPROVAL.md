# PROPOSAL-FOR-APPROVAL: contract grammar `archkeel-contract-6`, corrected (revision 7)

REVIEW ONLY. Not for merge. No production code. **For explicit owner approval; after approval the grammar is frozen again** (`GRAMMAR-FREEZE.md`). Details: `MAP-PAGE.md` (the real `fetchMapPage`), `CONTRACT-MINIMAL.md`, `ENFORCEMENT-MATRIX.md`.

## 1. What the corrected grammar changes

1. **`omittable`** (new, optional boolean on a record field and on a parameter): the key or argument may be absent. `optional<T>` keeps its meaning: the value may be null. Four source states are kept (required; required, nullable; omittable; omittable, nullable).
2. **`required_interfaces` is removed** (SPOT): a need is derivable from observed use. The measured replacement is `complete_requires` against the grants (S6); an intended use not yet in code is a grant with the new optional `lifecycle: planned`.
3. **Error model:** `errors` = the operation raises or (with `async`) rejects; `result<T,E>` = it returns a Rust-style result. They are not mixed (SM7). `fetchMapPage` rejects: `returns: MapResponse`, `errors: [text]`.
4. **Source type versus refinement:** a type that the source does not state carries `lifecycle: planned` (`MapView` for the source type `string`); a check reports it as a refinement (GAP), never a match.
5. Nothing else changes. **Marker:** no new marker if you approve before any production use (no marker-6 file exists outside review artifacts; Core refuses marker 6). If a reader or a committed contract used marker 6 first, the removal needs marker 7.

## 2. Final field inventory

S structural (Rust reader, generated schema) · M semantic (reference model; product: Core) · C Core with collected facts · E Eval (not built). Core reads none of it today.

| Field | Purpose | Owner | Consumer | Required | Derivable? | Enforcement |
|---|---|---|---|---|---|---|
| `schema`, `id`, `responsibilities` | marker; slug id (not tied to the folder); duties | author | Core, all references | required | no (`id` independent by decision) | S, M |
| `forbidden_responsibilities` | duties the component must not take (free text) | author | display | optional | no (intent) | S; not enforced |
| `decided_by` | role word (a record, not proof) | author | flat hygiene, Studio badge | optional | **yes, after O1/O2** (Git review record); kept until then | S |
| `layer` | layer name | author | `layer_order` | optional | no (intent) | S, M |
| `lifecycle: planned` (component, operation, type, constant, **grant**) | declared or intended, not yet in code | author | `component.rs:57-65`, interface lifecycle | optional | partly (absence); `planned` is intent | S, M |
| operation: `name`, `signature`, `errors`, `binding`, `async` | an authorized callable and its shape | provider | consumers, Eval | `name` | shape: yes (observed), kept as the authorized shape of exchanged public items only; `binding`: yes where unique | S, M, C, E |
| parameter / record field: `name`, `type`, **`omittable`** | one argument or member | provider | consumers | `name`, `type` | as shape | S, M |
| `types[]`: `record` / `enumeration` (variants carry typed fields) / `opaque`; `methods[]` (= operation model) | authorized data types, defined once, referenced elsewhere | provider | consumers | optional | as shape | S, M, E |
| `constants[]`, `modules[]` | authorized values; whole-module ports | provider | consumers | optional | no (authorization) | S, M, C |
| `requires[]` (one per provider): `through` (`[]` = type-only), `modules`, `uses`, `lifecycle` | what a consumer may use | consumer | Eval (`complete_requires`, `interface_boundary`) | optional | no (authorization) | S, M, E |
| ~~`required_interfaces[]`~~ | removed | – | none in product | – | **yes** (observed use) | – |
| `scan`: language, roots, namespace (any string), tsconfig | measuring area; root only, one language | author | collector | optional | no | S |
| `rules[]`, `declarations` | the 13 rule kinds typed; window approvals, premises, budgets | author | Eval | optional (root) | no | S |
| `.archkeel.layout.json` | box positions | Studio | Studio | optional | no | S, M |
| (never written) `path`, `parent`, `public`, `packages` | containment, ownership, public set | – | Model, Eval | – | **yes**: directories and measured facts | – |

Access: a grant lets a consumer name and pass the provider's types and authorizes **no member** unless `uses` lists it. `through` narrows operations only; a port never bypasses a restricted `through`. Identities: the authorization identity (content + relative paths + directory ownership; layout outside) is bound by the Git review; the document revision (every byte, layout inside) is checked by the writer.

## 2b. Intent in the contract, facts derived by the reader

| The contract states (intent, written by a person) | The reader derives from directories and facts (never stored) |
|---|---|
| `id`, `responsibilities`, `forbidden_responsibilities`, `layer`, `lifecycle` | containment and parent (directories); ownership (directories, manifests) |
| the authorized provided interface: `provides`, `types`, `constants`, `modules`, with `methods`, `signature`, `omittable`, `errors`, `async` | the observed public surface (exports, an **inventory**), publication edges, type-reference edges (from the signatures), call and import graphs, relationships, counts |
| grants: `requires`, `through`, `modules`, `uses`, `lifecycle` | observed use; unused grants; observed consumers |
| `scan`, `rules`, `declarations`, layout | bindings where unique (`binding` is written only when not) |
The observed surface is **compared** with the provided interface: an export that is not provided is reported as **observed, unauthorized** (a use of it is a `PrivateImport` violation); a provided operation without an exported symbol is a claim without a symbol (**FAIL** if built, UNKNOWN if the collector has no export evidence, allowed with `lifecycle: planned`). On Eval: 10 functions exported, 8 provided (`evaluate`, `evaluate_tree` are exported and not provided); 35 types exported and 35 provided, but not the same 35 (`ScopeComplete`, `Verdict` not provided; `HygieneRows`, `UnusedItem` provided, not exported at the crate root). Nothing is copied from the export list into the contract (`MAP-PAGE.md` sections 10 and 11). TypeScript evidence assumed by each example symbol (written annotation, compiler-inferred, resolved or not) is in `MAP-PAGE.md` section 12; the grammar needs no field for it.

## 3. The real `fetchMapPage` (full: `MAP-PAGE.md`, `examples/map-page/`)

`studio-api` provides it; the promise rejects with text:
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
      "parameters": [{"name": "parent", "type": "text"}, {"name": "view", "type": "studio-model.MapView"}, {"name": "cursor", "type": {"optional": "text"}}, {"name": "limit", "type": "number"}],
      "returns": "studio-model.MapResponse"},
     "errors": ["text"]}]}],
 "requires": [{"component": "studio-model", "rationale": "Name the map records that the reply carries.", "through": []}]}
```
`workspace` consumes it: a grant for the operation, a type-only grant for the records, with the members that `map-scope.ts` reads:
```json
{
 "schema": "archkeel-contract-6",
 "id": "workspace",
 "responsibilities": ["Hold the workspace state; load a whole map scope page by page (studio/src/app/map-scope.ts)."],
 "layer": "foundation",
 "requires": [{"component": "studio-api", "rationale": "Fetch one page of the map.", "through": ["map.fetchMapPage"]},
  {
   "component": "studio-model",
   "rationale": "Name the map records; read the counters, the cursor and the ids of a page (map-scope.ts:14-34).",
   "through": [],
   "uses": [{"type": "MapResponse", "members": ["snapshot", "total", "group_total", "stub_total", "edge_total", "items", "groups", "stubs", "edges", "next_cursor", "scope_complete"]},
    {"type": "StudioItem", "members": ["id"]},
    {"type": "MapEdge", "members": ["id"]}]}]}
```
`MapResponse`, generated from `studio-model.ts:120-141` (20 fields, all four states):
```json
   {"name": "snapshot", "type": "text"}
   {"name": "parent", "type": "text"}
   {"name": "view", "type": "MapView"}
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
`StudioItem`, `MapEdge`, `DeclaredUml` and the types they use are declared in full (31 types, read from the TypeScript); `TypeShape` is referenced as `facts.TypeShape`, not copied. `view` is the source type `string`; `MapView` (four values) is a **proposed refinement** (`lifecycle: planned`). Findings, not fields: `coarse` (sent by Python, no TypeScript field), `total` (`int` in Python's type, `null` for a target), a missing key that `isMapPage` accepts but Python always sends.

## 4. Minimal Core, Eval, Report (slice; full: `examples/minimal`)

```json
{
 "schema": "archkeel-contract-6",
 "id": "core",
 "responsibilities": ["Run one request."],
 "requires": [{
   "component": "eval",
   "rationale": "Fold the part verdicts into the system verdict.",
   "through": ["verification.decide_system"],
   "uses": [{"type": "Conformity", "members": ["Unknown"]}, {"type": "SystemOutcome", "members": ["status"]}]}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "eval",
 "responsibilities": ["Decide the verdict of each rule and of the run."],
 "requires": [{"component": "contract", "rationale": "Read the typed rules."}],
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

## 5. Acceptance cases for `fetchMapPage` (`MAP-PAGE.md` section 8)

| Case | Expected | Implemented today? |
|---|---|---|
| VALID: `workspace` with its grant | `STUDIO-COMPLETE-REQUIRES` PASS, `STUDIO-INTERFACE-BOUNDARY` PASS; `view` and the rejection are GAPs: UNKNOWN unless approved as deliberate differences | component level yes (flat); operation level, conformity: no (S5–S8) |
| UNAUTHORIZED: `dom` imports `fetchMapPage` | `STUDIO-COMPLETE-REQUIRES` FAIL, violation `Unrequired` (`dom` → `studio-api`, `has_grant = false`, symbol, import evidence) | component level yes; with `through` and ports: no (S6) |
| TYPE MISMATCH: `number` for `parent`; a read of `coarse` | the first stays with `tsc` (unsupported by the 13 rule kinds); the second: `uses` check (SM15 today in the reference model; observed read needs S8 and approval of X6) | unsupported / S8 |
| MISSING EVIDENCE: no signature collected | UNKNOWN with the reason, never PASS | no (S8, collector) |

## 6. Validation (numbers)

| Check | Result |
|---|---|
| Structural: Rust reader, schema, `ajv` | **38 valid files, 0 errors**; **49 of 49** violations refused for the stated field and keyword |
| Semantic: reference model SM1 to SM17 (SM4, SM5 retired) | **28 of 28** violations found under the stated code; valid trees 0 errors; 3 coverage notes in `examples/minimal` |
| Compatibility with the frozen grammar | the 36 valid files of `e62b5e7`, minus the removed key: **36 of 36** accepted (new schema, new Rust reader) |
| Parity with today's Core (old forms unchanged) | **96 cases: 88 equal, 7 deliberate, 0 unexplained**; 1,398 real `public` entries fit |
| Example versus source | **79 items: 52 exact, 10 GAP, 0 mismatch**, 14 handles, 3 planned not compared; 5 of 5 negative controls; the `MapResponse` table quotes the TypeScript and the Python for each of the 20 fields |
| Identity | 10 of 10 checks |

**Not proved (production gaps):** Core refuses marker 6; Model and Eval read no tree; SM14 and the cross-part check do not exist; members, optionality and signatures are not compared with observed use (S8; NOT VERIFIED that the TypeScript collector reports optionality); the Rust written-site route and the D52, R02 measurements were not run; the canonical identity and C1–C7 are not built or established.

## 7. Decisions for the owner

**Grammar (approve together, then freeze):** (1) `omittable`; (2) remove `required_interfaces` and add `lifecycle` on a grant; (3) the error model as stated; (4) a refinement is `lifecycle: planned`; (5) no marker 7, because nothing uses marker 6 yet; (6) accept the findings that are **not** fixed by the grammar: the tag key of a tagged sum, an untagged union of unlike types, value constraints, the name-to-reply dispatch (a window). **Recommend: approve all six.** Optional, I do not recommend yet: a `tag` key on an enumeration.
**Component:** whether Python and TypeScript should define `MapResponse` once as a checked-in schema (the Data owner's proposal, `schema/studio-map-page.schema.json`) and reference it from the contract; fix `total`/`coarse`/optional-key disagreements in the sources; the rest of `REMAINING-DECISIONS.md` group B.
**Implementation and migration:** unchanged (`IMPLEMENTATION-PLAN.md`).
**Production authorization:** unchanged: O2 before O1.
