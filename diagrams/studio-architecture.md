# Studio architecture at commit `a2deb2e0b`

This diagram shows the code as it is. It is not a target.
It comes from `studio/src/**` (61 files), the imports between them, and `studio/architecture-contract.json`.

Evidence:

- Import edges: a static scan of the relative `import`/`export … from` lines of all 61 files. The file edges map to the contract components.
- Contract: `studio/architecture-contract.json` (14 components).
- Verdict: `archkeel validate --config studio/archkeel.toml --json` at this commit gives **FAIL**.
  Findings: 1 assignment, 7 undeclared dependencies, 4 interface-boundary, 64 unapproved runtime windows.

Colour code: red = a known problem. Dashed red = a dependency that the contract does not declare.

## 1. Components and their dependencies

Arrows point from the importing component to the imported component. The number is the count of import statements (file to file).
`APP_LEGACY` is a split of the `application` component: `app/LegacyViews.tsx` and `app/legacy-views.ts`. They carry the legacy DOM path.

```mermaid
flowchart TB
  classDef bad fill:#3b1d1d,stroke:#ff6b6b,color:#ffd6d6,stroke-width:2px
  classDef legacy fill:#2f2a16,stroke:#e0b341,color:#fff1c2,stroke-dasharray:4 3
  classDef ok fill:#16212b,stroke:#5b7fa3,color:#e6eef7

  subgraph STARTUP["startup layer"]
    application["application<br/>App.tsx · main.tsx · Search.tsx<br/>public: none"]:::ok
  end

  subgraph PRESENTATION["presentation layer"]
    shell["studio-shell<br/>ArchitectureTree · DesignCanvas · InspectorPanel · ScopeBar<br/>design-scope.ts · use-design-scope.ts"]:::ok
    whiteboard["whiteboard<br/>index.tsx → Whiteboard<br/>MapDiagram · layout.ts · uml.tsx"]:::bad
    inspector["inspector<br/>index.tsx → Inspector<br/>SignatureType.tsx ⚠ not in contract"]:::bad
    dinsp["design-inspector<br/>DesignInspector · Panels · view-model.ts"]:::ok
    dboard["design-board<br/>UmlBoard · uml-layout · uml-geometry · uml-elements"]:::bad
    story["story<br/>explorer-story*.ts"]:::legacy
    levid["legacy-evidence<br/>explorer-evidence.ts · explorer-rules.ts"]:::legacy
  end

  subgraph LEGACY["Legacy DOM path (imperative DOM, not React)"]
    applegacy["APP_LEGACY<br/>LegacyViews.tsx · legacy-views.ts"]:::legacy
    dom["dom<br/>studio-dom.ts<br/>get(id) at module load"]:::legacy
    state["state<br/>studio-state.ts<br/>global mutable state + known map"]:::legacy
  end

  subgraph FOUNDATION["foundation layer"]
    workspace["workspace<br/>useWorkspace · workspace-state.ts<br/>architecture-tree · map-scope · contracts.ts"]:::ok
    api["api — Architecture Client<br/>studio-api.ts · contract-overview.ts<br/>fetch* functions"]:::ok
    dinterface["design-interface<br/>declared-interface.ts<br/>interfacesFromPublished"]:::ok
    dmodel["design-model<br/>design/contracts.ts<br/>DesignScope · DesignInterface …"]:::ok
    model["model<br/>studio-model.ts · type-shape.ts<br/>StudioItem · MapResponse · StudioEdge · TypeShape"]:::ok
  end

  application -->|5| shell
  application -->|5| workspace
  application -->|2| api
  application -->|2| model
  application -->|1| whiteboard
  application -->|1| inspector
  application -->|1| dinsp
  application -->|1| applegacy

  applegacy -->|2| levid
  applegacy -->|1| story
  applegacy -->|1| dom
  applegacy -->|1| state

  shell -->|6| workspace
  shell -->|4| dmodel
  shell -->|3| dinterface
  shell -->|3| model
  shell -->|2| api
  shell -->|1| dboard

  whiteboard -->|6| workspace
  whiteboard -->|6| model
  inspector -->|10| model
  inspector -->|7| api
  inspector -->|3| workspace
  dinsp -->|4| dmodel
  dinsp -->|2| model
  dboard -->|3| dmodel
  dboard -->|1| model
  dboard -.->|"3 ⚠ undeclared: readLayout, Route"| whiteboard

  story -->|3| dom
  story -->|3| model
  story -->|2| state
  story -->|1| api
  levid -->|2| dom
  levid -->|2| api
  levid -->|1| state
  levid -->|1| model

  state -->|1| model
  state -->|"1 ⚠ imports system"| workspace

  workspace -->|6| model
  workspace -->|3| dmodel
  workspace -->|2| api
  api -->|3| model
  api -->|1| dmodel
  dinterface -->|1| dmodel
  dinterface -->|1| model
  dmodel -->|1| model

  linkStyle 27 stroke:#ff6b6b,stroke-width:3px,stroke-dasharray:5 4
```

Reading the red items:

- `design-board → whiteboard` (3 imports of `whiteboard/layout.ts`). The contract has no `requires` entry and `whiteboard` publishes only `index.tsx`.
- `inspector` holds `SignatureType.tsx`, which no contract component owns.
- `state → workspace`: the global store imports `system` from `app/workspace-state.ts`.

## 2. What each component exposes, and the data it exchanges

"Public" is the `public` list of the contract. "Exports" are the `export` names found in the source. The Types column names the data that crosses the boundary.

| Component | Public (contract) | Main exports | Data types exchanged |
|---|---|---|---|
| model | `studio-model.ts`, `type-shape.ts`, `explorer-story-types.ts` | `StudioItem`, `StudioEdge`, `MapEdge`, `MapResponse`, `DeclaredUml`, `StudioArtifact`, `TypeShape`, `shapeLinks` | wire types of the server |
| api | `studio-api.ts`, `app/contract-overview.ts` | `fetchArtifact`, `fetchMapPage`, `fetchSearch`, `fetchChildren`, `fetchRelations`, `fetchEvidence`, `fetchSource`, `fetchAggregate`, `fetchRules`, `fetchStories`, `fetchStory`, `fetchCallStory`, `draftStory`, `fetchContractNode`, `Page<T>` | `MapResponse`, `StudioItem`, `StudioEdge` in; `Page<StudioItem>` out |
| workspace | six `app/*` files | `useWorkspace`, `Workspace`, `FacetId`, `StudioMode`, `EdgeBundle`, `WhiteboardProps`, `InspectorProps`, `ScopeState` functions (`beginScope`, `finishScope`, `failScope`), `loadArchitectureTree`, `loadMapScope` | `Workspace` (view state), `MapResponse` |
| design-model | `design/contracts.ts` | `DesignScope`, `DesignInterface`, `DesignOperation`, `DesignDataType`, `DesignConsumer`, `DesignDependency`, `ContractNodeView`, `UmlView`, `DesignBoardProps`, `DesignInspectorProps` | the Design projection |
| design-interface | `design/declared-interface.ts` | `interfacesFromPublished`, `derivedInterfaceId`, `InterfaceProjection` | `DeclaredUml` + `DesignDependency[]` → `DesignInterface[]` |
| studio-shell | five `shell/*` files | `useDesignScope`, `scopeFromPublished`, `interfacesForScope`, `contractExport`, `DesignCanvas`, `ArchitectureTree`, `ScopeBar`, `InspectorPanel` | `Workspace` → `DesignScope` |
| design-board | `design/UmlBoard.tsx` | `UmlBoard`, `buildUmlLayout`, `buildInterfaceLayout` | `DesignScope` → UML drawing |
| design-inspector | `inspector/design/DesignInspector.tsx` | `DesignInspector`, `ContractJsonView`, `interfaceModel`, `componentModel` | `DesignScope` + selection |
| whiteboard | `whiteboard/index.tsx` | `Whiteboard`, `MapDiagram`, `UmlDiagram`, `readLayout`, `Route` | `MapResponse` (+ `DeclaredUml`) → map |
| inspector | `inspector/index.tsx` | `Inspector`, `ObservedSurface`, `SignatureType`, `Relations`, `Source` | `StudioItem`, `MapEdge`, `EdgeBundle` |
| story | `explorer-story.ts` | `createStory` | `CheckedStory`, `StoryHop` |
| legacy-evidence | `explorer-evidence.ts`, `explorer-rules.ts` | `createEvidenceView`, `showRules` | `RulePage`, `EvidencePage` |
| dom / state | `studio-dom.ts` / `studio-state.ts` | `get`, `viewport`, `cards`, `details` / `state`, `known`, `label` | DOM nodes; `StoryHop[]` |

## 3. The data types and how they connect

Fields that carry no data in the Design path are not drawn. `StudioItem` has more than 40 optional fields and serves both modes.

```mermaid
classDiagram
  direction LR
  class MapResponse {
    snapshot
    parent
    view
    items: StudioItem[]
    groups: StudioItem[]
    edges: MapEdge[]
    scope_chain: StudioItem[]
    scope_counts
    scope_complete
    declared_uml: DeclaredUml
  }
  class StudioItem {
    id name kind parent
    public / public_names
    parameters: name, annotation, shape
    returns, returns_shape, returns_error_index
    enum_members
    about 40 optional fields
  }
  class StudioEdge {
    id source target kind resolution
    through, rationale, provenance
    evidence[]
  }
  class MapEdge {
    scope_class origin drawn
  }
  class DeclaredUml {
    entities: DeclaredEntity[]
    relationships: DeclaredRelationship[]
  }
  class TypeShape {
    shape: named or applied
    binding
    definition_element
  }
  class Workspace {
    mode view facet
    scope: StudioItem[]
    response: MapResponse
    selection interfaceId edge bundle
    open() select() setView() setMode()
  }
  class DesignScope {
    view: UmlView
    owner members context
    dependencies: DesignDependency[]
    provider
    contracts: Map of ContractNodeView
    interfaces: DesignInterface[]
  }
  class DesignInterface {
    id name origin providerId
    consumers: DesignConsumer[]
    operations: DesignOperation[]
    dataTypes: DesignDataType[]
    proposal
  }
  class DesignOperation {
    name visibility
    parameters: name, type
    returns
  }
  class DesignDataType {
    name kind qualifiedName
    referencedBy
    no fields
  }
  class DesignDependency {
    edge: MapEdge
    source target
    through rationale
  }

  MapEdge --|> StudioEdge
  MapResponse "1" o-- "*" StudioItem
  MapResponse "1" o-- "*" MapEdge
  MapResponse "1" o-- "0..1" DeclaredUml
  StudioItem ..> TypeShape : parameters, returns_shape
  Workspace "1" o-- "0..1" MapResponse
  Workspace "1" o-- "*" StudioItem : scope, selection
  DesignScope ..> Workspace : projected by useDesignScope
  DesignScope "1" o-- "*" DesignDependency
  DesignScope "1" o-- "*" DesignInterface
  DesignDependency --> MapEdge
  DesignInterface "1" o-- "*" DesignOperation
  DesignInterface "1" o-- "*" DesignDataType
  DesignInterface ..> DeclaredUml : built from
```

## 4. How the data flows, Explore and Design

```mermaid
flowchart LR
  classDef bad fill:#3b1d1d,stroke:#ff6b6b,color:#ffd6d6,stroke-width:2px
  classDef legacy fill:#2f2a16,stroke:#e0b341,color:#fff1c2,stroke-dasharray:4 3

  server[("Studio server<br/>/api/v1/overview · map · search · children<br/>relations · evidence · source · rules · stories")]
  client["api: Architecture Client<br/>fetchArtifact · fetchMapPage · fetchSearch<br/>fetchChildren · fetchRelations · fetchEvidence<br/>fetchSource · fetchRules · fetchContractNode"]
  ws["workspace: useWorkspace<br/>Workspace: mode · view · facet · scope · selection"]
  server -->|JSON| client
  client -->|"MapResponse · Page of StudioItem · StudioEdge"| ws

  subgraph EXPLORE["Explore mode (measured snapshot)"]
    wb["whiteboard: Whiteboard → MapDiagram<br/>and UmlDiagram (DeclaredUml)"]:::bad
    insp["inspector: Inspector<br/>reads more evidence through the client"]
  end
  ws -->|"WhiteboardProps: MapResponse, facet"| wb
  ws -->|"InspectorProps: StudioItem, MapEdge, EdgeBundle"| insp
  insp -->|"fetchRelations · fetchEvidence · fetchSource · fetchSearch"| client

  subgraph DESIGN["Design mode (target contract)"]
    sc["studio-shell: useDesignScope<br/>scopeFromPublished · interfacesForScope"]
    di["design-interface: interfacesFromPublished"]
    board["design-board: UmlBoard<br/>buildUmlLayout / buildInterfaceLayout"]:::bad
    dinsp["design-inspector: DesignInspector<br/>ContractJsonView"]
  end
  ws -->|Workspace| sc
  sc -->|"fetchRelations · fetchContractNode"| client
  sc --> di
  di -->|"DesignInterface[]"| sc
  sc -->|"DesignScope"| board
  sc -->|"DesignScope"| dinsp
  board -. "3 imports: readLayout, Route ⚠" .-> wb

  subgraph LEGACY["Legacy DOM path"]
    lv["app/LegacyViews.tsx + legacy-views.ts"]:::legacy
    st["story · legacy-evidence"]:::legacy
    dom["studio-dom.ts + studio-state.ts<br/>(document.getElementById at load)"]:::legacy
  end
  app["application: App.tsx"] -.->|"mounts on demand (Story, Rules)"| lv
  app --> ws
  lv --> st --> dom
  st -->|"fetchStory · fetchRules · fetchEvidence"| client
```

## 5. Known problems, with evidence

| # | Problem | Evidence |
|---|---|---|
| 1 | Two UML renderers. `whiteboard/uml.tsx` (186 lines) draws `DeclaredUml` with its own `signature()`, `memberVisibility()` and its own `UmlView = "interfaces" \| "classes"`. `design/UmlBoard.tsx` (268 lines; with `uml-elements`, `uml-geometry`, `uml-layout` `design/*.ts*` has 1162 lines) draws `DesignScope`. Both use `@xyflow/react`. The type name `UmlView` exists twice with different meanings (`whiteboard/uml.tsx:9`, `design/contracts.ts:4`). Helper logic is also duplicated: `signatureLine` in `design/uml-layout.ts:181` and `inspector/design/view-model.ts:152`; `interfaceModel` in `design/uml-layout.ts:8` and `inspector/design/view-model.ts:196`. | `whiteboard/index.tsx:8,49` uses `UmlDiagram`; `shell/DesignCanvas.tsx:4` uses `UmlBoard` |
| 2 | Legacy DOM path. `app/LegacyViews.tsx` and `app/legacy-views.ts` mount `explorer-story*.ts`, `explorer-evidence.ts` and `explorer-rules.ts`. These read the DOM through `studio-dom.ts` (`get("viewport")` runs at import: `studio-dom.ts:10`) and keep global state in `studio-state.ts`. React and imperative DOM code share one page. | `app/legacy-views.ts:4-5`; `explorer-story.ts:2-3`; `explorer-evidence.ts:2-3`. ArchKeel: 40 of the 64 unapproved runtime windows are in `story` (31), `dom` (5) and `legacy-evidence` (4). `application` holds 13 more. |
| 3 | `design → whiteboard/layout` import. Design code imports `readLayout` and `Route` from the Whiteboard. The Whiteboard does not publish `layout.ts`, and the contract does not allow the dependency. | `design/UmlBoard.tsx:5`, `design/uml-elements.tsx:3`, `design/uml-geometry.ts:2`. ArchKeel: `STUDIO-COMPLETE-REQUIRES` FAIL (4 of 7 findings) and `STUDIO-INTERFACE-BOUNDARY` FAIL (4 findings). |
| 4 | `inspector/SignatureType.tsx` has no owner in the contract. | ArchKeel: `STUDIO-ASSIGNMENT-COMPLETE` FAIL, "module has no unique owner". |
| 5 | Two more undeclared dependencies: `design-board → model` (`uml-layout.ts`) and `design-inspector → model` (`parts.tsx`, `view-model.ts`). | ArchKeel: `STUDIO-COMPLETE-REQUIRES` (the other 3 of 7 findings: 1 for `design-board`, 2 for `design-inspector`). |
| 6 | `StudioItem` is one wide type (more than 40 optional fields) for both modes. The Design path reads only a few of them. | `studio-model.ts:3-47` |
| 7 | The measured Whiteboard and the Design board do not share one UML model. The Design `DesignDataType` has no field list, because the server does not publish fields (see the Studio screenshots). | `design/contracts.ts:44-50` |

Not found: a cycle between components. `STUDIO-NO-COMPONENT-CYCLES` reads UNKNOWN, because 64 unapproved windows leave the scan incomplete. This is not a PASS.
