# MAP-PAGE: the first real Studio interface in Contract v6

REVIEW ONLY. Not for merge. The frozen grammar is **not changed**. One distinction is lost (section 3, L1); the smallest change is stated and waits for the owner's approval.
Interface: `fetchMapPage(parent: string, view: string, cursor: string | null, limit: number): Promise<MapResponse>` at `studio/src/studio-api.ts:381`. Only caller: `studio/src/app/map-scope.ts:10` (`fetchMapPage(current.id, view, cursor, 200)`). `MapResponse` is declared at `studio/src/studio-model.ts:120-141`. Python producer: `explorer_queries.py` (`query`, operation `map`, lines 305-330) and `explorer_map.py:302-352` (`_map_view`), `explorer_map_layout.py:93-99`, `explorer_hierarchy.py:312-323`, typed part `explorer_map_nodes.py:44` (`_MapLayout`). Base: integration commit `a2deb2e0b`.

## 1. The v6 example (`examples/map-page/`, generator `evidence/scripts/make_map_page.py`)

Four nodes: `studio-model` (the types, as in the flat contract the types live in `studio-model.ts`), `studio-api` (provider), `workspace` (consumer: `map-scope.ts` is in `studio/src/app`), and `shared-query` (the Python side). Folder names are illustrative: `studio-api.ts` and `studio-model.ts` sit beside other files in `studio/src` today (an ownership decision, O2 in the plan).

Provider `studio-api` (operation, parameters, result, `async`):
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
              {"name": "view", "type": "studio-model.MapView"},
              {"name": "cursor", "type": {"optional": "text"}},
              {"name": "limit", "type": "integer"}
            ],
            "returns": {"result": ["studio-model.MapResponse", "text"]}
          }
        }
      ]
    }
  ],
  "requires": [{"component": "studio-model", "rationale": "Name the map records that the reply carries."}]
}
```
Consumer `workspace`: a grant for the operation (`through`), a **type-only** grant for the types (`through: []`) with the members that `map-scope.ts` reads:
```json
{
  "schema": "archkeel-contract-6",
  "id": "workspace",
  "responsibilities": ["Hold the workspace state; load a whole map scope page by page (studio/src/app/map-scope.ts)."],
  "layer": "foundation",
  "requires": [
    {"component": "studio-api", "rationale": "Fetch one page of the map.", "through": ["map.fetchMapPage"]},
    {
      "component": "studio-model",
      "rationale": "Name the map records; read the counters and the cursor of a page.",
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
        }
      ]
    }
  ],
  "required_interfaces": [
    {
      "provider": "studio-api",
      "interface": "map",
      "operations": ["fetchMapPage"],
      "rationale": "The scope loader fetches pages of 200 until the cursor is null."
    }
  ]
}
```
Type `MapResponse` in `studio-model` (fields in TypeScript order; `optional` is the only form for "may be null or missing"):
```json
{"kind": "record", "name": "MapResponse", "binding": "studio.studio.src.studio_x2d_model_x2e_ts:MapResponse", "fields": [
    {"name": "snapshot", "type": "text"},
    {"name": "parent", "type": "text"},
    {"name": "view", "type": "MapView"},
    {"name": "items", "type": {"list": "StudioItem"}},
    {"name": "groups", "type": {"list": "StudioItem"}},
    {"name": "scope_chain", "type": {"list": "StudioItem"}},
    {"name": "stubs", "type": {"list": "StudioItem"}},
    {"name": "edges", "type": {"list": "MapEdge"}},
    {"name": "scope_counts", "type": "ScopeCountsByClass"},
    {"name": "next_cursor", "type": {"optional": "text"}},
    {"name": "total", "type": {"optional": "integer"}},
    {"name": "group_total", "type": "integer"},
    {"name": "stub_total", "type": "integer"},
    {"name": "edge_total", "type": "integer"},
    {"name": "scope_complete", "type": "bool"},
    {"name": "coverage", "type": {"optional": "StudioCoverage"}},
    {"name": "module_overview", "type": {"optional": "bool"}},
    {"name": "module_total", "type": {"optional": "integer"}},
    {"name": "scope_truncated", "type": {"optional": "bool"}},
    {"name": "declared_uml", "type": {"optional": "DeclaredUml"}}
]}
```
The Python producer's typed reply part (`_MapLayout`) in `shared-query`:
```json
{"kind": "record", "name": "MapLayout", "fields": [
    {"name": "parent", "type": "text"},
    {"name": "view", "type": "text"},
    {"name": "module_overview", "type": "bool"},
    {"name": "module_total", "type": {"optional": "integer"}},
    {"name": "items", "type": {"list": "MapNode"}},
    {"name": "groups", "type": {"list": "MapNode"}},
    {"name": "total", "type": "integer"},
    {"name": "coarse", "type": {"optional": "bool"}},
    {"name": "scope_truncated", "type": {"optional": "bool"}}
]}
```
`studio-model` also declares: `MapView` (enumeration, 4 values), `ScopeCounts` and `ScopeCountsByClass` (nested records), `StudioCoverage` with `CoveragePart`, `CoverageFacts`, `EntryPoints`, `StudioEntryPoint`, `EntryBasis`, `EntryEvidence`, `ExternalImports` (nested records, arrays, one map), and three `opaque` types: `StudioItem` (42 fields), `MapEdge` (`StudioEdge & {…}`, 34 fields) and `DeclaredUml` (3 records). `map-scope.ts` only pushes and counts them, so for **this consumer** they are handles; other consumers (renderers) read their fields and would need the declarations (stated limit, not a hidden one).
**Validation:** 5 files; generated schema 0 errors; reference model 0 errors and 0 coverage notes; Rust reader 5 of 5 (`examples/map-page/RESULTS.json`).

## 2. Field by field (real source quoted)

| Field | Real TypeScript declaration | Real Python reply | TS state | Python state | Contract form |
|---|---|---|---|---|---|
| `snapshot` | `studio/src/studio-model.ts:121` `snapshot: string;` | `src/archkeel/explorer_queries.py:245` `return {"snapshot": path.stem, "status": "not_available", "reason": "no verification"}` | required | always set | plain type |
| `parent` | `studio/src/studio-model.ts:122` `parent: string;` | `src/archkeel/explorer_map_layout.py:93` `"parent": parent,` | required | always set | plain type |
| `view` | `studio/src/studio-model.ts:123` `view: string;` | `src/archkeel/explorer_map_layout.py:94` `"view": view,` | required | always set | plain type |
| `items` | `studio/src/studio-model.ts:124` `items: StudioItem[];` | `src/archkeel/explorer_map.py:329` `"items": layout["items"][offset:end],` | required | always set | plain type |
| `groups` | `studio/src/studio-model.ts:125` `groups: StudioItem[];` | `src/archkeel/explorer_map.py:330` `"groups": layout["groups"][offset:end],` | required | always set | plain type |
| `scope_chain` | `studio/src/studio-model.ts:126` `scope_chain: StudioItem[];` | `src/archkeel/explorer_map.py:337` `"scope_chain": _scope_chain(db, parent),` | required | always set | plain type |
| `stubs` | `studio/src/studio-model.ts:127` `stubs: StudioItem[];` | `src/archkeel/explorer_map.py:331` `"stubs": stubs[offset:end],` | required | always set | plain type |
| `edges` | `studio/src/studio-model.ts:128` `edges: MapEdge[];` | `src/archkeel/explorer_map.py:332` `"edges": edges[offset:end],` | required | always set | plain type |
| `scope_counts` | `studio/src/studio-model.ts:129` `scope_counts: Record<ScopeClass, ScopeCounts>;` | `src/archkeel/explorer_map.py:336` `"scope_counts": counts,` | required | always set | plain type |
| `next_cursor` | `studio/src/studio-model.ts:130` `next_cursor: string \| null;` | `src/archkeel/explorer_map.py:338` `"next_cursor": None if complete else f"{scope}:{end}",` | required, nullable | always set; None on the last page | optional<…> |
| `total` | `studio/src/studio-model.ts:131` `total: number \| null;` | `src/archkeel/explorer_map_layout.py:99` `"total": len(items),` | required, nullable | always set; None for a target in the modules and hierarchy views (explorer_map.py:344) | optional<…> |
| `group_total` | `studio/src/studio-model.ts:132` `group_total: number;` | `src/archkeel/explorer_map.py:333` `"group_total": len(layout["groups"]),` | required | always set | plain type |
| `stub_total` | `studio/src/studio-model.ts:133` `stub_total: number;` | `src/archkeel/explorer_map.py:334` `"stub_total": len(stubs),` | required | always set | plain type |
| `edge_total` | `studio/src/studio-model.ts:134` `edge_total: number;` | `src/archkeel/explorer_map.py:335` `"edge_total": len(edges),` | required | always set | plain type |
| `scope_complete` | `studio/src/studio-model.ts:135` `scope_complete: boolean;` | `src/archkeel/explorer_map.py:339` `"scope_complete": complete,` | required | always set | plain type |
| `coverage` | `studio/src/studio-model.ts:136` `coverage?: StudioCoverage \| null;` | `src/archkeel/explorer_queries.py:248` `result = {"snapshot": path.stem, "coverage": json.loads(coverage) if coverage else None}` | omittable, nullable | always set; an object or None | optional<…> |
| `module_overview` | `studio/src/studio-model.ts:137` `module_overview?: boolean;` | `src/archkeel/explorer_map_layout.py:95` `"module_overview": overview,` | omittable | always set (both layout paths) | optional<…> |
| `module_total` | `studio/src/studio-model.ts:138` `module_total?: number \| null;` | `src/archkeel/explorer_map_layout.py:96` `"module_total": module_total,` | omittable, nullable | always set; int or None | optional<…> |
| `scope_truncated` | `studio/src/studio-model.ts:139` `scope_truncated?: boolean;` | `src/archkeel/explorer_hierarchy.py:322` `"scope_truncated": False,` | omittable | set only on the module-hierarchy path (`NotRequired` in `_MapLayout`) | optional<…> |
| `declared_uml` | `studio/src/studio-model.ts:140` `declared_uml?: DeclaredUml \| null;` | `src/archkeel/explorer_queries.py:330` `scene["declared_uml"] = json.loads(` | omittable, nullable | set only for a target snapshot that has the table | optional<…> |

Python's own typed reply part, `src/archkeel/explorer_map_nodes.py:44` `class _MapLayout(TypedDict)`: `module_total` required, nullable (`int | None`); `coarse` omittable (`NotRequired[bool]`); `scope_truncated` omittable (`NotRequired[bool]`).

Fields written as `optional<…>` in the contract: 7 of 20; they carry 3 different states (omittable; omittable, nullable; required, nullable).



Signature found in source: yes (`studio/src/studio-api.ts:381`). Declared: `async=True`, parameters ['parent', 'view', 'cursor', 'limit'].

| Item | Source | Contract | Comparison |
|---|---|---|---|
| parent | `string` | text | exact |
| view | `string` | MapView (enumeration of 4 values, `explorer_map_layout.py:36`) | GAP: the source type is `string`; the closed set is a refinement that no source type states |
| cursor | `string \| null` | optional<text> | exact (required parameter, may be null) |
| limit | `number` | integer | exact |
| returns | `Promise<MapResponse>` | async + result<MapResponse, text> | GAP: the value part and `async` match; the error element is not in the source type (the client throws `Error(text)`, `studio-api.ts:22,383`) |

## 3. The distinctions

| Distinction | Result | Evidence |
|---|---|---|
| **L1** field **absent** versus present but **nullable** | **LOST** | below |
| optional versus nullable **parameter** | partly: required-nullable is kept; omittable is lost (same cause L1) | `cursor: string \| null` is required and nullable → `optional<text>`, exact. An omittable parameter, `cursor?: string` (`fetchEvidence`, `studio-api.ts:194`) or `cursor?: string \| null` (`fetchAggregate`, `:391`), has the same contract form |
| `Promise` result | kept: `async: true`; `returns` is the reply value | `studio-api.ts:381`; plain `text` for `parent` |
| error path | kept without a separate list: `returns: result<MapResponse, text>`. Two rejection causes, one form: a bad HTTP reply (`throw new Error(await response.text())`, `studio-api.ts:22`; Python `ValueError` → 400 `Explorer map: invalid map view.`, `core_explorer_http.py:288`) and a reply that fails `isMapPage` (`throw new Error("Invalid map reply.")`, `studio-api.ts:383`) | the source type `Promise<MapResponse>` has no error, so the comparison reports a **GAP**, never a match |
| enumeration `view` | kept: `MapView` with the 4 values that the server accepts (`explorer_map_layout.py:36`: `{"components","modules","hierarchy","contents"}`, else `ValueError("invalid map view")`) | the source type is `string`: GAP (a refinement that no TypeScript type states) |
| arrays, nested records, maps | kept: `list`, record in record in record (`StudioCoverage` → `CoveragePart` → `CoverageFacts`), `map<text, integer>` | `studio-model.ts:93-101` (`StudioCoverage`) |
| `Record<ScopeClass, ScopeCounts>` | kept **exactly** by a record with the 4 keys (all required: `isMapPage` checks all four, `studio-api.ts:365-367`); `map<…>` would say "any subset", so the record is the right form | no change needed |
| intersection `MapEdge = StudioEdge & {…}`, inline anonymous records | expressible by flattening and naming; costs duplicated fields; no semantic loss | `studio-model.ts` `MapEdge`, `StudioCoverage.parts` |
| **L2** value constraints: `limit` in 1..200, text up to 4096, cursor `^[0-9a-f]{64}:[0-9]+$`, cross-field `scope_complete === (next_cursor === null)`, `items.length <= limit` | **not expressible**; stay in code | `explorer_source.py:35-41,99-103`; `studio-api.ts:355,369-378` |
| **L3** the operation name selects the reply type | not declarable: `request("map", …)` and `query(…, operation="map", …)` dispatch on a string; by the model that is a **window** (a string-driven branch), approved or turned into a door, not described by a type | `studio-api.ts:382`, `explorer_queries.py:305` |

### L1: the lost distinction (defect candidate; nothing changed)

- **What is lost:** the contract writes "the key may be absent" and "the value may be null" in one form, `optional<T>`. The sources keep four states: required; required but nullable; omittable; omittable and nullable.
- **Fields in `MapResponse` (7 of 20 use `optional`, 3 different states):** `next_cursor` and `total` are **required, nullable** (Python always sets them: `explorer_map.py:338`, `explorer_map_layout.py:99`; TS `string | null`, `number | null`). `module_overview` and `scope_truncated` are **omittable** (TS `?:`). `coverage`, `module_total` and `declared_uml` are **omittable and nullable** (TS `?: … | null`). Python has the same four states in its own type: `_MapLayout.module_total: int | None` (required, nullable) versus `coarse: NotRequired[bool]` and `scope_truncated: NotRequired[bool]` (`explorer_map_nodes.py:44`). In the contract both read `optional<…>`.
- **Why it matters:** the client rejects a reply whose `next_cursor` is absent but accepts a reply without `module_overview`. The contract cannot tell the two apart, so a check could not either. It also hides a source disagreement: TypeScript declares `module_overview?` and `module_total?` omittable, but Python always sets them (`explorer_map_layout.py:95-96`, `explorer_hierarchy.py:318-319`); Python also sends `coarse` (`explorer_hierarchy.py:321`), which `MapResponse` does not declare.
- **Smallest grammar change (not applied):** one optional boolean `omittable` on a record field and on a parameter (default `false`: the key or argument must be present). `optional<T>` keeps its meaning "the value may be null". Mapping: TypeScript `?` ↔ `omittable`, `| null` ↔ `optional`; Python `NotRequired` ↔ `omittable`, `| None` ↔ `optional`. One key, two places, no new type form. It changes hashed files (`contract.schema.json`, the Rust reader types, the examples), so it needs a recorded decision and the owner's approval (`GRAMMAR-FREEZE.md` section 3). Without it S8 can report only a GAP for each of these 7 fields.

## 4. Expressed in the contract but checked by no reader yet

| Part of the example | Needs | Today |
|---|---|---|
| Directory ownership of `studio-api`, `workspace`, `studio-model` | S5 (Model) and the ownership decision O2: the files sit in `studio/src`, not in folders | not checked |
| Grant with `through: ["map.fetchMapPage"]`; the type-only grant `through: []`; the need | S6 (Eval): the TypeScript import of `studio-api` by `map-scope.ts`, and the type import of `studio-model` | not checked |
| `uses` of `MapResponse` (11 members read by `map-scope.ts`) | S6 and the type comparison S8: observed member use against `uses` | not checked; `map-scope.ts` also builds `{...scope, next_cursor: null, scope_complete: true}` |
| Explicit bindings (`fetchMapPage`, the types) | S7 (SM14): the collector must see the TypeScript exports | NOT VERIFIED that the TypeScript collector publishes them |
| Signature and field types against the source | S8: `parent`, `cursor`, `limit` exact; `view` and the result are GAPs; fields exact only for the 13 non-optional ones, the 7 `optional` fields are GAPs until L1 is decided | partly: `evidence/map-page-fields.md` is a text comparison, not S8 |
| `async` and the error element | S8: the source has `Promise<MapResponse>` and no error | GAP |
| The link from `fetchMapPage` to `request("map")` to Python `query(operation="map")` | not declarable (L3): a window | coverage gap |
| Value constraints and cross-field invariants (L2) | no reader can check them; they stay in `isMapPage` and `_number`, `_text` | in code only |

Production gaps stay as in `IMPLEMENTATION-PLAN.md` section 8.
