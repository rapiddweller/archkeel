# MAP-PAGE: the real `fetchMapPage` interface in Contract v6 (revision 3)

REVIEW ONLY. Not for merge. This revision applies the owner's corrections: nullable versus absent is resolved (`omittable`), the error model is separated from `result`, source types are separated from proposed refinements, and the field inventory is derived where it can be. **The grammar change is presented for approval; after approval it is frozen again** (`GRAMMAR-FREEZE.md`).
Interface: `fetchMapPage(parent: string, view: string, cursor: string | null, limit: number): Promise<MapResponse>` at `studio/src/studio-api.ts:381`. Only caller: `studio/src/app/map-scope.ts:10`. Types: `studio/src/studio-model.ts`. Python producer: `explorer_queries.py:305-330` (`query`, operation `map`), `explorer_map.py:302-352`, `explorer_map_layout.py:93-99`, `explorer_hierarchy.py:312-323`. Base: `a2deb2e0b`.

## 1. The example (`examples/map-page/`, generator `evidence/scripts/make_map_page.py`, types read from the real TypeScript by `ts_types.py`)

Provider `studio-api`: `async: true`; `returns` is the value of the fulfilled promise; the promise **rejects** with text, stated as `errors`:
```json
{
  "schema": "archkeel-contract-6",
  "id": "studio-api",
  "responsibilities": ["Call the Python shell over HTTP and check the reply (studio/src/studio-api.ts)."],
  "layer": "foundation",
  "provides": [
    {
      "id": "map",
      "operations": [
        {
          "name": "fetchMapPage",
          "binding": "studio.studio.src.studio_x2d_api_x2e_ts:fetchMapPage",
          "async": true,
          "signature": {
            "parameters": [
              {"name": "parent", "type": "text"},
              {"name": "view", "type": "text"},
              {"name": "cursor", "type": {"optional": "text"}},
              {"name": "limit", "type": "number"}
            ],
            "returns": "studio-model.MapResponse"
          },
          "errors": ["Error"]
        }
      ]
    }
  ],
  "types": [{"kind": "record", "name": "Error", "fields": [{"name": "message", "type": "text"}]}],
  "requires": [{"component": "studio-model", "rationale": "Name the map records that the reply carries.", "through": []}]
}
```
Consumer `workspace`: a grant for the operation with `obligation: required` (the workspace must reach the API through it) and a type-only grant for the records, with the members that `map-scope.ts` reads (it also reads `id` of items and edges, `map-scope.ts:31-34`; the earlier "pass-through" reading was wrong):
```json
{
  "schema": "archkeel-contract-6",
  "id": "workspace",
  "responsibilities": ["Hold the workspace state; load a whole map scope page by page (studio/src/app/map-scope.ts)."],
  "layer": "foundation",
  "requires": [
    {
      "component": "studio-api",
      "rationale": "Fetch one page of the map.",
      "through": ["map.fetchMapPage"],
      "obligation": "required"
    },
    {
      "component": "studio-model",
      "rationale": "Name the map records; read the counters, the cursor and the ids of a page (map-scope.ts:14-34).",
      "through": [],
      "uses": [
        {
          "type": "MapResponse",
          "members": [
            "snapshot",
            "total",
            "group_total",
            "stub_total",
            "edge_total",
            "items",
            "groups",
            "stubs",
            "edges",
            "next_cursor",
            "scope_complete"
          ]
        },
        {"type": "StudioItem", "members": ["id"]},
        {"type": "MapEdge", "members": ["id"]}
      ]
    }
  ]
}
```
`MapResponse` (generated from `studio-model.ts:120-141`; `optional<T>` = nullable, `omittable` = the key may be absent):
```json
{"kind": "record", "name": "MapResponse", "binding": "studio.studio.src.studio_x2d_model_x2e_ts:MapResponse", "fields": [
    {"name": "snapshot", "type": "text"},
    {"name": "parent", "type": "text"},
    {"name": "view", "type": "text"},
    {"name": "items", "type": {"list": "StudioItem"}},
    {"name": "groups", "type": {"list": "StudioItem"}},
    {"name": "scope_chain", "type": {"list": "StudioItem"}},
    {"name": "stubs", "type": {"list": "StudioItem"}},
    {"name": "edges", "type": {"list": "MapEdge"}},
    {"name": "scope_counts", "type": "ScopeCountsByClass"},
    {"name": "next_cursor", "type": {"optional": "text"}},
    {"name": "total", "type": {"optional": "number"}},
    {"name": "group_total", "type": "number"},
    {"name": "stub_total", "type": "number"},
    {"name": "edge_total", "type": "number"},
    {"name": "scope_complete", "type": "bool"},
    {"name": "coverage", "type": {"optional": "StudioCoverage"}, "omittable": true},
    {"name": "module_overview", "type": "bool", "omittable": true},
    {"name": "module_total", "type": {"optional": "number"}, "omittable": true},
    {"name": "scope_truncated", "type": "bool", "omittable": true},
    {"name": "declared_uml", "type": {"optional": "DeclaredUml"}, "omittable": true}
]}
```
**Validation:** 7 files; generated schema 0 errors; reference model 0 errors; Rust reader 7 of 7; 31 types declared in `studio-model`; 4 contract-level negative cases (MP01 member not declared → SM15; MP02 rejection written as a returned result together with `errors` → SM7; MP03 `omittable` not a boolean → structural; MP04 unknown parameter type → SM6).

## 2. Field by field (real source quoted)

| Field | Real TypeScript declaration | Real Python reply | TS state | Python state | Contract form |
|---|---|---|---|---|---|
| `snapshot` | `studio/src/studio-model.ts:121` `snapshot: string;` | `src/archkeel/explorer_queries.py:248` `result = {"snapshot": path.stem, "coverage": json.loads(coverage) if coverage else None}` | required | always set | "text" |
| `parent` | `studio/src/studio-model.ts:122` `parent: string;` | `src/archkeel/explorer_map_layout.py:93` `"parent": parent,` | required | always set | "text" |
| `view` | `studio/src/studio-model.ts:123` `view: string;` | `src/archkeel/explorer_map_layout.py:94` `"view": view,` | required | always set | "MapView" |
| `items` | `studio/src/studio-model.ts:124` `items: StudioItem[];` | `src/archkeel/explorer_map.py:329` `"items": layout["items"][offset:end],` | required | always set | {"list": "StudioItem"} |
| `groups` | `studio/src/studio-model.ts:125` `groups: StudioItem[];` | `src/archkeel/explorer_map.py:330` `"groups": layout["groups"][offset:end],` | required | always set | {"list": "StudioItem"} |
| `scope_chain` | `studio/src/studio-model.ts:126` `scope_chain: StudioItem[];` | `src/archkeel/explorer_map.py:337` `"scope_chain": _scope_chain(db, parent),` | required | always set | {"list": "StudioItem"} |
| `stubs` | `studio/src/studio-model.ts:127` `stubs: StudioItem[];` | `src/archkeel/explorer_map.py:331` `"stubs": stubs[offset:end],` | required | always set | {"list": "StudioItem"} |
| `edges` | `studio/src/studio-model.ts:128` `edges: MapEdge[];` | `src/archkeel/explorer_map.py:332` `"edges": edges[offset:end],` | required | always set | {"list": "MapEdge"} |
| `scope_counts` | `studio/src/studio-model.ts:129` `scope_counts: Record<ScopeClass, ScopeCounts>;` | `src/archkeel/explorer_map.py:336` `"scope_counts": counts,` | required | always set | "ScopeCountsByClass" |
| `next_cursor` | `studio/src/studio-model.ts:130` `next_cursor: string \| null;` | `src/archkeel/explorer_map.py:338` `"next_cursor": None if complete else f"{scope}:{end}",` | required, nullable | always set; None on the last page | {"optional": "text"} |
| `total` | `studio/src/studio-model.ts:131` `total: number \| null;` | `src/archkeel/explorer_map_layout.py:99` `"total": len(items),` | required, nullable | always set; None for a target in the modules and hierarchy views (explorer_map.py:344) | {"optional": "number"} |
| `group_total` | `studio/src/studio-model.ts:132` `group_total: number;` | `src/archkeel/explorer_map.py:333` `"group_total": len(layout["groups"]),` | required | always set | "number" |
| `stub_total` | `studio/src/studio-model.ts:133` `stub_total: number;` | `src/archkeel/explorer_map.py:334` `"stub_total": len(stubs),` | required | always set | "number" |
| `edge_total` | `studio/src/studio-model.ts:134` `edge_total: number;` | `src/archkeel/explorer_map.py:335` `"edge_total": len(edges),` | required | always set | "number" |
| `scope_complete` | `studio/src/studio-model.ts:135` `scope_complete: boolean;` | `src/archkeel/explorer_map.py:339` `"scope_complete": complete,` | required | always set | "bool" |
| `coverage` | `studio/src/studio-model.ts:136` `coverage?: StudioCoverage \| null;` | `src/archkeel/explorer_queries.py:248` `result = {"snapshot": path.stem, "coverage": json.loads(coverage) if coverage else None}` | omittable, nullable | always set; an object or None | {"optional": "StudioCoverage"} + `omittable` |
| `module_overview` | `studio/src/studio-model.ts:137` `module_overview?: boolean;` | `src/archkeel/explorer_map_layout.py:95` `"module_overview": overview,` | omittable | always set (both layout paths) | "bool" + `omittable` |
| `module_total` | `studio/src/studio-model.ts:138` `module_total?: number \| null;` | `src/archkeel/explorer_map_layout.py:96` `"module_total": module_total,` | omittable, nullable | always set; int or None | {"optional": "number"} + `omittable` |
| `scope_truncated` | `studio/src/studio-model.ts:139` `scope_truncated?: boolean;` | `src/archkeel/explorer_hierarchy.py:322` `"scope_truncated": False,` | omittable | set only on the module-hierarchy path (`NotRequired` in `_MapLayout`) | "bool" + `omittable` |
| `declared_uml` | `studio/src/studio-model.ts:140` `declared_uml?: DeclaredUml \| null;` | `src/archkeel/explorer_queries.py:330` `scene["declared_uml"] = json.loads(` | omittable, nullable | set only for a target snapshot that has the table | {"optional": "DeclaredUml"} + `omittable` |

Python's own typed reply part, `src/archkeel/explorer_map_nodes.py:44` `class _MapLayout(TypedDict)`: `module_total: int | None` (required, nullable), `coarse: NotRequired[bool]` and `scope_truncated: NotRequired[bool]` (omittable). It is private (leading `_`) and is **not** copied into the contract (SPOT): `MapResponse` is defined once, in `studio-model`.

State kept by the contract for each of the 20 fields: 20 of 20 (type form `optional<T>` = nullable, `omittable` = the key may be absent). Distinct source states: omittable; omittable, nullable; required; required, nullable.



Signature found in source: yes (`studio/src/studio-api.ts:381`). Declared: `async=True`, `errors=['text']`, parameters ['parent', 'view', 'cursor', 'limit'].

| Item | Source | Contract | Comparison |
|---|---|---|---|
| parent | `string` | text | exact (source type) |
| view | `string` | `MapView`, a PROPOSED refinement (`lifecycle: planned`): the four values the server accepts, `explorer_map_layout.py:36` | refinement, **never a match**: reported as GAP / deliberate difference; the real source type is `string` |
| cursor | `string \| null` | `optional<text>` (nullable), required parameter | exact |
| limit | `number` | number | exact (source type; Python accepts 1..200 only, `explorer_source.py:35-41`, not expressible) |
| returns | `Promise<MapResponse>` | `async: true`, `returns: MapResponse` | exact for the value part |
| rejection | `(none in the type: `throw new Error(...)`, `studio-api.ts:22,383`)` | `errors: [text]`: the promise rejects with an `Error` whose message is text; **not** a returned `result` | GAP: the source type states no error |

## 3. Nullable versus absent (decision for approval: `omittable`)

Before: `optional<T>` was the only form, so 7 of the 20 fields collapsed 3 source states. **After:** `optional<T>` means "the value may be null" and keeps that meaning; a new optional boolean `omittable` on a record field and on a parameter means "the key or argument may be absent" (default `false`: it must be given). The four states are kept:

| State | TypeScript | Python | Contract | Fields of `MapResponse` |
|---|---|---|---|---|
| required | `a: T` | always set | `T` | 13 |
| required, nullable | `a: T \| null` | `int \| None`, always set | `optional<T>` | `next_cursor`, `total` |
| omittable | `a?: T` | `NotRequired[T]` | `T` + `omittable` | `module_overview`, `scope_truncated` |
| omittable, nullable | `a?: T \| null` | `NotRequired[T \| None]` | `optional<T>` + `omittable` | `coverage`, `module_total`, `declared_uml` |

Parameter: `cursor: string | null` is a **required, nullable** parameter, `optional<text>`, exact. An omittable parameter such as `cursor?: string` (`fetchEvidence`, `studio-api.ts:194`) would be `text` + `omittable`.
**Corrected grammar, compatibility:** see `CONTRACT-MINIMAL.md` section 8: of the 36 valid files of the earlier freeze, 26 are accepted after removing the need list, 36 after also giving every grant an explicit `through`. `omittable`, `lifecycle` on a grant and `obligation` are additive; the removal and the required `through` are breaking and are made before any production use. Parity with today's reader for the old forms: 97 cases, 88 equal, 8 deliberate differences (the new one: an absent `through`), 0 unexplained.
**Marker:** marker 7 is **not needed if the owner approves before production use**. Reason: no file with marker 6 exists outside review artifacts (`git ls-files` finds `.archkeel.json` only under `fixtures/`, marker 5, and `docs/review/`), Core refuses marker 6, and no reader or writer of marker 6 is built. If any production reader or any committed contract carried marker 6 first, the removal of `required_interfaces` would be a breaking change inside one marker and marker 7 would be required.

## 4. The error model (`errors` versus `result`) and the declared error types

- **`returns: result<T, E>`**: the function **returns** a Rust-style result. A value; the caller inspects it. Example: Eval `decide_run`.
- **`errors: [E, …]`**: the operation **raises or rejects** (allowed only when `returns` is not a `result`, SM7). With `async: true` the promise **rejects** with a value of that type.
`fetchMapPage` does not return a result. The client **rejects with a TypeScript `Error`** whose message is the reply text: on a bad HTTP reply `throw new Error(await response.text())` (`studio-api.ts:22`) and on a reply that fails `isMapPage` `throw new Error("Invalid map reply.")` (`studio-api.ts:383`). The declared rejection type is therefore `Error` (a record with `message: text`, the JavaScript global), **not a bare `text`**. MP02 shows the confusion refused (SM7).
Checked against the real `throw`, `raise` and `reject` sites:

| Operation | Real site | Declared | Before |
|---|---|---|---|
| `studio-api.fetchMapPage` | `throw new Error(…)`, `studio-api.ts:22,383` | `errors: [Error]`, `Error {message: text}` | `text` (imprecise): fixed |
| `shell-http.api_request` (the route) | `self._reply(400, …)`, `self._reply(409, …)`, `core_explorer_http.py:288-293`: a status and a text body, not an exception | `errors: [HttpError]`, `HttpError {status: integer, body: text}` | `text`: fixed |
| `shared-query.query` | `raise ValueError(f"invalid {name}")`, `explorer_source.py:35-41,99-103`; `ValueError("invalid map view")`, `explorer_map_layout.py:36`; `sqlite3.Error` and `OSError` propagate and are caught by the route (`core_explorer_http.py:285-293`) | `errors: [ValueError]` (the raise sites in the source); `sqlite3.Error` and `OSError` are **not** declared: they are not raised by the function's own code | none: added |
| `report-placement.layout.layout` | no `throw` or `reject` in the source of the declaration (`whiteboard/layout.ts:9`); the library's own failures are not stated | none declared: **a coverage gap**, not "no error" | none |
| Eval operations | real `Result` returns (`decide_run`, `verify`) and parameters; no `throw` | `result<…>`; correct | none |
| `useDesignScope`, `derivedInterfaceId` | no `throw` | none | none |
The grammar has no "kind" of error: raising versus rejecting is `async`; rejecting versus returning is `errors` versus `result`.

## 5. Source type versus proposed refinement

`view` is `string` in the source (`studio-model.ts:123`, `studio-api.ts:381`). **The parameter and the field keep the source type `text`.** The four values (`components`, `modules`, `hierarchy`, `contents`) are what the server accepts (`explorer_map_layout.py:36`). They are declared **separately** as the enumeration `MapView` with `lifecycle: planned`: a **proposed refinement**, not applied. Nothing references it, so the reader reports it as a **GAP** (SM19, coverage note: "a proposed declaration that no declaration references yet"); a conformance check never treats it as a match. The same holds for any refinement: the real source type stays in the signature; the refinement is a separate planned declaration.
**Defect candidate, not applied:** the grammar cannot say *which* declaration a planned refinement refines (the link is prose in this document). Smallest change if the owner wants the link in the contract: an optional `refines` key on a planned type naming the source type and the place (`parameter` or `field`). I do not recommend it before a second case shows the need.
Real source types in the example: `parent: string` → `text`, `view: string` → `text`, `cursor: string | null` → `optional<text>`, `limit: number` → `number`, return `MapResponse`. Count fields are `number` as in the source.

## 6. SPOT: what is derived and what is declared (field inventory)

Rule applied: a value that the code, the directories or the measurements already state is **not** declared again. Intent stays; facts are measured.

| Field | Derivable? | Decision | Consumer today | Replacement source |
|---|---|---|---|---|
| `required_interfaces[]` | it **restated the grant** (provider, interface, operations) | **REMOVED** | none in product code; read only by the reference model | allowed access = the grant; required use = `obligation: required` on the grant; observed use = a fact derived from collector facts (never stored) |
| `path`, `parent`, `public`, `packages` | yes | derived, never written (already) | Model ownership (flat), Eval `public` readers | directory tree (containment, ownership) and the derived public set |
| `binding` | yes where unique | derived; written only when not unique | SM14 | collector facts (declared name + language) |
| `decided_by` | yes after O1/O2 | kept as a record until the Git review carries authorization; remove then | flat hygiene (`hygiene_refs.rs:305`), Studio badge; rule heads need it (typed, parity) | protected-branch review record |
| shape of a type, signature, methods | yes (observed shape) | kept **only as authorized shape of an exchanged public type**, compared by S8; never copied for internals: Python's private `_MapLayout` is **not** declared | Studio, Eval (planned) | collector facts (S8 compares) |
| `lifecycle` | partly (absence) | kept: `planned` is intent, absence alone cannot tell "planned" from "forgotten" | `component.rs:57-65` | none |
| `id`, `layer`, `through`, `modules`, `uses`, `constants`, `rules`, `declarations`, `scan`, layout | no | kept (intent, authorization, measuring area, presentation) | see CONTRACT-MINIMAL.md section 1 | – |
No count and no graph property is declared anywhere in the contract. One definition for each data type: `MapResponse` is defined once, in `studio-model`, and referenced by `studio-api` and `workspace`; the Python side does not copy it (it returns `Row`); `TypeShape` is **referenced** as `facts.TypeShape`, not copied (below).

## 7. The records, completed

`StudioItem` (42 fields), `MapEdge` (the 31 fields of `StudioEdge` plus `scope_class`, `origin`, `drawn`; flattened because the contract has no intersection), `DeclaredUml` with `DeclaredEntity` and `DeclaredRelationship`, `StudioCoverage` and the types they use are **declared in full** (generated from the TypeScript, 31 types in `examples/map-page/valid/studio/src/studio-model/.archkeel.json`), because consumers other than `map-scope.ts` read their fields:
- `StudioItem`: `whiteboard/layout.ts` (`layer_rank`), `inspector/index.tsx` and `inspector/ObservedSurfaceModel.ts` (`enum_members`, `visibility_detail`, `returns_shape`), `app/architecture-tree.ts`.
- `MapEdge`: `whiteboard/relations.ts` and `app/workspace-state.ts` (`scope_class`), `inspector/Edge.tsx`, `Relations.tsx`, `Bundle.tsx` (`resolution`).
- `DeclaredUml`: `design/declared-interface.ts`, `whiteboard/index.tsx`, `shell/use-design-scope.ts`.
- `TypeShape` is **not copied**: it mirrors `native/facts/src/type_shape.rs`; the contract references `facts.TypeShape` (here `opaque` in `facts`; its full declaration belongs to FACTS). Readers: `type-shape.ts`, `inspector/index.tsx`, `ObservedSurfaceModel.ts`.

**Source findings (not contract fields):**
- **`coarse`:** Python sends `coarse` on the module-hierarchy path (`explorer_hierarchy.py:321`, `NotRequired[bool]` in `_MapLayout`); `MapResponse` has no field for it. A source disagreement; the contract does not declare it.
- **`total`:** Python's typed part says `int` (`explorer_map_nodes.py:53`), but the value is `None` for a target (`explorer_map.py:344`); TypeScript says `number | null`. The contract follows the value (`optional<number>`, required).
- **Missing key accepted:** TypeScript declares `module_overview?` and `module_total?` omittable, Python always sends them (`explorer_map_layout.py:95-96`, `explorer_hierarchy.py:318-319`). A Python regression that drops them would pass `isMapPage`. With `omittable` the contract now forces the choice.
- **Not expressible, listed:** `StudioItem.planned` is `boolean | string[] | null` (a union of unlike types; Python `NotRequired[bool | list[str] | None]`, `explorer_map_nodes.py:27`): declared as the opaque `StudioItemPlanned`. `MapEdge.provenance` and `MapEdge.source_file` are internally tagged sums (`kind: "observed" | …`): declared as enumerations with carrying values, but the **tag key `kind` is not in the contract** (wire encoding). `TypeShape` is tagged by `shape` the same way. Value constraints (`limit` 1..200, cursor pattern, `scope_complete === (next_cursor === null)`) and the name-to-reply dispatch (`request("map", …)`, a window) stay outside, as before. Smallest change for the tag, **not applied, not requested**: an optional `tag` key on an enumeration. I do not recommend it before a consumer needs it.

## 8. Acceptance cases for `fetchMapPage`

Rules named are those of the real flat Studio contract: `STUDIO-COMPLETE-REQUIRES` (`complete_requires`) and `STUDIO-INTERFACE-BOUNDARY` (`interface_boundary`). **No check implements the operation-level cases today**; the component-level grant check already runs on the flat Studio contract.

| Case | Input | Expected result and reason | Implemented today? |
|---|---|---|---|
| **VALID** | `workspace` calls `fetchMapPage(current.id, view, cursor, 200)` (`map-scope.ts:10`); the grant has `through: ["map.fetchMapPage"]`; it reads only the listed members and `id` of items and edges | `STUDIO-COMPLETE-REQUIRES` PASS; `STUDIO-INTERFACE-BOUNDARY` PASS (the operation is published). Signature conformity: `parent`, `cursor`, `limit`, return type exact; `view` (refinement) and the rejection (`errors`) are **GAPs**, so Eval reports those two items **UNKNOWN** unless the owner approves them as deliberate differences (then CONDITIONAL PASS with the premise id). Never an unqualified PASS for them | rules: yes at component level (flat contract, no `through` match); operation level and conformity: **no** (S5, S6, S8) |
| **UNAUTHORIZED** | `dom` (`studio-dom.ts`, flat component `STUDIO-DOM` with `requires: []`) imports `fetchMapPage` | `STUDIO-COMPLETE-REQUIRES` **FAIL**: violation `Unrequired` with `source_component = dom`, `target_component = studio-api`, `has_grant = false`, `symbol = fetchMapPage`, `cited` (source module, target module, import fact, evidence id of the import site). `STUDIO-INTERFACE-BOUNDARY` stays PASS (the symbol is published). Reason: no grant | component level: **yes** (the flat contract decides it today); with `through` and ports: **no** (S6) |
| **TYPE MISMATCH (a)** | a consumer passes a `number` for `parent` | the TypeScript compiler rejects it (`tsc`). **Stays unsupported by the contract**: no rule kind of the 13 checks call arguments, and AD-3247 refuses a rule that cannot be decided; the contract states the type, `tsc` enforces it | unsupported |
| **TYPE MISMATCH (b)** | a consumer reads `page.coarse`, a member that is not declared | `tsc` rejects it too. In the contract: a `uses` entry that names an undeclared member is refused (SM15, MP01, today, reference model). The observed read of a member that `uses` does not list is a violation of the new rule X6 (**needs the owner's approval**) | contract level: reference model only; observed read: **no** (S8) |
| **MISSING EVIDENCE** | the TypeScript collector publishes no signature for `fetchMapPage` | the signature conformity item is **UNKNOWN** with reason "signature not collected" (a coverage gap), **never PASS**. The grant rules still decide the import edge | **no** (S8 and the collector); the generic gap mechanism (`Reason`, UNKNOWN) exists in Eval |
| **GRANT, no obligation, no use** | `inspector` holds an allowed-only grant to `studio-api` and never calls `fetchMapPage` | fine: allowed, unused; at most an `unused` finding, never a violation | S6 (`unused` finding); unsupported today |
| **OBLIGATION unmet** | `workspace` (`obligation: required` for `studio-api`) stops calling `fetchMapPage` | **FAIL**, a violation of intent; **UNKNOWN** if the collector has a gap for `workspace`; **never PASS** | S6, new clause of `complete_requires` (X9, needs approval); unsupported today |
| **OBSERVED use, no grant** | `dom` imports `fetchMapPage` | **FAIL** `Unrequired` (see UNAUTHORIZED) | component level today; operation level S6 |
| **PROVIDER GAINS AN OPERATION** | `studio-api` adds `fetchOverviewPage`; `workspace`'s `through` lists only `map.fetchMapPage` | the new operation is **not reachable**: a call to it is **FAIL** `Unrequired` until the grant lists it; the existing access stays narrow (`evidence/reachability.json` shows the same on Eval: 8 → 9 operations, grants unchanged at 7 and 1) | measured case: S6; the contract-only part (the grant list unchanged) holds today |

## 9. What the contract says that no reader checks yet

Directory ownership of `studio-api`, `workspace`, `studio-model` (S5; the files sit in `studio/src`, not in folders: O2). The grant `through: ["map.fetchMapPage"]`, the type-only grants and the 13 `uses` members (S6). The explicit bindings (S7; NOT VERIFIED that the TypeScript collector publishes these exports). Field and signature conformity, the refinement of `view`, `async` and `errors` (S8). The link from `fetchMapPage` to `request("map")` to `query(operation="map")`: a window. Value constraints: only in code. Production gaps: `IMPLEMENTATION-PLAN.md` section 8.

## 10. Relationships are derived, not stored (SPOT)

| UML relationship | Derived from | Stored in the contract? |
|---|---|---|
| containment, parent | the directory tree | **no** (`parent`, `path` are refused keys) |
| ownership of code | the directory and the manifests | **no** |
| publication (`publishes`) | the contract's own `provides`, `types`, `constants`, `modules` (the authorized set) | **no** (`publishes` is not a key; the schema refuses it) |
| reference from a signature or field to a type | the type names inside `signature` and `fields` (SM6 resolves them) | **no** (the name inside the signature is the declaration, not a separate edge) |
| observed import, call, relationship, count, graph property | collector facts and Model | **no** |
| intended use (a grant) | – | yes: authorization is **intent** |
Check on all 5 example trees (`evidence/scripts/spot_check.py`, `evidence/spot-check.json`): **0 derived keys** stored, **0 type names declared in two components**. A type is defined once at its owner and referenced as `component.Name`. No `provides` entry only restates a type reference: an operation entry states a callable and its authorized shape. A grant is written by a person as authorization; **no part of this proposal generates a grant, `through` or `uses` from observed imports or reads**. The `uses` lists of the examples were written by reading the cited lines to make a realistic example; in production they are the authorization the architect writes, and the check compares observed use **against** them (S8), never the reverse.

## 11. Exported symbols are an inventory, not the authorized API

The observed public surface is **compared** with the contract's provided interface, never copied into it. Check on Eval (rustdoc of `a2deb2e0b`, root exports against `examples/minimal`):

Derived keys stored in any example file: **0**. Type names declared in two components of one tree: **0**.

Eval, root exports (rustdoc, a2deb2e0b) against the example: functions exported 10, provided 8; types exported 35, provided (current) 35.

| Class | Items | Report |
|---|---|---|
| function exported, **not provided** | `evaluate`, `evaluate_tree` | **observed, unauthorized**: listed as an unprovided export; a use of it is a violation (`PrivateImport`) |
| operation provided, **not exported** | – | a claim without a symbol: FAIL if built (SM14, S7), UNKNOWN if the collector has no export evidence, allowed only with `lifecycle: planned` |
| type exported, **not provided** | `ScopeComplete`, `Verdict` | observed, unauthorized |
| type provided, **not exported** at the crate root | `HygieneRows`, `UnusedItem` | a claim without a root symbol: reported (the type may be reachable only through another item) |

Equal counts do not mean equal sets: 35 types are exported and 35 are provided, but 2 exported types are not provided and 2 provided types are not exported at the crate root. The existing rule kind `unused_public` asks a different question (a public item with no user) and does not copy anything. No rule and no example generates the provided list from the export list.

## 12. TypeScript evidence assumed by the examples

A checker must treat these differently (the evidence classes exist in FACTS `TypeShape`: `Unannotated`, `Annotated`, `Named` with `Binding` builtin, defined, imported or unproven; `studio/src/type-shape.ts:2-47`).

| TypeScript symbol | The contract assumes | Evidence the checker needs | Checker result without it |
|---|---|---|---|
| `fetchMapPage` parameters (`studio-api.ts:381`) | `text`, `MapView` (refinement), `optional<text>`, `number` | **written annotation**, resolved builtins | exact; the refinement is a GAP |
| `fetchMapPage` result | `MapResponse` | **written annotation** `Promise<MapResponse>`; named type, **import resolved** (`studio-model.ts`) | exact |
| rejection (`errors: [text]`) | text | none: a `throw` is not in the type | GAP |
| the 20 fields of `MapResponse` | as declared | **written annotations** in an interface (`studio-model.ts:120-141`); `TypeShape` imported from `type-shape.js`, resolved | exact (optionality needs the collector to report `?` and `\| null`: NOT VERIFIED) |
| `useDesignScope` result (`use-design-scope.ts:16`) | opaque `DesignScope` | **compiler-inferred** (no written return type) | UNKNOWN unless compiler evidence exists |
| `derivedInterfaceId` result | `text` | written alias `DerivedInterfaceId` (template-literal type), resolved but not equal to `string` | refinement GAP |
| `layout` (`whiteboard/layout.ts:9`) | `async`, `ElkNode` to `ElkNode` | written, in a global `Window` interface; `ElkNode` from the external package `elkjs`: **unresolved to a contract component** | name only: GAP on identity |
| `request` (client side of `api_request`) | reply `Row`, rejection `text` | written but `Promise<unknown>` | GAP |
The grammar can already say this: the contract states the type the architect authorizes; the **evidence class belongs to the observation**, so no field or rule is added and this is **not a defect candidate**. The Data owner's open decision (written annotation versus compiler-inferred type) changes only the checker's evidence policy: a written, resolved type is compared exactly; a written but unresolved type is compared by name; an inferred type is compared only when compiler evidence exists, otherwise UNKNOWN; no evidence is UNKNOWN, never PASS.
