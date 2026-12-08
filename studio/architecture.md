# Studio architecture

Studio presents the system model and checked stories. The core decides architecture rules and verdicts.

`src/app/main.tsx` is the Studio entry. Studio is one React application. It has five responsibilities.

```text
Discovery / Contract / Verification
              |
     Architecture Client            checks each reply of the Studio server
              |
          Workspace                 mode, scope, selection, revision, commands
              |
    typed view model                elements, relations, provenance, coverage
        /            \
  Whiteboard        Inspector       one shared presentation
  React Flow +      evidence, source, Target design panels
  ELK + UML
```

| Responsibility | Modules | What it does |
| --- | --- | --- |
| Application | `app/App.tsx`, `main.tsx`, `Search.tsx`, `RulesPanel.tsx` | Mounts Studio, connects the other four to page controls, and reads the public Story interface to coordinate the Workspace. |
| Architecture Client | `studio-api.ts`, `studio-api-source.ts`, `app/contract-overview.ts` | Requests and checks every reply. |
| Workspace | `app/workspace*.ts`, `design-data.ts`, `architecture-tree.ts`, `design-navigation.ts`, `map-scope.ts`, `contracts.ts` | Owns the mode, UML view, scope, facet, the one architecture selection, revision, card positions, the Target design data and the request order. |
| Whiteboard | `whiteboard/`, `uml/` | Draws the published map and every UML diagram. Holds no shared state and no architecture request. |
| Inspector | `inspector/`, `inspector/design/` | Explains the selection with its published evidence. Emits the intent to open another item. |

The contract is the authority for the components, their layers and their files. This table is derived from `architecture-contract.json`:

| Component | Layer | Files |
| --- | --- | --- |
| `application` | `startup` | `app/App.tsx`, `app/RulesPanel.tsx`, `app/Search.tsx`, `app/main.tsx` |
| `design-inspector` | `presentation` | `inspector/design/` |
| `inspector` | `presentation` | `inspector/BrokenPath.tsx`, `inspector/Bundle.tsx`, `inspector/Edge.tsx`, `inspector/EvidenceSites.tsx`, `inspector/ObservedSurface.tsx`, `inspector/ObservedSurfaceModel.ts`, `inspector/Relations.tsx`, `inspector/SignatureType.tsx`, `inspector/Source.tsx`, `inspector/SourceExcerpt.tsx`, `inspector/Surface.tsx`, `inspector/index.tsx`, `inspector/view-model.ts` |
| `story` | `presentation` | `story/` |
| `studio-shell` | `presentation` | `shell/` |
| `uml` | `presentation` | `uml/` |
| `whiteboard` | `presentation` | `whiteboard/` |
| `api` | `foundation` | `app/contract-overview.ts`, `map-page-validate.ts`, `studio-api-map.ts`, `studio-api-source.ts`, `studio-api.ts` |
| `design-interface` | `foundation` | `contract-validate.ts`, `design/declared-interface.ts`, `design/declared-v6.ts`, `design/design-scope.ts`, `generated/contract-6.ts` |
| `design-model` | `foundation` | `design/contracts.ts` |
| `model` | `foundation` | `generated/map-page.ts`, `story-model.ts`, `studio-model.ts`, `type-shape.ts` |
| `workspace` | `foundation` | `app/architecture-tree.ts`, `app/contracts.ts`, `app/design-data.ts`, `app/design-navigation.ts`, `app/map-scope.ts`, `app/workspace-state.ts`, `app/workspace.ts` |

The five responsibilities are concepts. They are not five mandatory layers. The contract keeps its layer names
(`startup`, `presentation`, `foundation`) and assigns each component to one of them. Owner decision D8.

Rules for ownership:

- Each component owns the state of its responsibility. Shared semantic state has one authoritative owner.
- Reading state through an authorized public interface is not a violation. The Application reads `story.screen` to pause the Workspace; the Story still owns it.
- A local request through the Architecture Client must not replace Workspace state. Its reply is dropped when the selection, the scope or the snapshot it was asked for has changed.

The Story is a component of its own in the layer `presentation`; the Application, in the layer `startup`, reads its public interface. It shows checked stories, their evidence and source. The shell (`shell/`) is also a component of its own, `studio-shell`, in `presentation`: page chrome and the Design board host.
The Rules panel shows the historical rule rows.

## One UML board

Discovery, Design and Verification draw UML on one board in `uml/`. The board takes a drawing:
cards, lines and one ELK graph. Each data source builds its own drawing.

- Explore builds a drawing of the declared UML of the measured map (`uml/declared-drawing.ts`).
- Design builds a drawing of the published Target scope (`uml/uml-layout.ts`).

The board, the cards, the markers and the ELK placement exist once. A data source can change which
actions a card offers. It cannot add a second renderer.

## Interface set

A Target scope holds an interface set with five states: not loaded, unknown, empty, partial and
complete. An empty list alone never means that no interface exists. The Board and the Inspector show
each state in different words. `design/contracts.ts` owns the type.

## Who owns what

| State or request | Owner |
| --- | --- |
| Transport, reply checks, the closed relation kinds and resolutions | Architecture Client (`studio-api.ts`, `studio-api-source.ts`) |
| Mode, scope, revision, the open type definition and its way back | Workspace |
| The one architecture selection: item, edge, bundle, interface or declared UML entity | Workspace (`selection`, `edge`, `bundle`, `interfaceId`, `entity`) |
| The Story screen, playback, step selection, local evidence and their requests | Story (`story/use-story.ts`), read through its public interface |
| Contract nodes and `requires` relations of the Target scope | Workspace (`app/design-data.ts`) |
| Where a person moved a card | Workspace (`positions`) |
| One ELK call for every diagram | `uml/use-placement.ts` |
| Hover, zoom, pan, a drag in progress, open panels, the expanded details of one Inspector section | the component that shows them |

The Shell serves a fixed list of runtime modules: `api/studio-api.js`, `api/studio-api-source.js`, `model/type-shape.js`,
`api/studio-api-map.js` and `api/map-page-validate.js`. A new runtime import from `api/studio-api.js` must name one of them, or the page
does not start.

## Data and layout

The Workspace reads all map pages through the Architecture Client before it commits a scope. The
Application reads the artifact kind once before it opens the first view. Story evidence reads
published records through the Architecture Client.

The Studio uses the Report placement library for layout. The offline Report owns its page and
loads the same library independently.

The Architecture Client checks replies before a view uses them. The Studio server does not
publish a schema for its query endpoints. The system contract does not declare an interface for
them.

## Owner decisions (D8, 2026-12-06)

| Decision | Where it is written | Effect today |
| --- | --- | --- |
| The grant `workspace -> design-interface` is authorized. | `STUDIO-WORKSPACE` `requires` in `architecture-contract.json`, with the consumers (`app/design-data.ts:9`) | in force |

The theme write was removed, not approved: the theme is React state and a `data-theme` attribute of `.studio-shell`, and Studio code does not write to the document (the Report pages do, in their own scripts).

## Technical dependency: the shared placement library

| Item | Fact |
| --- | --- |
| Library | the pinned ELK engine (`elkjs-0.12.0.bundled.js`) and `report-placement.js`, owned by the offline Report (`native/report/assets/explorer/`) |
| Declared in | the `uml` component of `studio/architecture-contract.json` (responsibilities and provenance) |
| Loaded by | `explorer.html`, as two scripts; the Shell serves them as `/elkjs-0.12.0.bundled.js` and `/report-placement.js` |
| API Studio reads | one function `layout(graph: ElkNode): Promise<ElkNode>`, passed to `mount` by the page loader `explorer-start.js`; the result is read by `readLayout`. Studio reads no global |
| Used by | `uml/use-placement.ts` for every board and every map page (the one ELK call) |
| Proof that the scripts are served | `tools/studio_ui.py --check` fetches every URL that `explorer.html` names from the real routes |
| Proof of the API at run time | `tests/ts/placement_api.test.ts` loads both real files, places a drawing that Studio builds and reads it with `readLayout`; a relation to a missing node is refused |
| Not proven | that the other functions of `ArchkeelReportPlacement` stay stable (Studio reads none); that the browser build of ELK behaves as the Node build |

The Contract grammar has no technical-dependency entry. The declaration is text in the component and this table, not an
enforced rule.

## Studio and Shell HTTP contract

The Shell (`src/archkeel/cli/core_explorer_http.py`) serves Studio on `127.0.0.1` only. A request needs the exact
`Host`, no foreign `Origin` and `Sec-Fetch-Site` of `none` or `same-origin`; any other request gets 403.
`tests/test_studio_http_contract.py` compares the lists below with the Shell, `tools/studio_ui.py` and the client.

### Static files (GET)

<!-- studio-routes -->
| Route | Served from | Loaded by |
| --- | --- | --- |
| `/` | `explorer.html` | the browser |
| `/explorer-app.js` | the bundle (built, not committed) | `explorer.html` |
| `/explorer-start.js` | `native/report/assets/explorer/explorer-start.js` | `explorer.html` (the page loader: passes the layout of the page to `mount`) |
| `/explorer-app.css` | the bundle styles (built) | `explorer.html` |
| `/api/studio-api.js` | `api/studio-api.ts` compiled | the bundle (external import `*/studio-api.js`) |
| `/api/studio-api-source.js` | `api/studio-api-source.ts` compiled | `api/studio-api.js` |
| `/model/type-shape.js` | `model/type-shape.ts` compiled | `api/studio-api.js` |
| `/api/studio-api-map.js` | `api/studio-api-map.ts` compiled | `api/studio-api.js` |
| `/api/map-page-validate.js` | generated from `schema/studio-map-page.schema.json` (AD-3419), tracked and checked by `tools/studio_ui.py --check` | `api/studio-api-map.js` |
| `/explorer-story.css` | `explorer-story.css` | `explorer.html` |
| `/report-placement.js` | `native/report/assets/explorer/report-placement.js` | `explorer.html` (sets `window.ArchkeelReportPlacement`) |
| `/elkjs-0.12.0.bundled.js` | `native/report/assets/explorer/elkjs-0.12.0.bundled.js` | `explorer.html` |
| `/explorer.css` | `explorer.css` | `explorer.html` |
<!-- /studio-routes -->

Also served, not by Studio code: `/report.css`, `/report` (native report page), `/archkeel-gaps-*.json`.
Any other path gives 404. A new runtime module that `api/studio-api.js` imports needs a row here and a Shell route.

### Query operations (GET `/api/v1/<operation>?<query>`)

Each reply is JSON. A repeated argument, more than 12 arguments or a path over 4096 characters gives 400.

<!-- studio-operations -->
| Operation | Query arguments Studio sends | Reply type in `studio-api.ts` | Producer |
| --- | --- | --- | --- |
| `overview` | `limit`, `parent?` | `StudioArtifact` (artifact kind, contract revision) | `explorer_queries.query` |
| `children` | `parent`, `limit`, `cursor?` | `Page<StudioItem>` | `explorer_queries.query` |
| `search` | `text` or `id`, `parent?`, `limit`, `cursor?` | `Page<StudioItem>` | `explorer_queries.query` |
| `relations` | `element`, `kind?`, `direction?`, `limit`, `cursor?`; or `aggregate`, `limit`, `cursor?` | `Page<StudioEdge>`, `AggregatePage` | `explorer_queries.query` |
| `evidence` | `relation`, `limit`, `cursor?` | `EvidencePage` | `explorer_records` |
| `source` | `reference`, `limit`, `start?` | source excerpt | `explorer_source` |
| `story` | `id` | `{ items: hop[]; reason? }` (the Shell serves it; the Studio client does not call it) | `explorer_records` |
| `map` | `parent`, `view`, `cursor?`, `limit` | `MapResponse` | `explorer_map` |
| `rules` | `cursor?` | `RulePage` | `explorer_verdict` |
| `findings` | none (not used by Studio) | | `explorer_verdict` |
| `verdict` | none (not used by Studio) | | `explorer_verdict` |
| `verify` | none (not used by Studio) | | `explorer_verdict` |
| `unknowns` | none (not used by Studio) | | `explorer_verdict` |
| `windows` | none (not used by Studio) | | `explorer_verdict` |
| `proposals` | none (not used by Studio) | `schema/studio-proposals.schema.json` | `explorer_queries` |
<!-- /studio-operations -->

`GET /api/v1/stories` lists the stories; `?id=<story>` reads one (`StorySummary[]`, `CheckedStory`).
`POST /api/v1/story-chat` takes JSON `{ prompt, element?, story? }` (at most 32 KiB, one at a time) and replies 201 with a
`CheckedStory`.

### Error replies

| Status | When | Body |
| --- | --- | --- |
| 400 | a bad argument, a repeated argument, an unknown story id | text `Explorer <operation>: <reason>.`; `Story: <reason>.` |
| 403 | a request that is not local | text; JSON `{ error }` for the chat |
| 404 | an unknown path | text `Page not found.` |
| 405 / 415 | a POST to another path / a body that is not JSON | text; JSON `{ error }` |
| 409 | the snapshot or the source cannot be read; the chat is busy; the project changed | text; JSON `{ error }` for the chat |
| 503 | the chat model is unavailable | JSON `{ error }` |

The client throws `Error(<body text>)` on a non-200 reply (`request` in `studio-api.ts`), and `draftStory` reads `{ error }`.
Every 200 reply is checked by the client before a view uses it.

### What is enforced

The test checks that the routes and the operations here equal the Shell, that every runtime module of `studio-api.ts`
and every `--external` of `tools/studio_ui.py` has a route, and that every operation the client sends is declared.
It does **not** check request arguments, reply shapes or error codes: the client decoders and
`tests/test_explorer_client_boundaries.py` check the shapes, and nothing checks the arguments against the Shell.

<!-- archkeel-component-graph -->
```mermaid
flowchart LR
    studio_shell["studio-shell"]
    design_model["design-model"]
    design_interface["design-interface"]
    design_inspector["design-inspector"]
    story --> api
    story --> model
    story --> inspector
    api --> design_model
    api --> model
    application --> api
    application --> model
    application --> workspace
    application --> studio_shell
    application --> design_inspector
    application --> whiteboard
    application --> inspector
    application --> story
    workspace --> api
    workspace --> design_model
    workspace --> model
    workspace --> design_interface
    studio_shell --> design_model
    studio_shell --> uml
    studio_shell --> design_interface
    studio_shell --> model
    studio_shell --> workspace
    design_model --> model
    design_interface --> design_model
    design_interface --> model
    uml --> design_model
    uml --> model
    design_inspector --> design_model
    design_inspector --> model
    whiteboard --> workspace
    whiteboard --> model
    whiteboard --> uml
    inspector --> workspace
    inspector --> api
    inspector --> model
```
