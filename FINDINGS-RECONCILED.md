# D57–D64 reconciled with the combined tree

For the lead to merge into the existing register. This file is not a second register. No comment of PR #2458 was edited.

- Commit checked, all rows: `1ae09180f` = `release/5.0` `6e8881267` + Data `df07a77a5` + Studio `603a42321` (local merge; no conflict).
- Report assets (`native/report/assets/**`) are the same as on `release/5.0`: `git diff --stat 6e8881267 HEAD -- native/report` shows only `native/report/src/explorer_tests.rs` (Data PR).
- Historical text: D57–D64 of comment 7417237816 at `6378691`. Status vocabulary of comment 7441244993: open, partial, measurement needed, closed, superseded.
- A status is "closed" only with evidence in this tree. A control row names what would fail if the guarantee broke. Equal counts are not used as proof.

## Groups with one cause

| Group | Findings | Common cause |
|---|---|---|
| A | D57, D64 | The written contract and the code differ. The system document declares one interface. The browser contract forbids a DOM read in the layout. The code does both. |
| B | D61 | One placement library, but each application builds its own graph and call. |
| C | D58, D59 | Three independent owners project relations: the SQL publisher, the Studio TypeScript and the Report JavaScript. No test compares them. |
| D | D60 | Studio state is now in React hooks. The Report keeps direct mutations. |
| E | D63 | Local generation checks pass. CI enforcement of the Studio `--check` is not shown. |
| F | D62 | Closed. The generic `api<T>` is gone. |

## Records

| Finding | Status | Actual cause and responsible component | Related current finding | Required correction | Acceptance evidence |
|---|---|---|---|---|---|
| **D57** (group A) Studio→Shell HTTP and Studio→Report layout not in the system contract | **open** | `docs/architecture/architecture-system.json` has 1 interface (`core-frame-protocol`, shell→core), 0 `requires`, 0 rules. The code has two more connections: the Shell serves `/api/v1/*` to the Studio (`src/archkeel/cli/core_explorer_http.py:142,202`) and serves the Report placement and ELK scripts to it (`core_explorer_http.py:33-34,91-92`). The Studio calls `window.ArchkeelReportPlacement` (`studio/src/whiteboard/MapDiagram.tsx:168`, `studio/src/uml/use-placement.ts:13`). `studio/architecture.md:55` states the dependency. Owner: system document (architect); parts Studio, Shell, Report Explorer. | Register group G8. `RELATIONS-TRACE.md` section 2: the declared interface is the only drawn edge of the real system view. | Declare the two interfaces in the system document, or state their enforcement limits in a rationale. A new permission needs an architect decision (`decided_by`). | **Positive control:** `system_map_edge` holds 1 `interface` row (`part:shell → part:core`, `drawn = true`) and REAL-01 draws it. **Negative control:** no row connects `studio` to `shell` or `report-explorer`, although the code does. Closure test: add both interfaces, then `archkeel validate` of the system document must show them; remove one, the check must fail. Not yet written. |
| **D58** (group C) different relation vocabularies | **partial** | Closed in the Studio: the facets (`workspace-state.ts:7-14`), `RelationOrigin` and `ScopeClass` (`studio-model.ts:111-112`). Open: `StudioEdge.kind` and `.resolution` are `string` (`studio-model.ts:57-58`). The snapshot uses kinds `call, import, import_site, source_call, requires, interface` and resolutions `resolved, unresolved, builtin, external, local, candidate, declared`. The Report uses `imports, calls, …` and `resolved, partial, unresolved, not_applicable` (`native/report/assets/explorer/report-graph-protocol.js:52-91`). Two producers, two vocabularies. Owner: Shared Query (`src/archkeel/explorer_map_relations.py`) and Studio model. | `RELATIONS-TRACE.md` sections 2–3 use the Studio vocabulary. | Type `kind` and `resolution` in the Studio from the publisher values. State the map to the Report vocabulary, or state that the two views have separate vocabularies. | **Control:** `source_call` with `resolution = candidate` (321 weights) stays its own row in the 86 map rows, apart from `resolved`: no partial/candidate conflation in the Studio. **Control:** all 6 kinds of the snapshot (`select kind from relation group by 1`) are in the facet list. **Gap:** `kind: string` accepts any text, and no test fails for a new kind. |
| **D59** (group C) Report JS and Studio SQL aggregate separately | **measurement needed** | Three aggregation sites: SQL (`src/archkeel/explorer_map.py:108-170`), Studio TypeScript (`studio/src/whiteboard/relations.ts:44-86`, `bundleRelations`) and Report JavaScript (`native/report/assets/explorer/report-scene.js:112-160`, `groupedModuleScene`). The views differ in purpose, so a different projection can be right. Nobody has measured equal facts. Owner: Shared Query and Report Explorer. | `RELATIONS-TRACE.md` section 3: the SQL drops component `import` rows and non-local `import_site` rows. The Report rule is not compared. | Measure: for one snapshot, list per kind the relation weights that the Report scene and the Studio map hold. Then keep or merge. | **Control (Studio vs SQL):** Σ weights of the 86 rows equals the raw weights minus the two named drops (86,532 + 20,772 + 2,550 = 109,854), checked per kind and source kind, not by one total. **Gap (Report vs Studio):** `grep -ln "report-scene\|groupedModuleScene" tests` finds no test that also reads `explorer_map` or `aggregate_id`. |
| **D60** (group D) Studio state split across stores and DOM; Report mutates outside dispatch | **partial** | **Studio:** `studio/src/studio-state.ts` and `studio-dom.ts` are deleted (commit `4fa92373a`). `useWorkspace` (`studio/src/app/workspace.ts:11`) owns navigation. Other hooks own their own data: `useDesignScope`, `useStory` (`studio/src/story/use-story.ts`), `use-placement.ts`. Residue: the theme is read from and written to the DOM attribute (`studio/src/app/App.tsx:66,144`); `studio/src/shell/InspectorPanel.tsx:18` focuses a tab by `document.getElementById`; the Story reads node boxes from the DOM (`studio/src/story/StoryBoard.tsx:48,140,146`). **Report:** `native/report/assets/explorer/flow/start.js:7-31` assigns `focusLabel`, `relationshipKind`, `S.selection`, `positions` outside `dispatch` (`flow/state.js:32`). Owner: Studio (App, Shell); Report Explorer. | Studio windows: the 30 unapproved windows of `windows30.md` list `app/App.tsx` 8 and `story/use-story.ts` 9. | Studio: keep the theme in React state and set the attribute from it. Report: route the assignments through `dispatch`, or state which are caches. | **Control (Studio):** `ls studio/src/studio-state.ts studio/src/studio-dom.ts` fails; `grep -rn "getElementById\|document\.createElement" studio/src` lists 3 lines (`main.tsx:6`, `App.tsx:57`, `InspectorPanel.tsx:18`). **Control (Report):** `grep -n "S.selection = \|positions = " native/report/assets/explorer/flow/start.js` still lists them. |
| **D61** (group B) shared layout, duplicated graph construction and routing | **partial** | Shared: one ELK engine and `layout` (`report-placement.js:307`). Duplicated: graph builders. Studio: `studio/src/whiteboard/layout.ts` (`buildLayoutGraph`) and `studio/src/uml/declared-drawing.ts`. Report: `buildAtlasGraph`, `buildUmlGraph` in `report-placement.js`. The Studio calls the engine from two places: `whiteboard/MapDiagram.tsx:168` and `uml/use-placement.ts:13`. `MapDiagram.tsx:10` imports `readLayout` from `../uml/placement.js` (whiteboard → uml). Owner: Studio whiteboard and uml; Report Explorer. | Owner list: "MapDiagram.tsx own ELK call". `studio/architecture-contract.json` reads UNKNOWN for `STUDIO-INTERFACE-BOUNDARY` (see README). | One Studio adapter for the placement call. Decide if one graph builder serves Studio and Report. | **Control:** `grep -rn "ArchkeelReportPlacement.layout" studio/src` returns 2 call sites. `grep -rln "elkjs" studio/src` returns 6 files. No test asserts one call site. |
| **D62** (group F) generic `api<T>` trusts JSON | **closed** | `request()` returns `unknown` (`studio/src/studio-api.ts:13-23`). Every operation validates its reply and throws "Invalid … reply" (14 throws; `grep -c "Invalid" studio/src/studio-api.ts`). `fetchRelations` also checks page size, repeated ids and the cursor (`:165-193`). Responsible: Studio Architecture Client. | Residual, new observation, not a reopening: `draftStory` reads the error body as `{ error?: string }` without a check (`studio-api.ts:495`). | None for D62. Residual: decode the error body of `draftStory`. | **Positive and negative control:** `tests/test_explorer_client_boundaries.py` feeds hostile replies (`rejects(...)`, 39 matches) and valid replies. It passes in this tree (`pytest tests/test_report_generated_assets.py tests/test_explorer_client_boundaries.py`: 6 passed). |
| **D63** (group E) generated assets: separate generation checks, CI enforcement not shown | **partial** | **Report runtime:** `tools/browser_runtime.py --check` exits 0 here. `tests/test_report_generated_assets.py` holds a positive test (parts and manifest equal), a negative test (a stale artifact is refused) and a marker test. **Studio bundle:** not committed (AD-3244). `uv run --locked python tools/studio_ui.py --check` exits 0 here. The CI workflows run `make studio-ui-generate` (`.github/workflows/area-checks.yml:163`, `full-verification.yml:70,152`). `make studio-ui-check` (`Makefile:37`) is run by no workflow (`grep -rn "studio-ui-check" .github` is empty). Owner: tools and CI. | none | Run `studio-ui-check` in CI, or state why `generate` plus the tests is enough. Add a test that `--check` refuses a stale bundle. | **Controls run:** `browser_runtime.py --check` exit 0; `studio_ui.py --check` exit 0; the 3 report asset tests pass. **Gap:** no negative test for the Studio `--check`; no CI call. |
| **D64** (group A) layout declares DOM independence but reads font, viewport and text metrics | **open** (Report). The Studio path is not affected. | `docs/architecture/target/browser-contract.json`, component `BROWSER-LAYOUT`: forbidden "Read DOM state". `native/report/assets/explorer/report-placement.js:115-119` (`viewAspect` reads `#flow .flow-canvas` size), `:122-130` (`labelWidth`: `getComputedStyle`, `canvas.measureText`), `:265` (`document.fonts.ready`). The Studio calls `layout` only (`MapDiagram.tsx:168`); the DOM readers belong to `buildAtlasGraph` and `layoutAtlas`, which only the Report calls. The Studio DOM has no `#flow .flow-canvas` (`grep -rn "flow-canvas" studio/src` is empty). Owner: Report Explorer, layout component. | `RELATIONS-TRACE.md` is unrelated. D57 (same group: contract and code differ). | Pass the aspect and the label widths as explicit inputs of `layoutAtlas`. Or change the contract text. | **Positive control:** the DOM reads exist at the cited lines. **Negative control:** the Studio path reaches none of them (the call is `layout`, not `layoutAtlas`). A test that fails when `report-placement.js` reads `document` outside an explicit input does not exist. |

## Open decisions (need the architect or the owner)

1. Declare the Studio→Shell HTTP interface and the Studio→Report placement script in `architecture-system.json` (D57). This adds a permission.
2. Which vocabulary is the canonical one: the publisher values or the Report graph values (D58).
3. Should CI run `studio-ui-check` (D63)?
4. The three stale `design/` import paths in `tests/test_explorer_design_uml.py`: repair or delete the test. The Studio PR owner decides.

## Commands used

```
git diff --stat 6e8881267 HEAD -- native/report
python3 -c "import json;d=json.load(open('docs/architecture/architecture-system.json'));print(len(d['interfaces']),len(d['rules']))"
grep -rn "ArchkeelReportPlacement" studio/src native/report/assets/explorer/*.js
grep -rn "getElementById\|document.createElement" studio/src
grep -c "Invalid" studio/src/studio-api.ts
grep -rn "studio-ui-check" .github Makefile
uv run --locked python tools/browser_runtime.py --check ; uv run --locked python tools/studio_ui.py --check
uv run --locked python -m pytest tests/test_report_generated_assets.py tests/test_explorer_client_boundaries.py -q
```

## Update after Studio head `7f463d4a1` (PR #2470)

Checked tree: `release/5.0` `6e8881267` + Data `df07a77a5` + Studio `7f463d4a1`. The status below replaces the rows above where they differ.

| Finding | New status | Evidence in the Studio tree | What would fail if the guarantee broke |
|---|---|---|---|
| D57 | partial | `studio/architecture.md` lists the routes and operations. `tests/test_studio_http_contract.py` compares them with the Shell routes, the build and the client. | An undeclared route, operation or runtime import fails the test. |
| D58 | partial | `tests/test_studio_relation_vocabulary.py` reads the publisher values from source and compares them with the Studio closed lists. | A value on one side only fails the test. |
| D59 | measurement needed | No change. | - |
| D60 | partial | Workspace owns one selection (edge, bundle, declared entity). A reply is dropped when its request is stale. Report not changed. | `tests/ts/workspace_selection.test.ts`, `tests/test_explorer_shared_selection.py`. |
| D61 | partial | The placement API is tested with the real ELK and `report-placement.js`: `tests/ts/placement_api.test.ts`. The dependency is declared in the `uml` component. Graph builders are still separate. | A removed `layout` or a relation to a missing node fails the test. |
| D62 | closed | No change. | - |
| D63 | partial | `studio-ui-check` is a prerequisite of `ci-core-check` in `tools/full.mk`. CI not run here. | Hosted run is CI-ONLY. |
| D64 | open (Report) | No change. | - |

Open decisions that remain: the grant `workspace -> design-interface` (still used by `design-data.ts`), the theme window `App.tsx:152`.

## Update after Studio head `a42df19c0` (review corrections)

- D57, D58: the HTTP contract test and the vocabulary test now read real syntax (TypeScript compiler API, Python `ast`, Rust tokens). Eight mutations on the real sources fail the tests, including a client `request('bogus')` and a publisher tuple in single quotes. Status stays "partial".
- D60: a late reply during a scope load and after a failed scope change is dropped. Two tests fail on `7f463d4a1` and pass at the head.
- Flaky `test_component_scope…`: test timing (the click point was computed before the view fit ended). 10 of 10 runs of the file pass.
- Open decisions for the owner: the grant `workspace -> design-interface` (recommended), the theme window (narrow authorization recommended), the unranked layer group (compound browser failure), and the tree and `Show more` removal.
