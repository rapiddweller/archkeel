# Interface review: workspace -> api -> model (head `e443124fe`, tool: TypeScript compiler API)

Consumers are production files under `studio/src` (tests are listed in the PR). A consumer is a reference that the checker resolves to the exported symbol; type positions count.

## 1. Exports: before

| Module | Export | Kind | Consumers (file:line) | Used inside its own module | Verdict |
|---|---|---|---|---|---|
| `studio-api.ts` | `fetchArtifact` | function | app/App.tsx:31 | 0 | keep |
| `studio-api.ts` | `fetchSource` | function | inspector/SourceExcerpt.tsx:3, story/use-story.ts:96, inspector/Source.tsx:12 | 0 | keep |
| `studio-api.ts` | `fetchRelations` | function | app/design-data.ts:107, inspector/Relations.tsx:34 | 0 | keep |
| `studio-api.ts` | `fetchEvidence` | function | inspector/EvidenceSites.tsx:23 | 0 | keep |
| `studio-api.ts` | `fetchSearch` | function | app/workspace.ts:73, app/workspace.ts:76, app/Search.tsx:20 | 0 | keep |
| `studio-api.ts` | `fetchChildren` | function | app/architecture-tree.ts:66, inspector/ObservedSurface.tsx:53 | 0 | keep |
| `studio-api.ts` | `fetchMapPage` | function | app/map-scope.ts:10 | 0 | keep |
| `studio-api.ts` | `fetchAggregate` | function | inspector/Relations.tsx:100 | 0 | keep |
| `studio-api.ts` | `fetchRules` | function | app/RulesPanel.tsx:26 | 0 | keep |
| `studio-api.ts` | `fetchStories` | function | story/use-story.ts:84 | 0 | keep |
| `studio-api.ts` | `fetchStory` | function | story/use-story.ts:93 | 0 | keep |
| `studio-api.ts` | `fetchCallStory` | function | none | 0 | **removed** in `ef06246c9` (no caller; test-only) |
| `studio-api.ts` | `draftStory` | function | story/use-story.ts:103 | 0 | keep |
| `studio-api.ts` | `Page` | type | inspector/ObservedSurfaceModel.ts:47, app/Search.tsx:14 | 5 | keep |
| `studio-api.ts` | `fetchScopedOverview` | value | app/contract-overview.ts:18 | 0 | keep |
| `studio-api.ts` | `EvidencePage` | type | inspector/EvidenceSites.tsx:8 | 2 | keep |
| `studio-api.ts` | `RulePage` | type | app/RulesPanel.tsx:4 | 1 | keep |
| `studio-api-source.ts` | `isLineNumber` | function | studio-api.ts:117, studio-api.ts:122, studio-api.ts:131, studio-api.ts:255 | 3 | keep |
| `studio-api-source.ts` | `decodeSource` | function | studio-api.ts:59 | 0 | keep |
| `studio-api-source.ts` | `isRelationKind` | function | studio-api.ts:90 | 0 | keep |
| `studio-api-source.ts` | `isResolution` | function | studio-api.ts:90 | 0 | keep |
| `type-shape.ts` | `isTypeShape` | function | studio-api.ts:246, studio-api.ts:251 | 3 | keep |
| `type-shape.ts` | `shapeLinks` | function | inspector/SignatureType.tsx:45 | 5 | keep |
| `type-shape.ts` | `errorType` | function | studio-api.ts:252, inspector/index.tsx:22 | 0 | keep |
| `type-shape.ts` | `Shape` | value | inspector/SignatureType.tsx:47 | 30 | keep |
| `type-shape.ts` | `BindingKind` | value | inspector/SignatureType.tsx:22, inspector/SignatureType.tsx:29 | 14 | keep |
| `type-shape.ts` | `Unproven` | value | inspector/SignatureType.tsx:3, inspector/SignatureType.tsx:4, inspector/SignatureType.tsx:5, inspector/SignatureType.tsx:6, inspector/SignatureType.tsx:7, inspector/SignatureType.tsx:8, inspector/SignatureType.tsx:9, inspector/SignatureType.tsx:10, inspector/SignatureType.tsx:11, inspector/SignatureType.tsx:12, inspector/SignatureType.tsx:13, inspector/SignatureType.tsx:30 | 3 | keep |
| `type-shape.ts` | `TypeShape` | type | studio-model.ts:40, studio-model.ts:43, inspector/ObservedSurfaceModel.ts:41, inspector/SignatureType.tsx:39 | 9 | keep |
| `type-shape.ts` | `ShapeLink` | type | inspector/SignatureType.tsx:17 | 1 | keep |
| `studio-model.ts` | `StudioItem` | type | studio-api.ts:213, studio-api.ts:303, studio-api.ts:320, design/contracts.ts:11, design/contracts.ts:12, design/contracts.ts:99, design/contracts.ts:100, design/contracts.ts:102, design/contracts.ts:105, design/contracts.ts:117, design/declared-interface.ts:16, design/declared-interface.ts:63, design/declared-interface.ts:83, app/contracts.ts:15, app/contracts.ts:16, app/contracts.ts:47, app/contracts.ts:52, app/contracts.ts:62, app/contracts.ts:65, app/contracts.ts:70, app/contracts.ts:95, app/contracts.ts:97, app/contracts.ts:106, app/contracts.ts:113, app/contracts.ts:115, app/contracts.ts:116, app/workspace-state.ts:5, app/workspace-state.ts:39, app/workspace-state.ts:44, app/workspace-state.ts:51, app/workspace-state.ts:54, app/workspace-state.ts:58, app/workspace-state.ts:67, app/workspace-state.ts:74, app/workspace-state.ts:87, app/workspace-state.ts:116, app/workspace-state.ts:123, app/architecture-tree.ts:6, app/architecture-tree.ts:7, app/architecture-tree.ts:8, app/architecture-tree.ts:9, app/architecture-tree.ts:12, app/architecture-tree.ts:12, app/architecture-tree.ts:18, app/architecture-tree.ts:18, app/architecture-tree.ts:26, app/architecture-tree.ts:28, app/architecture-tree.ts:29, app/architecture-tree.ts:52, app/architecture-tree.ts:57, app/architecture-tree.ts:61, design/design-scope.ts:13, design/design-scope.ts:13, design/design-scope.ts:14, design/design-scope.ts:19, design/design-scope.ts:50, design/design-scope.ts:109, design/design-scope.ts:111, app/design-data.ts:13, app/design-data.ts:18, app/design-navigation.ts:31, app/design-navigation.ts:31, app/design-navigation.ts:32, app/design-navigation.ts:34, app/map-scope.ts:5, app/workspace.ts:71, app/workspace.ts:79, inspector/view-model.ts:6, inspector/view-model.ts:23, inspector/view-model.ts:79, inspector/ObservedSurfaceModel.ts:38, inspector/ObservedSurfaceModel.ts:47, inspector/ObservedSurfaceModel.ts:49, inspector/ObservedSurfaceModel.ts:61, inspector/ObservedSurfaceModel.ts:71, inspector/ObservedSurfaceModel.ts:79, inspector/ObservedSurfaceModel.ts:93, inspector/ObservedSurfaceModel.ts:97, inspector/ObservedSurfaceModel.ts:101, inspector/ObservedSurfaceModel.ts:107, inspector/ObservedSurfaceModel.ts:126, inspector/ObservedSurfaceModel.ts:131, inspector/ObservedSurfaceModel.ts:133, inspector/design/view-model.ts:16, inspector/design/view-model.ts:24, inspector/design/view-model.ts:48, inspector/design/view-model.ts:114, inspector/design/view-model.ts:116, inspector/design/view-model.ts:123, inspector/design/view-model.ts:127, inspector/design/view-model.ts:242, uml/board-actions.ts:9, uml/uml-layout.ts:20, uml/uml-layout.ts:69, uml/uml-layout.ts:210, uml/uml-layout.ts:217, whiteboard/card-details.ts:3, whiteboard/card-details.ts:7, whiteboard/card-details.ts:32, whiteboard/card-details.ts:36, whiteboard/card-details.ts:43, whiteboard/card-details.ts:47, whiteboard/relations.ts:38, whiteboard/relations.ts:45, whiteboard/layout.ts:61, whiteboard/layout.ts:68, inspector/design/parts.tsx:30, inspector/ObservedSurface.tsx:13, inspector/ObservedSurface.tsx:129, inspector/ObservedSurface.tsx:131, inspector/Relations.tsx:9, inspector/Surface.tsx:5, whiteboard/nodes.tsx:9, whiteboard/nodes.tsx:11, whiteboard/nodes.tsx:20, shell/ArchitectureTree.tsx:6, shell/ArchitectureTree.tsx:15, shell/ArchitectureTree.tsx:17, shell/ArchitectureTree.tsx:33, shell/ArchitectureTree.tsx:45, app/Search.tsx:10, app/Search.tsx:11, app/Search.tsx:14, app/App.tsx:99 | 5 | keep |
| `studio-model.ts` | `RelationKind` | type | studio-api-source.ts:37, studio-api-source.ts:45, app/workspace-state.ts:7, inspector/view-model.ts:44, inspector/view-model.ts:56 | 1 | keep |
| `studio-model.ts` | `Resolution` | type | studio-api-source.ts:40, studio-api-source.ts:49 | 1 | keep |
| `studio-model.ts` | `StudioEdge` | type | story-model.ts:36, story-model.ts:53, studio-api.ts:64, studio-api.ts:87, studio-api.ts:167, studio-api.ts:387, design/design-scope.ts:14, app/design-data.ts:55, app/design-data.ts:103, app/design-data.ts:104, inspector/view-model.ts:60, inspector/Edge.tsx:6, inspector/Edge.tsx:16, inspector/Relations.tsx:11, inspector/Relations.tsx:13, inspector/Relations.tsx:21, inspector/Relations.tsx:51, inspector/Relations.tsx:81, inspector/Relations.tsx:81, inspector/Relations.tsx:92, inspector/Relations.tsx:93 | 1 | keep |
| `studio-model.ts` | `StudioCoverage` | type | studio-api.ts:11, inspector/Relations.tsx:10 | 1 | keep |
| `studio-model.ts` | `Point` | type | design/contracts.ts:120, app/contracts.ts:71, app/contracts.ts:101, whiteboard/DeclaredUml.tsx:8, whiteboard/DeclaredUml.tsx:13 | 1 | keep |
| `studio-model.ts` | `CardPositions` | type | design/contracts.ts:119, app/contracts.ts:60, app/contracts.ts:100, app/workspace.ts:24, whiteboard/DeclaredUml.tsx:13 | 0 | keep |
| `studio-model.ts` | `ArtifactKind` | type | app/contracts.ts:40, app/contracts.ts:88, app/contracts.ts:110, app/workspace-state.ts:16, app/workspace-state.ts:30, app/design-navigation.ts:12, app/design-navigation.ts:16, inspector/Relations.tsx:10, app/App.tsx:50 | 1 | keep |
| `studio-model.ts` | `StudioArtifact` | type | studio-api.ts:27, app/workspace.ts:16, app/App.tsx:22, app/App.tsx:74 | 0 | keep |
| `studio-model.ts` | `ScopeClass` | type | none | 2 | kept: imported by `design_interface_projection.test.ts`; no production consumer |
| `studio-model.ts` | `RelationOrigin` | type | app/contracts.ts:18 | 1 | keep |
| `studio-model.ts` | `MapEdge` | type | studio-api.ts:259, design/contracts.ts:10, app/contracts.ts:19, app/contracts.ts:55, app/contracts.ts:78, app/contracts.ts:92, app/contracts.ts:98, app/contracts.ts:107, app/workspace-state.ts:60, inspector/view-model.ts:23, inspector/view-model.ts:33, inspector/view-model.ts:34, whiteboard/relations.ts:5, whiteboard/relations.ts:7, whiteboard/relations.ts:11, whiteboard/relations.ts:59, inspector/Edge.tsx:16 | 1 | keep |
| `studio-model.ts` | `MapResponse` | type | studio-api.ts:342, studio-api.ts:381, app/contracts.ts:48, app/contracts.ts:87, app/contracts.ts:111, app/workspace-state.ts:30, app/workspace-state.ts:55, app/workspace-state.ts:94, app/design-data.ts:18, app/design-data.ts:27, app/map-scope.ts:5, app/map-scope.ts:7, app/map-scope.ts:10, whiteboard/layers.ts:4, whiteboard/relations.ts:39, whiteboard/relations.ts:88, whiteboard/layout.ts:8 | 0 | keep |
| `studio-model.ts` | `DeclaredUml` | type | design/declared-interface.ts:11, design/design-scope.ts:86, design/design-scope.ts:109, uml/declared-drawing.ts:18, whiteboard/DeclaredUml.tsx:11 | 1 | keep |
| `studio-model.ts` | `DeclaredEntity` | type | design/declared-interface.ts:42, design/declared-interface.ts:43, design/declared-interface.ts:55, design/declared-interface.ts:73, design/declared-interface.ts:145, design/declared-interface.ts:167, app/contracts.ts:58, app/contracts.ts:80, app/contracts.ts:94, app/contracts.ts:96, app/contracts.ts:109, app/contracts.ts:117, app/workspace-state.ts:63, uml/board-actions.ts:11, uml/uml-layout.ts:31, uml/uml-layout.ts:31, uml/declared-drawing.ts:14, uml/declared-drawing.ts:36, uml/EntityCard.tsx:6, uml/EntityCard.tsx:19, uml/EntityCard.tsx:27, uml/EntityCard.tsx:32, uml/EntityCard.tsx:32, whiteboard/DeclaredUml.tsx:15, whiteboard/DeclaredUml.tsx:15 | 1 | keep |
| `studio-model.ts` | `DeclaredRelationship` | type | design/declared-interface.ts:44, design/declared-interface.ts:59, uml/declared-drawing.ts:6, uml/declared-drawing.ts:14, uml/declared-drawing.ts:53 | 1 | keep |

## 2. Fields: declared, read, never read (before)

| Type | Declared | Read by a consumer | Never read by a consumer (all validated by `studio-api.ts`, except `DeclaredUml.schema_version`) |
|---|---|---|---|
| `Page` | 5 | 4 | `count` |
| `EvidencePage` | 6 | 3 | `relation`, `total`, `evidence_total` |
| `AggregatePage` | 1 | 0 | `origin_counts` |
| `RulePage` | 2 | 2 | - |
| `SourceExcerpt` | 5 | 5 | - |
| `StudioItem` | 42 | 36 | `system_part`, `collapsed`, `property_names`, `member_coverage`, `members_complete`, `evidence_ids` |
| `StudioEdge` | 31 | 24 | `binding`, `reexport_chain`, `route_complete`, `published_as`, `declaration`, `evidence_total`, `evidence_ids` |
| `StudioEntryPoint` | 5 | 0 | `kind`, `basis`, `name`, `target`, `evidence` |
| `StudioCoverage` | 6 | 4 | `total`, `external_imports` |
| `Point` | 2 | 2 | - |
| `StudioArtifact` | 2 | 2 | - |
| `ScopeCounts` | 3 | 2 | `drawn` |
| `MapResponse` | 20 | 18 | `view`, `module_overview` |
| `DeclaredUml` | 3 | 2 | `schema_version` |
| `DeclaredEntity` | 9 | 8 | `provenance` |
| `DeclaredRelationship` | 5 | 4 | `provenance` |

### Fields of `MapResponse` read per consumer file

| Consumer | # | Fields |
|---|---|---|
| `app/App.tsx` | 5 | coverage, module_total, parent, scope_truncated, snapshot |
| `app/design-data.ts` | 3 | declared_uml, items, snapshot |
| `app/map-scope.ts` | 10 | edge_total, edges, group_total, groups, items, next_cursor, snapshot, stub_total, stubs, total |
| `app/workspace-state.ts` | 4 | coverage, edges, groups, scope_chain |
| `app/workspace.ts` | 5 | coverage, groups, items, scope_chain, stubs |
| `inspector/ObservedSurface.tsx` | 2 | edges, snapshot |
| `inspector/index.tsx` | 8 | coverage, edges, groups, items, scope_chain, scope_complete, snapshot, stubs |
| `whiteboard/MapDiagram.tsx` | 6 | edges, groups, items, parent, snapshot, stubs |
| `whiteboard/index.tsx` | 6 | coverage, declared_uml, next_cursor, scope_complete, scope_counts, snapshot |
| `whiteboard/layers.ts` | 2 | groups, items |
| `whiteboard/layout.ts` | 4 | groups, items, parent, stubs |
| `whiteboard/relations.ts` | 4 | groups, items, parent, stubs |

### Fields of `StudioEdge` read per consumer file

| Consumer | # | Fields |
|---|---|---|
| `app/App.tsx` | 1 | id |
| `app/design-data.ts` | 1 | id |
| `app/map-scope.ts` | 1 | id |
| `app/workspace-state.ts` | 3 | kind, source, target |
| `design/design-scope.ts` | 5 | id, rationale, source, target, through |
| `inspector/Bundle.tsx` | 7 | id, kind, resolution, source, source_name, target, target_name |
| `inspector/Edge.tsx` | 9 | count, id, kind, provenance, resolution, source, source_name, target, target_name |
| `inspector/ObservedSurface.tsx` | 4 | kind, resolution, source, target |
| `inspector/Relations.tsx` | 11 | aggregate_id, evidence, id, kind, resolution, schema, source, source_name, target, target_name, title |
| `inspector/design/parts.tsx` | 1 | id |
| `inspector/index.tsx` | 6 | id, kind, source, source_name, target, target_name |
| `inspector/view-model.ts` | 6 | count, kind, provenance, resolution, source, target |
| `story/StepDetails.tsx` | 10 | binding_import_id, candidate_count, candidates_truncated, evidence, evidence_class, expression, fact_id, id, provenance, source_file |
| `uml/uml-layout.ts` | 1 | id |
| `whiteboard/MapDiagram.tsx` | 1 | id |
| `whiteboard/edges.tsx` | 5 | aggregate, count, source, target, title |
| `whiteboard/layout.ts` | 1 | title |
| `whiteboard/relations.ts` | 6 | id, kind, reason, resolution, source, target |

### Fields of `StudioItem` read per consumer file

| Consumer | # | Fields |
|---|---|---|
| `app/App.tsx` | 1 | id |
| `app/Search.tsx` | 4 | display_name, id, name, path |
| `app/architecture-tree.ts` | 5 | has_children, id, kind, parent, path |
| `app/design-data.ts` | 3 | id, kind, parent |
| `app/design-navigation.ts` | 2 | id, public |
| `app/map-scope.ts` | 1 | id |
| `app/workspace-state.ts` | 4 | id, kind, open_target, parent |
| `app/workspace.ts` | 3 | id, public, stub |
| `design/declared-interface.ts` | 1 | id |
| `design/design-scope.ts` | 1 | id |
| `inspector/Bundle.tsx` | 2 | display_name, name |
| `inspector/ObservedSurface.tsx` | 9 | declaration_evidence, display_name, id, kind, language, name, parent, signature_complete, visibility_detail |
| `inspector/ObservedSurfaceModel.ts` | 10 | class_kind, display_name, enum_members, kind, language, name, parameters, returns, returns_shape, visibility_detail |
| `inspector/Relations.tsx` | 3 | id, kind, language |
| `inspector/Surface.tsx` | 2 | public, public_names |
| `inspector/design/parts.tsx` | 1 | id |
| `inspector/design/view-model.ts` | 7 | display_name, forbidden_responsibilities, id, name, public, public_names, responsibilities |
| `inspector/index.tsx` | 21 | declaration_evidence, display_name, enum_members, forbidden_responsibilities, id, kind, language, module, name, parameters, path, planned, recorded_calls, responsibilities, returns, returns_error_index, returns_shape, signature_complete, source, unresolved_calls, visibility_detail |
| `inspector/view-model.ts` | 13 | display_name, id, is_planned, kind, language, layer, module_count, name, parent, path, planned, public, public_names |
| `shell/ArchitectureTree.tsx` | 4 | display_name, id, name, parent |
| `shell/ScopeBar.tsx` | 1 | id |
| `uml/UmlBoard.tsx` | 4 | display_name, has_children, id, name |
| `uml/uml-elements.tsx` | 3 | has_children, id, responsibilities |
| `uml/uml-layout.ts` | 4 | display_name, id, name, public_names |
| `whiteboard/MapDiagram.tsx` | 2 | id, kind |
| `whiteboard/card-details.ts` | 15 | annotation, display_name, id, kind, language, language_unknown, languages, module_count, name, parameters, planned, public, public_names, returns, signature_complete |
| `whiteboard/edges.tsx` | 1 | id |
| `whiteboard/layers.ts` | 3 | id, kind, parent |
| `whiteboard/layout.ts` | 6 | annotation, id, kind, layer_rank, name, parent |
| `whiteboard/nodes.tsx` | 4 | annotation, is_planned, kind, name |
| `whiteboard/relations.ts` | 4 | context, id, kind, parent |

`MapResponse`: `app/map-scope.ts` reads 10 members (`edge_total edges group_total groups items next_cursor snapshot stub_total stubs total`) and spreads the whole reply at `:36`. Declared: 20. Read by some consumer: 18. Never read: `view`, `module_overview` (both validated in `studio-api.ts`).
`MapEdge` is `StudioEdge & {scope_class, origin, drawn}`; the three extra fields are read in `whiteboard/*` and `app/workspace-state.ts`.

## 3. Dependencies of the two components

| From | To | Why | Needed |
|---|---|---|---|
| `workspace` | `api` | `workspace.ts:73,76` `fetchSearch`; `map-scope.ts:10` `fetchMapPage`; `design-data.ts:107` `fetchRelations`; `architecture-tree.ts:66` `fetchChildren` | yes |
| `api` | `model` | `studio-api.ts:1` `MapEdge MapResponse StudioArtifact StudioCoverage StudioEdge StudioItem`; `:2` `CheckedStory StorySummary` (and `CallStoryHop` before `ef06246c9`); `:4` `type-shape` validators | yes |
| `api` | `design-model` | `app/contract-overview.ts:1` `ContractNodeView JsonValue` (return type of `fetchScopedOverview`) | yes |
| `model` | none | `studio-model.ts:1` imports `TypeShape` from `type-shape.ts` (same component) | - |

No dependency is unneeded. `api` owns `app/contract-overview.ts`, which sits in another folder than its component: a placement question, not coupling.

## 4. After state (proposal)

| # | Proposal | Changes code | Guarantee kept, and where | Status |
|---|---|---|---|---|
| 1 | Remove `fetchCallStory`, `isCallStoryHop`, `CallStoryHop`, and the 3 assertions that exercised them | yes | every other reply keeps its accept/refuse pair in `test_explorer_client_boundaries.py`; the HTTP contract test ties declared operations to the Shell | **done**, `ef06246c9` |
| 2 | Keep every field that `studio-api.ts` validates, also when no consumer reads it (30 fields above) | no | `test_explorer_client_boundaries.py` accepts and refuses each shape | keep: these mirror the server reply |
| 3 | `DeclaredUml.schema_version`: declared, not validated, not read in production; tests construct it | yes (type and test literals) | declared-UML accept/refuse in `test_explorer_client_boundaries.py`, `interface_set.test.ts` | owner |
| 4 | Narrow function parameters to what they read: `Pick<StudioItem, "id">` for `map-scope.ts`, `Pick<StudioItem, "id" or "public">` for `design-navigation.ts`, `Pick<StudioEdge, "kind" "source" "target">` for `workspace-state.ts` (1 to 5 of 42 item fields, 3 of 31 edge fields) | yes, signatures only | the compiler: a function cannot read a field outside its `Pick`; `tsc` runs in `studio-ui-check` | owner (touches 40 or more signatures) |
| 5 | Store `MapResponse` in `ScopeState` unchanged; no Studio projection of it | no | `workspace_selection.test.ts`, `test_explorer_shared_selection.py` | keep (map-scope spreads it; consumers read 2 to 8 members each) |
| 6 | `ScopeClass`: keep the export for the test import, or move the alias into the test | yes (test) | `design_interface_projection.test.ts` | owner |
| 7 | The contract lists modules as the public names of `api` and `model`, not operations. Publish operations (`fetchMapPage` ...) once the collector reads symbols | contract and collector | the surface card (`uml-layout.ts:9`) would list operations | Contract and Data owners |
| 8 | Move `app/contract-overview.ts` next to `studio-api.ts` | yes (file move) | import paths in `test_explorer_*` | owner (no coupling change) |

## 5. Interface view for `fetchMapPage` today (real data)

Source: the live Studio on its own source, snapshot `66da14eb`, collector TypeScript, no fixture.

| Layer | What is shown | What is empty |
|---|---|---|
| Explore, facet *Interfaces*, scope `api` | 3 module cards (`contract-overview.ts`, `studio-api-source.ts`, `studio-api.ts`); "0 drawn, 57 outside this facet"; "48 underlying relations not drawn by the publisher"; "Incomplete scope" | no interface edge, no operation |
| Explore, facet *Interfaces*, scope `studio-api.ts` | "No items in this scope."; "74 underlying relations not drawn by the publisher" | **no function, no signature, no type**: `fetchMapPage` does not appear |
| Inspector of the module | "Observed public surface ... 0 of 0 loaded"; "Member types are not published"; "Declaration evidence is not published" | the measured surface |
| Published record of component `api` | `public` = 2 **module** ids; `public_names` = their display names; `declared_uml` = `null`; responsibility text; `recorded_calls` 0 | declared interface, UML entities, operations |
| Design mode, UML *Interface* view | **not reachable for Studio**: `--target` needs a `.archkeel.json` system document and Studio has none. By the projection code (`design-scope.ts:108`, `uml-layout.ts:9`) with this record: no declared interface (`declared_uml` is `null`, the set is empty); a **public surface** card for `api` whose rows are the 2 module names, captioned as no interface; consumers drawn as usage lines labelled "no operation list published", because the permitted dependencies carry no `through` list | provided operations, parameters, results, errors, linked data types |

The measured view shows nothing for TypeScript until symbols are published. The declared view shows nothing until the contract declares UML. Studio invents neither. The Design card was not opened in a browser; it is read from the code path.
