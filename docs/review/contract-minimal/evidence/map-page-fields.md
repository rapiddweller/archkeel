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
