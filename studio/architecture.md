# Studio architecture

Studio presents the system model and checked stories. The core decides architecture rules and verdicts.

`src/app/main.tsx` is the Studio entry. The Application connects the Workspace and the Studio
shell. Explore connects the measured Whiteboard and Inspector. Design connects the Target UML
board and Inspector.

The Workspace owns the mode, UML view, scope, facet and selection. It reads all map pages through
the Architecture Client before it commits a scope. The Studio shell projects the published Target
records for the design views. The measured Whiteboard draws the active facet. The measured
Inspector reads selection evidence through the Architecture Client.

The Application reads the artifact kind once before it opens the first view. One bridge mounts
the legacy Story and Rules views on demand. The bridge connects Story to its source and evidence
views. Story evidence owns its relation labels and reads published records through the
Architecture Client.

The Studio uses the Report placement library for layout. The offline Report owns its page and
loads the same library independently.

The Architecture Client checks replies before a view uses them. The Studio server does not
publish a schema for its query endpoints. The system contract does not declare an interface for
them.

<!-- archkeel-component-graph -->
```mermaid
flowchart LR
    evidence["legacy-evidence"]
    story --> state
    story --> model
    story --> api
    story --> dom
    state --> model
    state --> workspace
    api --> model
    api --> design-model
    application --> api
    application --> model
    application --> workspace
    application --> studio-shell
    application --> design-inspector
    application --> whiteboard
    application --> inspector
    application --> story
    application --> evidence
    application --> dom
    application --> state
    workspace --> api
    workspace --> model
    workspace --> design-model
    studio-shell --> api
    studio-shell --> model
    studio-shell --> workspace
    studio-shell --> design-model
    studio-shell --> design-board
    studio-shell --> design-interface
    design-interface --> design-model
    design-interface --> model
    design-board --> design-model
    design-inspector --> design-model
    design-model --> model
    whiteboard --> workspace
    whiteboard --> model
    inspector --> workspace
    inspector --> api
    inspector --> model
    evidence --> api
    evidence --> dom
    evidence --> model
    evidence --> state
```
