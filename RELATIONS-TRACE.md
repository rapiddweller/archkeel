# Why relations are missing in the Studio system view of the real ArchKeel

Facts only. No view change is proposed.

- Tree: `1ae09180f` = `release/5.0` `6e8881267` + Data PR #2476 `df07a77a5` + Studio PR #2470 `603a42321` (a local merge commit; the two merges had no conflict).
- Snapshot: `6071f465…` (REAL), measured with `ARCHKEEL_ALLOW_BUILD=1`. Coverage is incomplete (`coverage.complete = false`).
- Core: `archkeel-core` sha256 `c451d748dd6b17d7…`, engine `1b668a86c5f13762…`. The binary is the one of tree `6ed3083cb`. The native tree of `1ae09180f` has no difference to it (`git diff --stat 6ed3083cb HEAD -- native` is empty), and `--check-build-tree native` exits 0.
- The numbers of this snapshot are not the numbers of the owner. See section 5.

## 1. Where the numbers come from

| Number in the Studio header | Computed in | Meaning |
|---|---|---|
| 86,531 "underlying relations not drawn by the publisher" | `studio/src/whiteboard/relations.ts:91` (`publisherNotDrawn`) from `scope_counts` | Sum of the `count` of the map edge rows with `drawn = false`. It is a **weight** (relation or site count). |
| 50,610 "Outside scope" | `studio/src/whiteboard/relations.ts:90` (`outside`) | Weight of the classes `boundary` + `external` + `untargeted`. |
| "N not drawn by the publisher in this facet" (the owner's 75) | `studio/src/whiteboard/relations.ts:11-30` (`selectRelations`) | A **row count** of map edge rows of the facet kinds with `drawn = false`. |
| "N outside this facet" (the owner's 12) | the same function, `otherFacet` | Row count of map edge rows of the other kinds. |
| "N drawn" | the same function | Rows with `drawn = true` and both ends on the page. |

The map at system scope has **86 edge rows** (`edge_total`). They are the rows of the table `system_map_edge` of the snapshot. Each row aggregates many relations and carries their weight in `count`.
So "75" and "86,510" count different things: rows and weights of the same 86 rows.

## 2. The 86,531 weights, by cause (this snapshot)

Rows = map edge rows. Weight = sum of `count`.

| # | Limit | Class of relations | Rows | Weight | Rule or gap | One example |
|---|---|---|---|---|---|---|
| 1 | Collection | `call` with no target, `resolution = unresolved` | 2 | 46,632 | The collector never recorded a target. Gap kinds in the snapshot: `source_resolution_gap` 1,058; `collection_gap` 1,492. Coverage text: "the collector reports 1491 coverage gaps; 156 of them leave the whole scope unknown". | `part:core → ∅` 43,412; `part:shell → ∅` 3,220 |
| 2 | Collection | `call` with `resolution = resolved` but no target element (`target_definition_id` is null) | 2 | 1,171 | The collector recorded a resolution without a definition element in the snapshot. | `part:core → ∅` 906; `part:shell → ∅` 265 |
| 3 | Collection | `import` with `resolution = unresolved` | 10 | 128 | The collector found no module for the import. | `part:core → open_module:…` |
| 4 | Publication | `import` of an external or builtin package (class `external`) | 58 | 2,679 | `src/archkeel/explorer_map_relations.py:171-176` classes it `external`. `:179-183`: only `internal` and `boundary` edges are `drawn`. | `part:core → open_module:serde_json` 316 |
| 5 | Publication | Relations whose two ends are in the **same part** (`source == target`) | 13 | 35,921 | `src/archkeel/explorer_map_relations.py:181` (`source != target`). The system view shows parts only. | `import part:core → part:core` 19,894 |
| 6 | Presentation | Published as `drawn = true` but not drawn by the Studio | 0 | 0 | `selectRelations` `missingEndpoint` = 0 for every facet. | none |
| | | **Sum of rows 1–6** | **85** | **86,531** | | |
| | | Drawn (the declared interface `core-frame-protocol`, `part:shell → part:core`) | 1 | 1 | | |
| | | Total of the 86 rows | 86 | 86,532 | | |

Row 5 splits by kind: `call` 3,509 (2 rows); `import` 20,772 (3); `import_site` 10,851 (3); `requires` 468 (4); `source_call` 321 (1).
Outside scope: rows 1–4 = 46,632 + 1,171 + 128 + 2,679 = **50,610**. This equals the header value.

### The same 86 rows in the Imports facet (the facet of the owner numbers)

| Part of the facet line | Rows | Cause |
|---|---|---|
| drawn | 0 | no `import` or `import_site` row is `drawn` |
| not drawn by the publisher in this facet | 74 | 58 external (row 4) + 10 unresolved (row 3) + 6 same-part (row 5: 3 `import`, 3 `import_site`) |
| outside this facet | 12 | other kinds: `call` 6, `requires` 4, `source_call` 1, `interface` 1. This is the facet choice of the Studio (presentation). |
| total | 86 | |

All facets, from the script (`drawn / outside this facet / publisher-not-drawn / missingEndpoint`): structure 0/86/0/0; declared 0/82/4/0; imports 0/12/74/0; calls 0/79/7/0; interfaces 1/85/0/0.
The default facet is `interfaces` in this snapshot (`visibleFacet`, `studio/src/app/workspace-state.ts:30`): it is the first facet with a drawn internal edge.

## 3. Relations that never reach the 86 rows (publication, 23,322 weights)

The snapshot holds 109,854 weights in `relation`. The system map holds 86,532. The difference has two exact causes:

| Limit | Relations | Rows | Weight | Rule |
|---|---|---|---|---|
| Publication | `import` rows of kind component (priority 1). Each has an equal module-level `import` row set: 4,352 module rows with weight 20,772. The projection keeps the module rows and drops the component rows to avoid a double count. | 510 | 20,772 | `src/archkeel/explorer_map.py:136-137` (`priority`), `:34-36` (`_SITE_WEIGHT`) |
| Publication | `import_site` rows with a status other than `local` (builtin 1,188; external 1,234; unresolved 128). The matching imports remain as `import` rows (rows 3 and 4 above). | 2,550 | 2,550 | `src/archkeel/explorer_map.py:143` |
| | Sum | | **23,322** | 86,532 + 23,322 = 109,854 |

Control: the equality 20,772 = 20,772 is a fact of the rows, not of one total. The rows are in `data/trace-combined.txt` (`import | component | resolved | 510 | 20772` and `import | module | resolved | 4352 | 20772`).

## 4. Relations that the collector never recorded (not in any count)

| Part | Language | Relation rows in the snapshot | Fact |
|---|---|---|---|
| `core` | rust | call 46,609; import 5,060; import_site 12,051 | `with_calls` 562 of 625 files |
| `shell` | python | call 4,703; source_call 321; import 549; import_site 795 | `with_calls` 56 of 59 files |
| `studio` | typescript | import 313; import_site 555; **no call row** | `facts.calls` is not published for the part |
| `report-explorer` | typescript | **no relation row** (20 files indexed) | no facts of any kind |

The system view cannot show a call of `studio` or any relation of `report-explorer`. The snapshot holds none. This is a collection limit. The absent count is unknown, not zero.
Source: `data/trace-parts.txt`, `data/trace-combined.txt` (`part … files … calls`).

## 5. Which levels mix in the system view

Code that builds the scope:

1. `src/archkeel/explorer_map_layout.py:61-65`: for `parent = system` the page takes every child of `system` of kind `part`, `component` **or** `module`.
2. `src/archkeel/explorer_elements.py:93-101`: a module without an owner component gets the parent `system`.
3. `src/archkeel/explorer_elements.py:104-125`: a file of the Explorer topology without a module record becomes a module with the parent `system` and `ownership: unknown`.
4. The Studio draws what the page holds: `studio/src/app/map-scope.ts` (`loadMapScope`) and `studio/src/whiteboard/MapDiagram.tsx`.

| Snapshot | Elements with parent `system` | Result in the system view |
|---|---|---|
| `6071f465` (this tree) | `part` 4, `module` 0 | four parts only |
| `4497b8c6` (Studio `a2deb2e0b`, the earlier evidence) | `part` 4, `module` 1: `studio.studio.src.inspector.SignatureType.tsx` | the module is drawn beside the parts. Imports facet: **4 drawn · 12 outside · 55 not drawn**, 64,281 not drawn, 48,265 outside scope. |

In this tree the Studio contract owns every module (`STUDIO-ASSIGNMENT-COMPLETE` no longer lists `SignatureType.tsx`), so no module reaches the system level.

## 6. The numbers of the owner

Owner: 4 drawn · 12 outside · 75 not drawn · 86,510 not drawn · 50,600 outside.
This snapshot: 0 · 12 · 74 · 86,531 · 50,610. The earlier snapshot: 4 · 12 · 55 · 64,281 · 48,265.

The owner numbers match neither snapshot. The shape (4 drawn, 12 outside) equals the earlier snapshot, which has one unowned Studio module at system level. The weights (86.5k) equal this tree.
Unknown: which tree produced them. Hypothesis, not proven: a tree with the Data publisher and a Studio module that has no component owner.
How to verify: run the script of section 7 on the snapshot file of the owner.

## 7. Commands

```
# 1. Snapshot (Studio on the real system document; the warm cache did not apply: see README)
ARCHKEEL_ALLOW_BUILD=1 ARCHKEEL_REQUIRE_PREBUILT=1 XDG_CACHE_HOME=<dir> ARCHKEEL_FACTS_CACHE=~/.cache/archkeel/rustc-facts \
  uv run --locked python -m archkeel.cli studio --config docs/architecture/architecture-system.json --no-open --json --port 18852
# 2. Map endpoint, system level
curl -s 'http://127.0.0.1:18852/api/v1/map?parent=system&view=components&limit=200'
# 3. The whole trace (existing query code, no new query): rows, facets, classes, raw relations, coverage
uv run --locked python -I -c "import sys;sys.path[:0]=['src'];sys.argv=['t','<SNAPSHOT.sqlite3>','<ROOT>'];exec(open('<this-branch>/tools/trace_relations.py').read())"
# 4. SQL on the snapshot
sqlite3 -readonly <SNAPSHOT.sqlite3> "select r.kind, s.kind, coalesce(json_extract(r.body,'$.resolution'),'-'), count(*), sum(coalesce(json_extract(r.body,'$.count'),1)) from relation r left join element s on s.id=r.source group by 1,2,3"
sqlite3 -readonly <SNAPSHOT.sqlite3> "select json_extract(body,'$.kind'), json_extract(body,'$.resolution'), count(*), sum(json_extract(body,'$.count')) from system_map_edge group by 1,2"
sqlite3 -readonly <SNAPSHOT.sqlite3> "select kind,count(*) from element where parent='system' group by 1"
```

Files: [tools/trace_relations.py](tools/trace_relations.py), [trace-combined.txt](data/trace-combined.txt), [trace-a2deb2e0b.txt](data/trace-a2deb2e0b.txt), [trace-parts.txt](data/trace-parts.txt).

## 8. Limits of this trace

- Needs no Core change. Rows 1–3 name a collection limit; the cause lies in the Collector (not changed here).
- The cause of the 1,171 "resolved without target" weights (row 2) is not traced to a Collector rule. I only know that `target_definition_id` is null for the rows I read.
- Counts per cause are for one snapshot. The owner snapshot was not available.
- The Studio code was read at `1ae09180f`. The page was not scripted for every facet in the browser; the facet counts come from the same code applied to the endpoint reply (`tools/trace_relations.py`), and the browser header values (86,531 and 50,610) equal them.
