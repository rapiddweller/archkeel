# Studio architecture

Studio presents the system model and checked stories. The core decides architecture rules and verdicts.

`src/application/main.tsx` is the Studio entry. Studio is one React application. It has five responsibilities.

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
| Application | `application/` | Mounts Studio, connects the other four to page controls, and reads the public Story interface to coordinate the Workspace. |
| Architecture Client | `api/` | Requests and checks every reply. |
| Workspace | `workspace/` | Owns the mode, UML view, scope, facet, the one architecture selection, revision, card positions, the Target design data and the request order. |
| Whiteboard | `whiteboard/`, `uml/` | Draws the published map and every UML diagram. Holds no shared state and no architecture request. |
| Inspector | `inspector/`, `inspector/design/` | Explains the selection with its published evidence. Emits the intent to open another item. |

The contract is the authority for the components, their layers and their files. Each component is one folder of
`src/` with its contract node `.archkeel.json`. This table is derived from these nodes:

| Component | Layer | Files |
| --- | --- | --- |
| `application` | `startup` | `application/` |
| `atlas` | `presentation` | `atlas/` |
| `design-inspector` | `presentation` | `inspector/design/` |
| `inspector` | `presentation` | `inspector/`, without `inspector/design/` |
| `story` | `presentation` | `story/` |
| `studio-shell` | `presentation` | `shell/` |
| `uml` | `presentation` | `uml/` |
| `whiteboard` | `presentation` | `whiteboard/` |
| `api` | `foundation` | `api/` |
| `design-interface` | `foundation` | `design-interface/` |
| `design-model` | `foundation` | `design-model/` |
| `model` | `foundation` | `model/` |
| `workspace` | `foundation` | `workspace/` |

The five responsibilities are concepts. They are not five mandatory layers. The contract keeps its layer names
(`startup`, `presentation`, `foundation`) and assigns each component to one of them. Owner decision D8.

Rules for ownership:

- Each component owns the state of its responsibility. Shared semantic state has one authoritative owner.
- Atlas draws imports, districts and module clusters from one checked snapshot reply. The four views share one local selection and inspector.
- Application connects engineering questions to existing views. Dependencies uses the Atlas reader. Hotspots and Atlas open modules in the Explore inspector. The checked story owns the transitions list. Eval alone supplies rule results.
- Reading state through an authorized public interface is not a violation. The Application reads `story.screen` to pause the Workspace; the Story still owns it.
- A local request through the Architecture Client must not replace Workspace state. Its reply is dropped when the selection, the scope or the snapshot it was asked for has changed.

The Story is a component of its own in the layer `presentation`; the Application, in the layer `startup`, reads its public interface. It shows checked stories, their evidence and source. In Transitions, it shows the checked static call, the claim, the missing evidence and the runtime observation of each step in separate rows, and the repeated names and branches of the story order. It derives no execution order, count or condition. The shell (`shell/`) is also a component of its own, `studio-shell`, in `presentation`: page chrome and the Design board host.

## Published interfaces

Each provider publishes the exact symbols that other components import ([AD-4139](../../docs/architecture/decisions/ad-4139-studio-components-publish-exact-symbols.md)).
The contract node of the provider is the authority: `provides` holds the callable symbols in interfaces,
`types` the bound types, enumerations, classes, contexts and tables, and `constants` the primitive values.
A provider declares no `modules` port. An import of a symbol that no node publishes fails `INTERFACE-BOUNDARY`.

| Provider | Interfaces (callable symbols) |
| --- | --- |
| `api` | `snapshot`, `map`, `source`, `verification`, `review`, `stories`, `contract` |
| `atlas` | `atlas-view` |
| `design-inspector` | `design-views` |
| `design-interface` | `projection` |
| `design-model` | `reading` |
| `inspector` | `selection`, `evidence`, `source-text` |
| `model` | `map-records`, `contract-edits`, `verification-views`, `type-shape` |
| `story` | `screen` |
| `studio-shell` | `chrome` |
| `uml` | `board`, `declared`, `layout-engine` |
| `whiteboard` | `map` |
| `workspace` | `session`, `navigation`, `persistence` |

The Application is the composition root and publishes nothing.

A consumer lists the modules it imports in `requires.modules`. It cannot select an interface with `through`:
the TypeScript collector states `dependency_symbols: Unsupported`, so a symbol selector gives `REQUIRES` UNKNOWN
("the profile cannot decide ..."). A `types` or `uses` entry on a grant gives UNKNOWN as well. The module grant
decides which providers a component can reach. The published symbols decide which names it can import from them.
When the collector supports symbol grants, a consumer selects its interfaces and drops its module list.

A binding names the module that the consumer imports. For example, `api` publishes through its facade
`studio-api.ts`, and `workspace` through `workspace.ts` and `contracts.ts`. A symbol moves to its owner when two
modules offer it: the type `JsonValue` is imported from `model`, `ArchitectureTree` from `workspace/contracts.ts`
and `SourcePage` from `api`.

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
each state in different words. `design-model/contracts.ts` owns the type.

## Who owns what

| State or request | Owner |
| --- | --- |
| Transport, reply checks, the closed relation kinds and resolutions | Architecture Client (`studio-api.ts`, `studio-api-source.ts`) |
| Mode, scope, revision, the open type definition and its way back | Workspace |
| The one architecture selection: item, edge, bundle, interface or declared UML entity | Workspace (`selection`, `edge`, `bundle`, `interfaceId`, `entity`) |
| The Story screen, playback, step selection, local evidence and their requests | Story (`story/use-story.ts`), read through its public interface |
| Contract nodes and `requires` relations of the Target scope | Workspace (`workspace/design-data.ts`) |
| Where a person moved a card | Workspace (`positions`) |
| One ELK call for every diagram | `uml/use-placement.ts` |
| Hover, zoom, pan, a drag in progress, open panels, the expanded details of one Inspector section | the component that shows them |

The Shell serves one client module, `api/studio-api.js`: a bundle of the client, its modules and the helpers of ajv. It has no
relative import, so a new module of the client needs no route.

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
| The grant `workspace -> design-interface` is authorized. | `requires` of `workspace/.archkeel.json`, with the consumer `workspace/design-data.ts` | in force |

The theme write was removed, not approved: the theme is React state and a `data-theme` attribute of `.studio-shell`, and Studio code does not write to the document (the Report pages do, in their own scripts).

## Technical dependency: the layout engine

| Item | Fact |
| --- | --- |
| Library | the pinned ELK engine (`elkjs` 0.12.0, `lib/elk.bundled.js`), bundled once into `explorer-app.js` |
| Owner | `uml/layout-engine.ts` (`layoutGraph`): one engine for every board and every map page |
| Used by | `uml/use-placement.ts`, through the `LayoutContext` port (a test can give another engine) |
| Proof of the engine at run time | `tests/ts/placement_api.test.ts` places a drawing that Studio builds and reads it with `readLayout`; a relation to a missing node is refused |
| Proof of the bundle | `test_the_bundle_holds_the_layout_engine_exactly_once` |
| Not proven | that the browser build of ELK behaves as the Node build |

The Contract grammar has no technical-dependency entry. The declaration is text in the component and this table, not an
enforced rule.

## Studio and Shell HTTP contract

The Shell (`src/archkeel/explorer/http/server.py`) serves Studio on `127.0.0.1` only. A request needs the exact
`Host`, no foreign `Origin` and `Sec-Fetch-Site` of `none` or `same-origin`; any other request gets 403.
`tests/test_studio_http_contract.py` compares the lists below with the Shell, `tools/studio_ui.py` and the client.

### Static files (GET)

<!-- studio-routes -->
| Route | Served from | Loaded by |
| --- | --- | --- |
| `/` | `explorer.html` | the browser |
| `/explorer-app.js` | the bundle (built, not committed) | `explorer.html` |
| `/explorer-app.css` | the bundle styles (built) | `explorer.html` |
| `/api/studio-api.js` | `api/studio-api.ts` bundled with its modules and the ajv helpers | the main bundle (external import `*/studio-api.js`) |
| `/explorer-story.css` | `explorer-story.css` | `explorer.html` |
| `/explorer.css` | `explorer.css` | `explorer.html` |
| `/explorer-tokens.css` | `explorer-tokens.css` | `explorer.html` |
<!-- /studio-routes -->

Also served, not by Studio code: `/report.css`, `/report` (native report page), `/archkeel-gaps-*.json`.
Any other path gives 404. A new runtime module that `api/studio-api.js` imports needs a row here and a Shell route.

### Query operations (GET `/api/v1/<operation>?<query>`)

Each reply is JSON. A repeated argument, more than 12 arguments or a path over 4096 characters gives 400.

<!-- studio-operations -->
| Operation | Query arguments Studio sends | Reply type in `studio-api.ts` | Producer |
| --- | --- | --- | --- |
| `overview` | `limit`, `parent?` | `StudioArtifact` after publication; HTTP 202 with `ScanProgress` during the initial scan | `explorer_queries.query` or the startup session |
| `children` | `parent`, `limit`, `cursor?` | `Page<StudioItem>` | `explorer_queries.query` |
| `search` | `text` or `id`, `parent?`, `limit`, `cursor?` | `Page<StudioItem>` | `explorer_queries.query` |
| `relations` | `element`, `kind?`, `direction?`, `limit`, `cursor?`; or `aggregate`, `limit`, `cursor?` | `Page<StudioEdge>`, `AggregatePage` | `explorer_queries.query` |
| `evidence` | `relation`, `limit`, `cursor?` | `EvidencePage` | `explorer_records` |
| `source` | `reference`, `limit`, `start?`, `snapshot?` | source excerpt | `explorer_source` |
| `story` | `id` | `{ items: hop[]; reason? }` (the Shell serves it; the Studio client does not call it) | `explorer_records` |
| `map` | `parent`, `view`, `cursor?`, `limit` | `MapResponse` | `explorer_map` |
| `engineering_review` | `snapshot`, `view`, `cursor?`, `limit` | `HotspotPage` or catalog page containing `ReviewQuestion[]` | `explorer_engineering.read_engineering_review` |
| `callers` | `element`, `cursor?`, `retry?` | `Callers` | `shell-code`, through `explorer/http/callers.py` |
| `atlas` | none | `AtlasData` | `explorer_atlas.read_atlas` |
| `rules` | `cursor?` | `RulePage` | `explorer_verdict` |
| `verification` | `cursor?`, `limit?` | `VerificationPage` | `explorer_verdict` |
| `limitations` | `cursor?`, `snapshot?` | `LimitationPage` | `explorer_verification.read_limitations` |
| `comparison` | none | Current and previous snapshot IDs, change groups and coverage change, or an unavailable reason | `explorer_comparison.compare_verification` |
| `findings` | `rule?`, `component?`, `group_by=pair_cause` or `pair_binding`, or `match` with the same grouping, `consumer?`, `provider?`, `cause`, `observed_binding?` for binding details, `cursor?`, `limit` | `GroupedFindingsPage` or `CanonicalFindingsPage` | `explorer_verification` or `explorer_verdict` |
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

The client polls `overview` on HTTP 202. On **Retry**, it sends `POST /api/v1/startup/retry`
before reading the overview. The server repeats only a failed initial scan.
The client throws `Error(<body text>)` on an HTTP error (`request` in `studio-api.ts`), and `draftStory` reads `{ error }`.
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

### Type aliases and external references

The contract editor sends an alias binding or an external reference through
the same `add_type` operation. The interface diagram and inspector show the
written identity. Neither kind has methods or a lifecycle.

For an alias, select its name under **Dependencies → Alias bindings**.
The editor stages an explicit `uses` entry with no members. The permission
covers only the alias binding (AD-3524). A signature alone grants no alias.
An external type describes a signature without declaring a local owner
or a member permission (AD-3614). The native writer checks each edit.

## Explore without a contract

Choose **Folders** to inspect modules by language, part and path. The file
arrow opens its members. Choose a function or method and open **Call map**.
Select a folder or **All sites** to read callers. Select a call on the right
to inspect its target. **Back** returns to the previous definition.

A scan declaration is a link published by the scan. An index declaration
comes from the code index. Both identify possible targets. Only a resolved
call has a confirmed static target. Check **Incomplete coverage** for limits
and for same-name calls with no linked target.
