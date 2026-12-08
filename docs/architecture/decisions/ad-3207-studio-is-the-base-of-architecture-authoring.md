# AD-3207 Studio is the base of Architecture Authoring (design note, not built)

**Decision.** Authoring grows from the existing Studio. It adds no second
viewer, no second layout and no second architecture semantic. Studio presents.
The authoring operations of Slice 3 validate and write. Studio sends a typed
request with the expected revision and shows the reply. It never decides.

**Minimal interactions and what each one reuses.**

| Interaction | Studio part that it reuses | Missing |
|---|---|---|
| Add component | Tile (`planned` style), band layout, structure tree, inspector | Create button, name field, write operation, new tile appears after reply |
| Edit responsibilities and forbidden responsibilities | Selection (`select`), inspector (`details`) | Text fields in the inspector, per-field refusal text |
| Define public interfaces | Port group on the tile, ports list in the inspector | Add and remove a name, check against the declared module |
| Connect a dependency | Facet Declared, edge layer, `showEvidence` | Connect gesture (drag or two clicks), keyboard path, cycle refusal text |
| Validate | Counter line, relation list, notice row | Typed `validate` operation, list of refusals with a path to the element |
| Apply | Banner with the contract revision | Apply button, stale-revision refusal, new revision after reply |

**Shared with the Shell.** The page tokens (`/explorer-tokens.css`), the readable
names (`core_words.readable`) and the Shared Query operations. The standalone HTML
Report is removed from 5.0. Studio bundles its own layout engine (`uml/layout-engine.ts`).

**What stays out.** Layout preference is presentation data and is never policy.
Move and delete wait for the write protection of the Slice 3 plan. The HTTP
API of Studio is read only. Authoring adds typed write operations to the same
server and to MCP. It adds no generic dispatcher.

**Missing in Studio before authoring starts.** An edit mode that can be left.
A draft state with the base revision. A refusal view. A test that Studio and MCP
show the same revision after one write.

**Reason.** Selection, inspector, layout, facets and the artifact banner
already carry a Target without a scan. Authoring adds input to them and keeps
one source of truth for meaning.

## Requirements kept from the closed prototype (PR #2481)

The prototype `prototypes/studio-whiteboard` is closed and not migrated. Its simulated Writer and
simulated MCP are not used. These requirements stay. Status: COVERED (production test or Core),
OPEN (not yet in production), NOT CLAIMED (with the reason).

| # | Requirement | Status |
|---|---|---|
| 1 | Four UML views (System, Components, Internal, Interface) come from the contract tree. There is no second semantic model. | COVERED: `workspace/design-navigation.ts`; `tests/ts/design_uml_layout.test.ts`, `design_uml_interface.test.ts`, `tests/test_explorer_v6_views_browser.py` |
| 2 | The Inspector edits responsibilities, layer, lifecycle, interfaces, typed operations, data types and grants. | OPEN: the Writer exists (Core request `contract_edit`); Studio has no edit forms |
| 3 | One Writer serves the Inspector and the agent. It refuses a stale revision and an edit that adds a schema or SM problem. | COVERED in Core and MCP: `tests/test_cli_contract_edit.py` (stale gives the current revision; two edits from one revision apply once; MCP gives the typed answer). OPEN in Studio: the Inspector does not call it yet |
| 4 | The review schema and the SM checks validate every edit. | COVERED: Core `native/contract` (read and semantic checks); Studio shows with standard ajv output: `tests/test_studio_validator_baseline.py`, `test_studio_validator_standard_ajv_differential.py` |
| 5 | A Changes tab shows the draft against the loaded revision. | OPEN: Studio has no draft state and no base revision |
| 6 | Export and load of the contract tree. | Export COVERED (`Export contract tree`, `tests/ts/design_declared_v6.test.ts`). Load NOT CLAIMED: Studio reads the tree from the Shell (`archkeel studio --target`), not from a file in the browser |
| 7 | `observed` and `verified` show "no data" without a snapshot or an Eval result. | COVERED: `tests/test_explorer_target_browser.py` (a Target shows no verdict surface); `tests/ts/verification_model.test.ts` and `tests/test_explorer_verification_query.py` (a Discovery has no verdict) |
| 8 | Build or reuse: ELK, React Flow, ajv. No own layout, drawing or validator. | COVERED: `uml/layout-engine.ts` (elkjs), React Flow, standard ajv standalone; `test_the_bundle_holds_the_layout_engine_exactly_once` |
| 9 | Layout positions are presentation data. | NOT CLAIMED: the prototype stored positions in a layout file next to the contract; the review left that location open, and Studio stores no position |
| 10 | Studio and MCP show the same revision after one write. | OPEN (also in the list above): no Studio write path yet |

OPEN items as issue titles: "Studio: Inspector forms send typed edits to the Writer and show a stale-revision refusal";
"Studio: Changes tab shows the draft against the loaded revision"; "Studio and MCP show one revision after one write".
