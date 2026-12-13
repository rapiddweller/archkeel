# AD-3414: The Workspace owns shared state and requests

AD-3412 made Studio one React application with five responsibilities. A review of the code found
state and requests outside the owner of each responsibility. This record states the owner of each
item and the correction.

## Decision

| Item | Before | Owner now |
| --- | --- | --- |
| Contract nodes and `requires` relations of the Target scope | `shell/use-design-scope.ts` requested them | Workspace (`app/design-data.ts`) |
| Open a type definition or a related item | `inspector/index.tsx` and `Relations.tsx` searched and kept the way back | Workspace commands `openDefinition`, `openRelated`, `goBack` |
| Card positions | two module-level maps in `UmlBoard.tsx` and `MapDiagram.tsx` | Workspace `positions` |
| ELK call | `MapDiagram.tsx` and `uml/use-placement.ts` | `uml/use-placement.ts` |
| Relation kind and resolution | `string` | closed unions in `studio-model.ts`, checked in `studio-api-source.ts` |
| Tab focus in the Inspector panel | `document.getElementById` | element refs |
| First Design scope | the name `component:core` | the first published component with children |

The Inspector shows data and emits intents. It makes no navigation request. Local presentation
state stays local: an open section, a page of evidence, a pan offset.

A request that can become stale uses an effect with a local `active` flag. The Story keeps one
pending `intent`; a new intent, a step or a close replaces it. No ref counter remains.

## The vocabulary

The publisher writes seven relation kinds and ten resolutions. The Architecture Client refuses any
other value. `studio-model.ts` holds the types. `studio-api-source.ts` holds one `Record` for each
type, so the compiler checks that the list and the type agree. The model cannot hold the check: the
Shell serves `studio-api.js` as a separate file and serves no `studio-model.js`. A runtime import
of the model made the page fail without an error message.

## Windows

The Studio check reported 30 windows. This change turns 29 into doors: ref counters, ref
property writes and DOM property writes that had a typed alternative. One window stays: the theme
switch writes `document.documentElement.dataset.theme`. The tests read that attribute, and the
element is outside the React root. The window is not approved.

## Derived interfaces

Studio builds an interface entity for a provider with public names and a consumer. On the published
reply of the Target fixture it builds 6 derived interfaces next to 1 declared. They hold 11
operations, all published public names, no type, and the sources of the published `requires`
edges. Studio adds no fact. It adds the entity, its id and its name. The owner decides whether the
entity stays.

## Not decided here

- `tests/test_explorer_inspector.py` pins `currentReply` and a raw-name fallback for an unlisted
  relation kind. Neither has a production consumer after this change.
- The Studio-to-Shell HTTP interface and the Shell route list are not in the system contract.
- The check of `studio-ui` generation is not part of CI.

## Checks

`tests/test_explorer_client_boundaries.py` checks the vocabulary. `tests/ts/design_interface_projection.test.ts`
checks that derived interfaces add no fact. `tests/test_explorer_design_uml.py` checks the UML board
from its source.
