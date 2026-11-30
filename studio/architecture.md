# Studio architecture

Studio presents the system model and checked stories. The core decides architecture rules and verdicts.

`explorer-startup.ts` is the only page entry. It binds page controls and connects feature actions
before it opens the first view. Other modules do not import it.

## Build and page launch

The reviewed commands are `make -f studio/build.mk UV=uv studio-ui-generate` and
`make -f studio/build.mk UV=uv studio-ui-check`. The default Makefile includes the same recipes.
The recipes install the pinned compiler with npm.
The install disables lifecycle scripts and workspace selection. It clears `NODE_OPTIONS` and `NODE_PATH`.
`tools/studio_ui.py` clears the same options and starts the pinned compiler with `--project studio`.
No package script, env file or Node preload starts in this compiler launch. With
`NODE_ENV=development`, the compiler can load `source-map-support` from the same lockfile.

The installed Python server serves `explorer.html` and its listed assets. The page loads
`explorer-startup.js` and its ES module imports. It also loads `elkjs-0.12.0.bundled.js`,
`report-placement.js`, and `report-layout.js`. The installed page does not need Node.
`fixtures/L-nest-realworld` has its own package and launch. The reviewed commands do not select it.

The contract premise `P-STUDIO-NODE-LAUNCH` binds the Node launch inputs to their digests.
`studio/build.mk` contains the install and build recipes. Edits to unrelated Makefile targets do
not expire the premise. An input change holds the structural rules until review. The collector
still checks the Studio source and imports, resolves each named preload, and reads browser writers.

## Components

Navigation reads the map view and requests focused connections. The map receives actions to open
scopes, select items and inspect evidence. Navigation adds the story panel after the map notes.
Story receives actions to inspect evidence and open source. The feature modules do not import
navigation.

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
