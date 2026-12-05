# Studio architecture

Studio presents the system model and checked stories. The core decides architecture rules and verdicts.

`explorer-startup.ts` is the only page entry. It binds page controls and connects feature actions
before it opens the first view. Other modules do not import it.

The Target Workspace root owns its scope, snapshot revision, selection and request sequence. It
uses the existing map-scope loader and React Flow component. Startup mounts it after artifact
identification.

Other artifact views keep the existing navigation and state modules. Navigation requests focused
connections. The map receives actions to open scopes, select items and inspect evidence. Navigation
adds the story panel after the map notes. Story receives actions to inspect evidence and open source.
The feature modules do not import navigation.

The navigation reads the artifact kind of the overview once at start (`explorer-artifact.ts`).
The map draws the relations of one facet from the published records (`explorer-map-edges.ts`).
It decides no relation and no verdict ([AD-3206](../docs/architecture/decisions/ad-3206-studio-draws-relations-by-facet-and-reads-the-artifact-kind.md)).

The API checks the source reply before navigation renders it. The Studio server does not publish
a schema for its query endpoints. The system contract does not declare an interface for them.

<!-- archkeel-component-graph -->
```mermaid
flowchart LR
    n_0["navigation"]
    n_1["map"]
    n_2["story"]
    n_3["state"]
    n_4["model"]
    n_5["api"]
    n_6["dom"]
    n_7["startup"]
    n_0 --> n_1
    n_0 --> n_3
    n_0 --> n_4
    n_0 --> n_5
    n_0 --> n_6
    n_1 --> n_3
    n_1 --> n_4
    n_1 --> n_5
    n_1 --> n_6
    n_2 --> n_1
    n_2 --> n_3
    n_2 --> n_4
    n_2 --> n_5
    n_2 --> n_6
    n_3 --> n_4
    n_5 --> n_4
    n_6 --> n_3
    n_7 --> n_0
    n_7 --> n_1
    n_7 --> n_2
    n_7 --> n_3
    n_7 --> n_6
```
