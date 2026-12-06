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
| Application | `app/App.tsx`, `main.tsx`, `Search.tsx`, `RulesPanel.tsx` | Mounts Studio and connects the other four to page controls. |
| Architecture Client | `studio-api.ts`, `studio-api-source.ts`, `app/contract-overview.ts` | Requests and checks every reply. |
| Workspace | `app/workspace*.ts`, `design-data.ts`, `architecture-tree.ts`, `design-navigation.ts`, `map-scope.ts`, `contracts.ts` | Owns the mode, UML view, scope, facet, selection, revision, card positions, the Target design data and the request order. |
| Whiteboard | `whiteboard/`, `uml/`, `shell/` | Draws the published map and every UML diagram. Holds no request and no shared state. |
| Inspector | `inspector/`, `inspector/design/` | Explains one selection with its published evidence. Emits the intent to open another item. |

The Story is a view of the Application. It shows checked stories, their evidence and source.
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
| Mode, scope, selection, revision, the open type definition and its way back | Workspace |
| Contract nodes and `requires` relations of the Target scope | Workspace (`app/design-data.ts`) |
| Where a person moved a card | Workspace (`positions`) |
| One ELK call for every diagram | `uml/use-placement.ts` |
| Open or closed panels, the expanded details of one Inspector section | the component that shows them |

The Shell serves a fixed list of runtime modules: `studio-api.js`, `studio-api-source.js` and
`type-shape.js`. A new runtime import from `studio-api.js` must name one of them, or the page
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
