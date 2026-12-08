# AD-3207 Studio is the base of Architecture Authoring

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
| 2 | The Inspector edits responsibilities, forbidden responsibilities, layer, lifecycle, interfaces, operations, data types and dependencies. | COVERED: the Edit tab of the Inspector; each edit is one Writer call. `tests/test_explorer_authoring_browser.py`, `tests/test_explorer_authoring_structure_browser.py`. Typed inputs, outputs and errors of an operation are sent (`signature`, `errors`); a signature makes the run UNKNOWN today (see Known limits) |
| 3 | One Writer serves the Inspector and the agent. It refuses a stale revision and an edit that adds a schema or SM problem. | COVERED in Core and MCP: `tests/test_cli_contract_edit.py` (stale gives the current revision; two edits from one revision apply once; MCP gives the typed answer). Studio calls it through `GET /api/v1/contract` and `POST /api/v1/contract/edit`: `tests/test_explorer_contract_http.py` |
| 4 | The review schema and the SM checks validate every edit. | COVERED: Core `native/contract` (read and semantic checks); Studio shows with standard ajv output: `tests/test_studio_validator_baseline.py`, `test_studio_validator_standard_ajv_differential.py` |
| 5 | A Changes tab shows the draft against the loaded revision. | COVERED, minimal: pending edits (each can be discarded), the edits saved since the revision was loaded, and the revision before and after each. Studio keeps no copy of the Contract: the file is the result. `test_an_inspector_edit_of_a_component_is_saved_to_the_tree_and_reloaded` |
| 6 | Export and load of the contract tree. | Export COVERED (`Export contract tree`, `tests/ts/design_declared_v6.test.ts`). Load NOT CLAIMED: Studio reads the tree from the Shell (`archkeel studio --target`), not from a file in the browser |
| 7 | `observed` and `verified` show "no data" without a snapshot or an Eval result. | COVERED: `tests/test_explorer_target_browser.py` (a Target shows no verdict surface); `tests/ts/verification_model.test.ts` and `tests/test_explorer_verification_query.py` (a Discovery has no verdict) |
| 8 | Build or reuse: ELK, React Flow, ajv. No own layout, drawing or validator. | COVERED: `uml/layout-engine.ts` (elkjs), React Flow, standard ajv standalone; `test_the_bundle_holds_the_layout_engine_exactly_once` |
| 9 | Layout positions are presentation data. | NOT CLAIMED: the prototype stored positions in a layout file next to the contract; the review left that location open, and Studio stores no position |
| 10 | Studio and MCP show the same revision after one write. | COVERED: `tests/test_explorer_one_revision.py` |

## Acceptance criteria of 5.0

These three criteria use the existing Writer (the Core request `contract_edit`). They add no second
writer and no new framework. Each test runs a real Core, a real Writer and a real browser.

| # | Criterion | Tests |
|---|---|---|
| AC-1 | An edit in the Inspector sends one typed edit with the expected revision to the Writer. Studio shows the named refusal, the reason and the current revision after a stale or invalid edit, and writes nothing itself. | `tests/test_explorer_authoring_browser.py::test_an_inspector_edit_of_a_component_is_saved_to_the_tree_and_reloaded`; `::test_an_invalid_edit_shows_the_reason_and_writes_nothing`; `::test_a_stale_revision_shows_the_conflict_and_the_current_revision_and_keeps_the_draft`; `tests/test_explorer_authoring_structure_browser.py` (fields, dependency change and removal, a refused removal) |
| AC-2 | The Changes tab shows the pending edits against the loaded revision, with discard, and the saved edits with their revisions. | `tests/test_explorer_authoring_browser.py::test_an_interface_is_edited_and_a_dependency_with_an_operation_is_added` (pending and discard); `::test_an_inspector_edit_of_a_component_is_saved_to_the_tree_and_reloaded` (saved) |
| AC-3 | Studio and MCP show the same revision after one write. Two edits from one revision apply once, from either client. | `tests/test_explorer_one_revision.py::test_studio_and_mcp_show_the_same_revision_after_one_write`; `::test_two_edits_from_one_revision_apply_once_from_studio_and_mcp`; `tests/test_explorer_authoring_structure_browser.py::test_a_new_component_with_an_interface_and_a_dependency_is_one_revision_for_cli_and_mcp` |

Failures of a write (B5): a failure before the write says "Not saved" and keeps the draft
(`test_a_failure_before_the_write_says_not_saved_and_keeps_the_draft`). A lost answer is UNKNOWN: Studio
reads the revision on disk again and compares it; it says "saved" only from the Writer's `applied`
answer (`test_a_lost_answer_after_the_writer_ran_reads_the_disk_and_never_claims_saved`,
`test_a_writer_that_cannot_run_is_unknown_until_the_disk_is_read_and_claims_nothing`). A refused
`FAILED_AFTER_WRITE` answer from the Writer itself (a rename that fails) cannot be reached from a
test without a mock: the unit proof is `tests/test_cli_contract_edit.py` (the answer kinds) and
`tests/ts/contract_edit_model.test.ts` (the Studio text). NOT VERIFIED end to end.

## Authoring workflow, start and manual acceptance

The workflow is tested end to end on the real fixture `fixtures/R-authoring` (a Cargo workspace with
two crates and no contract): `tests/test_authoring_workflow_e2e.py`. It covers: no contract is refused;
`archkeel init` drafts the tree; a person decides the rules; Studio edits two components, a public
operation and the allowed dependency; save and reload; the CLI and MCP read the same revision; verify
gives PASS; Studio removes the dependency and verify gives FAIL with the import as evidence; Studio adds
it again and verify gives PASS.

**Start Studio** on a repository with a v6 contract tree:

    ARCHKEEL_ALLOW_BUILD=1 archkeel explore --root <repository>

Open the URL that the command prints. Start it again to scan a saved revision: the map and the
verification show the scan that Studio started with, and the Edit tab always shows the revision on disk.

**Authorization.** A saved edit is a draft. Authorization is the protected Git review of the
revision, outside Studio and outside the Core: commit the changed `.archkeel.json` files, open a pull
request, and let a human reviewer approve and merge it. No command of ArchKeel authorizes a contract, and
Studio never writes `decided_by` or says "authorized". The Core rejects every window approval with
`human_authorization_missing` until trusted human evidence exists (AD-1810).

**Manual acceptance (10 steps).**

1. Run `archkeel init --root <repository>` on a Cargo workspace. The draft has `TODO` responsibilities.
2. Add the rules to the root `.archkeel.json` by hand (the Writer has no edit for rules). Commit.
3. Run `ARCHKEEL_ALLOW_BUILD=1 archkeel explore --root <repository>` and open the URL.
4. Open the **Edit** tab. Choose a component. Add a responsibility and remove the `TODO`.
5. Add an interface with one operation (name and binding). Open **Changes**: the edits are pending.
6. Choose the consumer component. Add a dependency on the provider through that operation.
7. Press **Save**. The state reads "Saved to the working tree as a draft. Not authorized." Run `git diff`:
   only the changed `.archkeel.json` files differ.
8. Run `archkeel contract revision --root <repository>`. It prints the revision that the Edit tab shows.
9. Edit the same component from MCP (`contract_edit`) and press **Save** in Studio with the old
   revision: Studio shows "Not saved. Another edit changed the Contract first" and the current revision.
10. Run `ARCHKEEL_ALLOW_BUILD=1 archkeel validate --root <repository>`: PASS. Remove the dependency in
    Studio, save, validate again: FAIL with the import as evidence.

**Known limits.** (1) A typed signature (`signature`, `errors`) makes the whole run UNKNOWN today
(`contract_hygiene_not_ported`, S8): the Writer accepts it, the Core cannot yet check it. (2) The Writer
has no edit for rules, for `decided_by`, for a data type change, or for an operation signature after it is
written; those stay edits of the file. (3) The map and the verification do not refresh after a save;
start Studio again. (4) An empty interface is not possible: the schema requires one operation.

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
