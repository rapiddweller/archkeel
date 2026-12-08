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

## Acceptance criteria of 5.0 (the OPEN items)

These three are ArchKeel 5.0 acceptance criteria. They use the existing Writer (the Core request
`contract_edit`, reached through the typed Shell operation and MCP). They add no second writer and no
new framework. They follow the verification view. A criterion is met when its named tests pass on the
integrated head; the tests do not exist yet.

| # | Criterion | Tests (to write) |
|---|---|---|
| AC-1 | An edit in the Inspector (responsibilities, layer, lifecycle, interfaces, typed operations, data types, grants) sends one typed edit with the expected revision to the Writer. Studio shows the named refusal and the current revision after a stale or invalid edit, and writes nothing itself. | `tests/test_explorer_inspector_edit_browser.py::test_an_inspector_edit_sends_one_typed_edit_with_the_expected_revision`; `::test_a_refused_edit_shows_its_named_cause_and_writes_nothing`; `::test_a_stale_revision_shows_the_current_revision_and_keeps_the_draft` |
| AC-2 | The Changes tab shows the draft against the loaded revision: each changed declaration, and none for a change that returns to the base. | `tests/test_explorer_changes_tab_browser.py::test_the_changes_tab_lists_the_draft_against_the_loaded_revision`; `::test_a_change_that_returns_to_the_base_shows_no_change` |
| AC-3 | Studio and MCP show the same revision after one write. Two edits from one revision apply once, from either client. | `tests/test_explorer_one_revision.py::test_studio_and_mcp_show_the_same_revision_after_one_write`; `::test_two_edits_from_one_revision_apply_once_from_studio_and_mcp` |


## Install and start

Verified on 2026-12-08 on a macOS arm64 host, in a clean Python 3.11 virtual environment with only
the wheel installed and `PATH=/usr/bin:/bin`. The wheel carries the Core binary and the built Studio
assets, so the user needs neither Node nor a checkout to run Studio.

### Build the wheel (candidate; no release is published yet)

Warning: the build needs Node.js 22, `uv` and a release Core binary (`make core`).

1. `make studio-ui-generate`
2. `make core`
3. `SETUPTOOLS_SCM_PRETEND_VERSION=5.0.0 ARCHKEEL_BUNDLE_NATIVE=$PWD/native/target/release/archkeel-core uv build --wheel --out-dir dist .`

The wheel holds `archkeel/cli/assets/explorer-app.js`, `explorer-app.css`, `explorer.html`,
`api/studio-api.js` and `archkeel/_native/archkeel-core` with its `.sha256` file.

### Install

1. `uv venv --python 3.11 venv`
2. `uv pip install --python venv/bin/python "archkeel[mcp] @ file://$PWD/dist/archkeel-5.0.0-py3-none-macosx_11_0_arm64.whl"`
3. `venv/bin/archkeel --version` prints `archkeel 5.0.0`.

Use the wheel file name that your build printed. Leave out `[mcp]` when you do not need the MCP server.

### Check a project

`venv/bin/archkeel validate --root <project> --summary`

Exit codes: 0 PASS, 1 FAIL, 2 UNKNOWN or not run. A Rust project needs `cargo` on `PATH` and the
operator permission `ARCHKEEL_ALLOW_BUILD=1` for the compiler facts. Without it the verdict is
UNKNOWN (`operator_not_allowed`). Verified: a Rust project gives PASS with the permission, and a
Python fixture with an unapproved window gives FAIL with exit 1.

### Start Studio

`venv/bin/archkeel studio --target --root <project> --no-open --json`

The command prints one JSON object with `url` (`http://127.0.0.1:<port>/`) and keeps the server
running. Press Ctrl-C to stop it. Drop `--no-open` to open the browser. Use `--port <n>` for a fixed
port. `archkeel explore` is a compatibility alias with the same options. Verified: `/`,
`/explorer-app.js`, `/explorer-app.css`, `/explorer-tokens.css` and `/api/studio-api.js` answer 200.

### Start the MCP server

`venv/bin/archkeel-mcp --target --root <project>`

The server speaks MCP on stdio. Verified: it answers `initialize` and `tools/list`.
