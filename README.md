# Studio acceptance evidence, commit `a2deb2e0b`

This branch is a pinned evidence store for PR #2470. It holds only screenshots, diagrams and this index.
It is not a PR and must not merge. The repository rule AD-282 keeps evidence out of the main history.
Always use the commit-pinned links of the PR comment, not the branch name.

- Studio code: `a2deb2e0b` (`lead/react-studio-int`, "Show published interfaces in the Studio Interface view").
- Browser: Chrome, headless, 1440 × 900, dark theme. Three images use the light theme and say so.
- No response was changed. Every image is a real Studio page that reads a real local Studio server.
- The images carry a label in the file name.

| Label | Data source | Meaning |
|---|---|---|
| `FIXTURE` | `fixtures/archkeel-target`, Studio started with `--target` | The Target artifact (contract revision `cfa0013c`). It is an illustrative model from the owner mock, not the ArchKeel contract. It has no measured scan. Only the signature of `evaluate` is real (see the README of the fixture). |
| `REAL` | The measured ArchKeel snapshot `4497b8c6` of this commit, started with `docs/architecture/architecture-system.json` | The Verification artifact: real source facts. Scan coverage is incomplete, and Studio says so on every page. This snapshot has **no compiler evidence**, so Rust types are not linked. |
| `REAL-TYPELINKS` | The measured ArchKeel snapshot `f3aa3677` of the older tree `879f93052` (the tree of the Rust type-link work), with the Studio UI of `a2deb2e0b` | The same kind of real measurement, with compiler evidence. It is the only snapshot that shows real Rust type links. The rustc facts of that tree came from the existing facts cache of the earlier run. The `a2deb2e0b` tree itself was not built. |

## Screenshots

### 1. System overview

| File | Label | What it shows |
|---|---|---|
| [FIXTURE-01-system-overview.png](screenshots/FIXTURE-01-system-overview.png) | FIXTURE | System UML component diagram (Design mode): `studio`, `shell`, `core`, `report-explorer`. |
| [REAL-01-system-overview.png](screenshots/REAL-01-system-overview.png) | REAL | Explore mode, Imports facet: four parts of ArchKeel, with the "coverage incomplete" notice. |
| [REAL-02a-structure-view.png](screenshots/REAL-02a-structure-view.png) | REAL | The Structure facet at system scope. |

### 2. Module overview and internal components

| File | Label | What it shows |
|---|---|---|
| [FIXTURE-02a-module-overview-components.png](screenshots/FIXTURE-02a-module-overview-components.png) | FIXTURE | Components level: the components of `core`. |
| [FIXTURE-02b-model-internal-components.png](screenshots/FIXTURE-02b-model-internal-components.png) | FIXTURE | Internal level of `model`: package frame with `assembly`, `inventory`, `coverage`, `facts` and the outside `contract`. |
| [REAL-02c-rust-core-drilled-components.png](screenshots/REAL-02c-rust-core-drilled-components.png) | REAL | Drill-in on `Rust core`: ten layers with their relations (the measured map, not UML). |

### 3. Provided and required interfaces in UML notation (ball and socket)

| File | Label | What it shows |
|---|---|---|
| [FIXTURE-03-ball-and-socket-Evaluation.png](screenshots/FIXTURE-03-ball-and-socket-Evaluation.png) | FIXTURE | `Evaluation`: provider `eval` (ball), consumers `orchestration` and `publisher` (sockets), the `«interface»` classifier and the three referenced types. |
| [FIXTURE-09-light-ball-and-socket.png](screenshots/FIXTURE-09-light-ball-and-socket.png) | FIXTURE, light theme | The same view in the light theme. |

The Explore (REAL) mode has no ball-and-socket view. Design mode is disabled for a measured snapshot.
[REAL-03-interfaces-facet-rust-core.png](screenshots/REAL-03-interfaces-facet-rust-core.png) shows what Explore has instead: the Interfaces facet. It draws 0 relations at this scope.

### 4. Interface inspector: operations, parameters, return types, errors

| File | Label | What it shows |
|---|---|---|
| [FIXTURE-04a-interface-inspector-top.png](screenshots/FIXTURE-04a-interface-inspector-top.png) | FIXTURE | Inspector of the selected `Evaluation` interface: "Proposed (planned)", provider, operations. |
| [FIXTURE-04b-interface-inspector-operations.png](screenshots/FIXTURE-04b-interface-inspector-operations.png) | FIXTURE | The same inspector, scrolled to the operation line and the data types. |
| [FIXTURE-04c-provider-component-inspector.png](screenshots/FIXTURE-04c-provider-component-inspector.png) | FIXTURE | Inspector of the provider `eval`: provided interfaces. |
| [FIXTURE-04d-consumer-required-interface-inspector.png](screenshots/FIXTURE-04d-consumer-required-interface-inspector.png) | FIXTURE | Inspector of the consumer `orchestration`: required interfaces and providers. |
| [REAL-TYPELINKS-01-decide_run-operation-type-links.png](screenshots/REAL-TYPELINKS-01-decide_run-operation-type-links.png) | REAL-TYPELINKS | The real `decide_run`: five parameters, return type and error type, each type as a link where the compiler resolved it. |

Published for an interface (FIXTURE):

- The operation as one text line: `+ evaluate(model: &Model, hold: Option<&Reason>): Vec<Outcome>`. The line is the signature text of the contract. It is not verified against the code (the page says so).
- The name, kind and qualified name of each referenced type, and the operation that references it.
- The provider and the consumers, with the basis (`declared call` or `requires, through (text)`).

**Not published:**

- No error list for an interface. There is no `throws` or error type for `evaluate`. The Inspector does not draw an error row for a declared interface.
- No separate parameter table. Parameters appear only inside the signature text.

For a real operation (REAL-TYPELINKS) the Inspector shows `Error type: Option<RunGap>`. It exists only when the Collector supplied `returns_error_index`. For `evaluate` the field is absent. A string error type (`ingest_typed` returns `String`) shows as "external, no source in scan" without a link.

### 5. Data types, fields and type references

| File | Label | What it shows |
|---|---|---|
| [FIXTURE-05-data-types-and-consumers.png](screenshots/FIXTURE-05-data-types-and-consumers.png) | FIXTURE | Inspector scrolled to the consumers and providers (the `Model`, `Reason`, `Outcome` type list is in 04b). |
| [REAL-TYPELINKS-02-RunGap-definition-from-type-link.png](screenshots/REAL-TYPELINKS-02-RunGap-definition-from-type-link.png) | REAL-TYPELINKS | Click on the `RunGap` link in `decide_run`: enum `RunGap`, visibility `written pub`, variants `Scope, Rule, NotPass`, module and source line `native/eval/src/run_proof.rs:35`. |
| [REAL-TYPELINKS-03-ingest_typed-operation-type-links.png](screenshots/REAL-TYPELINKS-03-ingest_typed-operation-type-links.png) | REAL-TYPELINKS | `ingest_typed`: `Reply` and `Ingested` are links. `F` is a "hidden generic binder". `String` is external. |
| [REAL-TYPELINKS-04-Reply-definition-from-type-link.png](screenshots/REAL-TYPELINKS-04-Reply-definition-from-type-link.png) | REAL-TYPELINKS | Click on `Reply`: struct, visibility `written pub`, module `native.archkeel_facts.envelope`, source `native/facts/src/envelope.rs:37`. |

Published for a data type: name, kind (`class`, `struct`, `enum`), qualified name, "referenced by" operations, visibility, enum variants, owning module, source site.
**Not published:** the fields of a struct or class. Studio draws no field list and invents none. The Design `DesignDataType` has no field member. The Inspector says "Unknown: type uses are not published" for the "Used by" list of a type.

### 6. Explore and Design mode

| File | Label | What it shows |
|---|---|---|
| [FIXTURE-06-design-mode-explore-disabled-reason.png](screenshots/FIXTURE-06-design-mode-explore-disabled-reason.png) | FIXTURE | Design mode is active. Explore is disabled, and the reason is visible: "No measured scan is loaded. Start Studio on a project to measure it." |
| [REAL-01-system-overview.png](screenshots/REAL-01-system-overview.png) | REAL | Explore mode is active. Design is disabled. The code gives the reason "Design edits a Target contract tree. Start Studio with --target." The page in this image does not show it. |

The two modes never work on the same artifact. A Target serves Design only. A measured snapshot serves Explore only.

### 7. Whiteboard and tools

| File | Label | What it shows |
|---|---|---|
| [FIXTURE-07-whiteboard-tools-pan-active.png](screenshots/FIXTURE-07-whiteboard-tools-pan-active.png) | FIXTURE | The tool column with the Pan tool active. The canvas moved by a real drag of 60 × 40 px. |
| [FIXTURE-08-light-system-overview.png](screenshots/FIXTURE-08-light-system-overview.png) | FIXTURE, light theme | System view in the light theme. |
| [REAL-09-light-rust-core.png](screenshots/REAL-09-light-rust-core.png) | REAL, light theme | The light theme in Explore. The map canvas and the legend stay dark in the light theme. |

Tools, read from the page (`aria-label`, `disabled`, `title`). A native `title` tooltip does not appear in a headless screenshot, so the table is the evidence:

| Tool | State | Reason (the `title` text) |
|---|---|---|
| Select | enabled | |
| Pan | enabled | |
| Add component | **disabled** | Authoring needs the Contract Writer. Not available in this build. |
| Add dependency | **disabled** | the same |
| Add interface | **disabled** | the same |
| Add note | **disabled** | the same |
| Undo | **disabled** | the same |
| Redo | **disabled** | the same |

The Inspector footer says: "Authoring and MCP editing: not available in this build."

### 8. Presentation of architecture findings

| File | Label | What it shows |
|---|---|---|
| [REAL-08-verification-findings-rules-panel.png](screenshots/REAL-08-verification-findings-rules-panel.png) | REAL | `More → Rules`: "Historical: FAIL · fresh", then one line per rule (`rule id: status · reason`). |

What the panel shows: the overall verdict, and for each rule the status (PASS or UNKNOWN in the first page) and, for some rules, the action text. A "More rules" button pages the list.
What it does not show: the violation sites, the cause or the evidence of a FAIL, and any link from a rule to the map or the Inspector.
The rule panel is part of the legacy DOM path (`app/LegacyViews.tsx`, `explorer-rules.ts`).
The footer reads "Verification". The page also carries the notice "Snapshot coverage incomplete or unknown; connections may be missing."

### 9. The measured ArchKeel with real Rust type links

Search for `decide_run` and `ingest_typed` in the Studio search, then click the type links (label REAL-TYPELINKS).

| Step | File |
|---|---|
| Same snapshot without compiler evidence: types are "no compiler evidence", no links | [REAL-10b-decide_run-inspector-no-compiler-evidence.png](screenshots/REAL-10b-decide_run-inspector-no-compiler-evidence.png) |
| `decide_run` with links | [REAL-TYPELINKS-01](screenshots/REAL-TYPELINKS-01-decide_run-operation-type-links.png) |
| Link `RunGap` | [REAL-TYPELINKS-02](screenshots/REAL-TYPELINKS-02-RunGap-definition-from-type-link.png) |
| `ingest_typed` with links | [REAL-TYPELINKS-03](screenshots/REAL-TYPELINKS-03-ingest_typed-operation-type-links.png) |
| Link `Reply` | [REAL-TYPELINKS-04](screenshots/REAL-TYPELINKS-04-Reply-definition-from-type-link.png) |

Finding: a Studio started the plain way (`studio --config …`, no `ARCHKEEL_ALLOW_BUILD=1`) gives no type links. The links need compiler evidence (`cargo check` with the rustc-facts driver; the earlier work allowed up to 45 minutes for the first run). A reviewer who starts Studio on this commit without the build permission sees REAL-10b, not the links.

## Studio architecture diagram (derived from the code)

| File | What it shows |
|---|---|
| [studio-architecture.md](diagrams/studio-architecture.md) | Mermaid source (GitHub renders it), the interface table, the data model, the data flow and the problem list with evidence. |
| [studio-architecture-1-components.png](diagrams/studio-architecture-1-components.png) / [.svg](diagrams/studio-architecture-1-components.svg) | Components and the import counts between them. |
| [studio-architecture-3-data-types.png](diagrams/studio-architecture-3-data-types.png) / [.svg](diagrams/studio-architecture-3-data-types.svg) | `StudioItem`, `MapResponse`, `StudioEdge`, `Workspace`, `DesignScope`, `DesignInterface` and their links. |
| [studio-architecture-4-data-flow.png](diagrams/studio-architecture-4-data-flow.png) / [.svg](diagrams/studio-architecture-4-data-flow.svg) | Server → Architecture Client → Workspace → Explore and Design views, and the legacy path. |

Known problems, all marked in red or amber in the diagrams:

1. Two UML renderers: `whiteboard/uml.tsx` and `design/UmlBoard.tsx` (and duplicated `signatureLine`, `interfaceModel`).
2. Legacy DOM path: `app/LegacyViews.tsx`, `app/legacy-views.ts`, `studio-dom.ts`, `studio-state.ts`.
3. `design → whiteboard/layout` import (not declared, not published).
4. `inspector/SignatureType.tsx` has no owner in the contract.

Measured by ArchKeel on the Studio itself at this commit (`archkeel validate --config studio/archkeel.toml`): the verdict is **FAIL**.
`STUDIO-ASSIGNMENT-COMPLETE` FAIL (1: `SignatureType.tsx`). `STUDIO-COMPLETE-REQUIRES` FAIL (7: 4 on `design-board → whiteboard`, 1 on `design-board → model`, 2 on `design-inspector → model`).
`STUDIO-INTERFACE-BOUNDARY` FAIL (4, all on `whiteboard/layout.ts`). `WINDOWS-ACCEPTED` FAIL (64 unapproved runtime windows; 40 of them in `story`, `dom` and `legacy-evidence`).
`STUDIO-LAYER-ORDER` and `STUDIO-NO-COMPONENT-CYCLES` read UNKNOWN. `STUDIO-FILE-SIZE` PASS.

## Implemented in Studio compared with the owner mock

The mock is `ArchKeel_Studio_UML_Whiteboard.html` (owner file, not in this repository). The mock is a simulation with local data. Status: implemented, partial, missing.

| Mock feature | Status | Note |
|---|---|---|
| Explore / Design switch | implemented | Each mode needs its own artifact (see section 6). |
| UML levels System / Components / Internal / Interface | implemented | Design on a Target only. |
| Ball-and-socket provided and required interfaces | implemented | Interface level, for declared interfaces. A derived interface (public names only) has no signature. |
| Interface inspector with operations, parameters, return | partial | One signature text line. No parameter table. No error list. |
| Data types with fields | partial | Name, kind, qualified name, "referenced by". No fields: the server does not publish them. |
| Architecture tree, search, outside scope, workspace panel | implemented | |
| Tool Select and Pan | implemented | |
| Tools Add component / dependency / interface / note, Undo, Redo | partial | The buttons exist and are disabled with a reason. No function. |
| Tool Arrange (☷) | missing | No button. |
| Zoom, fit | implemented | No percent readout. |
| Legend | implemented | |
| Inspector and Contract JSON tabs | implemented | Read-only. |
| Drag a card to place it | partial | The card moves in the session. The position is not stored. |
| Layout stored in the `presentation` section of the contract | missing | The Studio has no code that reads or writes it. |
| Export contract tree | partial | One JSON download (`archkeel-contract-tree.json`). The mock builds a ZIP of files. |
| MCP collaboration panel (agent add module, arrange, stale edit) | missing | The footer says "not available in this build". |
| Add dialogs (name, responsibility, Cancel / Apply) | missing | |
| Checkpoint, restore, stale-edit check | missing | |

Only in Studio, not in the mock: Explore on a measured snapshot, the Rules panel, Rust type links, the observed surface, evidence and source views, Stories, light theme.

## How this was produced

1. `git worktree add --detach` of `a2deb2e0b`. The `node_modules` and `native/target` folders are read-only symlinks to the integration worktree. No `npm ci`. No Rust build.
2. The bundle: `uv run --locked python tools/studio_ui.py`.
3. FIXTURE server: `python -m archkeel.cli studio --target --root fixtures/archkeel-target --no-open --json --port 18741`.
4. REAL server: `python -m archkeel.cli studio --config docs/architecture/architecture-system.json --no-open --json --port 18742` (own cache directory).
5. REAL-TYPELINKS server: the same command with `--root` set to the older tree `879f93052`, with `ARCHKEEL_ALLOW_BUILD=1` and the existing facts cache.
6. Chrome over the DevTools protocol (the helpers of `tests/explorer_support.py`), viewport 1440 × 900. Real mouse events for the diagram clicks.
7. The diagrams: static scan of the relative imports of the 61 files of `studio/src`, mapped to the components of `studio/architecture-contract.json`. Rendered with Mermaid 11 in Chrome.
8. All servers were stopped at the end.

Not verified: the Studio was not run with a screen reader or on another browser. The light theme was captured once for each artifact.
