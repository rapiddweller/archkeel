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
two crates and no contract): `tests/test_explorer_authoring_workflow_e2e.py`. It covers: no contract is refused;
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

**After a save.** Studio reads the revision on disk again. The server scans the saved Contract again
through the one scan path (`POST /api/v1/contract/rescan`), and the map and the verification are fetched
anew in the same page. Until the scan ends, the earlier result is shown as historical. A new result names
the revision that the frame names (`revision.contract_digest`, the full revision of the contract tree that the Core evaluated; the layout is not part of it), and says "Draft verification of
revision <id>: not authorized". The frame carries no authorization field, so Studio says that
authorization is not established by ArchKeel (it is the Git review). The previous run stays inspectable
beside the current one: the server keeps the earlier snapshot, and Studio shows its status, revision,
commit, time and first findings under "Previous run (historical)". Studio evaluates nothing and calculates no revision: it compares the whole value of the frame with the whole value that the Core reads for the loaded tree, never a prefix (a short form on screen is display only, the full value is on hover). A change during a scan is refused by the scan path (`the project changed during the Explorer scan`); a change after the Core evaluated leaves the result labelled with the revision that the Core evaluated.
With live refresh on, Studio loads an external edit automatically if there are no pending edits.
With pending edits, Studio shows "The Contract changed on disk" and keeps the loaded tree.
Review the changes and select **Use disk revision** to change the base. The edits stay pending.
The Writer refuses a save from the older revision as stale.

**Manual acceptance (10 steps).** `<repo>` is a Cargo workspace. Run each command in a terminal.

1. `git -C <repo> status --short` shows nothing to commit. `archkeel init --root <repo>` prints the files
   that it wrote. Open `<repo>/crates/app/.archkeel.json`: the responsibility is `TODO`.
2. Add rules by hand to `<repo>/.archkeel.json`: in `"rules"` put one `complete_assignment`, one
   `complete_requires` and one `no_component_cycles` entry (see `fixtures/R-authoring` and
   `tests/test_explorer_authoring_workflow_e2e.py` for the exact text). Then
   `git -C <repo> add -A && git -C <repo> commit -m "Draft contract and rules"`.
3. `ARCHKEEL_ALLOW_BUILD=1 archkeel explore --root <repo>`. Open the printed URL.
4. Open the Verification panel (More menu). It shows FAIL: the app calls the base and no dependency exists.
5. In the Inspector open **Edit**. Choose `base-crate`. Add a responsibility, remove `TODO`, add the
   interface `api` with the operation `make` and the binding `crates.base_crate:make`. Press **Save**.
6. Choose `app`. Add a dependency on `base-crate` through `api.make` with a reason. Press **Save**. The
   state reads "Saved to the working tree as a draft. Not authorized." Without a restart the Verification
   panel shows the new run, labelled "Draft verification of revision <id>: not authorized", and PASS.
   The old FAIL is under "Previous run (historical)".
7. `git -C <repo> diff --stat` lists only `.archkeel.json` files. `archkeel contract revision --root <repo>`
   prints the revision that the Edit tab shows.
8. In a second terminal, change the same contract through the command line:
   `archkeel contract edit --root <repo> --expected-revision <revision of step 7> --edit '{"op":"add_responsibility","component":"app","text":"Run the base value."}'`.
   With live refresh on and no pending edits, check that Studio shows the new revision.
   Stage a local edit. Repeat the external edit with the current revision and different text.
   Check that Studio shows "The Contract changed on disk". Press **Save** before you change the base.
   Studio says "Not saved. Another edit changed the Contract first".
9. Remove the dependency of `app` in **Edit** and press **Save**. The panel turns historical at once and
   then shows FAIL with the import as evidence. `ARCHKEEL_ALLOW_BUILD=1 archkeel validate --root <repo>`
   gives the same verdict (exit 1).
10. Authorize: this is a human Git review, outside Studio. `git -C <repo> switch -c contract-draft`,
    `git -C <repo> commit -am "Contract: base and app"`, push the branch, open a pull request, and let a
    reviewer approve and merge it. Studio never says "authorized" before that.

**Known limits.** (1) A typed signature (`signature`, `errors`) makes the whole run UNKNOWN today
(`contract_hygiene_not_ported`, S8): the Writer accepts it and `set_operation` changes it, the Core cannot
yet check it. The Inspector shows each signature as declared, "not measured" and "not enforced" with the
reason that the frame publishes. The fixture operation has no signature until that is resolved. (2) The
Writer has no edit for rules, for `decided_by`, or for the type of a data type after it is written; those
stay edits of the file. (3) An empty interface is not possible: the schema requires one operation.

## Install and start

Verified on 2026-12-08 on macOS arm64 (Darwin 27.2) with Python 3.12, in a clean virtual environment
that holds only the wheel, with `PATH=/usr/bin:/bin`. The wheel is `py3-none` (pure Python plus the
Core binary), so one wheel serves every Python 3.11 or newer. It carries the arm64 Core
(`archkeel/_native/archkeel-core`, checked with `file` and `lipo -archs`: arm64) and the built Studio
assets. The user needs neither Node nor a checkout.

### Get the wheel for macOS arm64

Option A, the hosted wheel: the job "Native wheel: macOS arm64" of `native-wheels.yml` builds the
same wheel kind (tag `py3-none-macosx_11_0_arm64`) and uploads it as the artifact
`native-wheel-macos-arm64` (kept 7 days). Download it from the run page.

Option B, build it on the Mac. Warning: this needs Node.js 22, `uv`, `rustup` (the pinned toolchain
installs by itself) and `cargo-auditable`.

1. `make studio-ui-generate`
2. `SETUPTOOLS_SCM_PRETEND_VERSION=5.0.0.dev1 ARCHKEEL_BUNDLE_NATIVE=1 uv build --wheel --no-sources --out-dir dist/native`

The step 2 command is the one that `make native-wheel` runs, plus the version variable; the make
target also runs the wheel tests. The result is
`dist/native/archkeel-5.0.0.dev1-py3-none-macosx_11_0_arm64.whl` (verified).
`SETUPTOOLS_SCM_PRETEND_VERSION` sets the version for the acceptance build, and no Git tag is
needed. Without it the version comes from the Git tags (hatch-vcs): the repository has no 5.0 tag, so
the version reads `4.0.2.devN+g<sha>`. The hosted wheel job checks out with `fetch-depth: 0`, sets no
version variable and reads the same tags, so its artifact has the same `4.0.2.devN` version until a
5.0 tag exists. Option A therefore gives a wheel that reports 4.0.2.dev.

### Install

1. `uv venv --python 3.12 venv`
2. `uv pip install --python venv/bin/python "archkeel[mcp] @ file://$PWD/dist/native/<wheel file>"`
3. `venv/bin/archkeel --version` prints `archkeel 5.0.0.dev1`.

Leave out `[mcp]` when you do not need the MCP server. With pipx (verified): `pipx install --python 3.12 "archkeel[mcp] @ file://$PWD/dist/native/<wheel file>"`. The wheel is not on PyPI, so do not run `pip install archkeel` from the index.

### Python projects (the acceptance path)

`archkeel init` drafts a Cargo workspace only. On a Python repository it refuses by name and writes
nothing. Initialize a Python contract through the Contract Writer instead: send the edit
`init_contract` with the expected revision `none`, then one `add_component` for each component
directory. Use `archkeel contract edit --root <project> --expected-revision <revision> --edit '<json>'`
or the MCP tool `contract_edit` (`contract_revision` gives the revision). The Writer writes draft
intent and authorizes nothing. The test `tests/test_e2e_v6_browser.py` runs this path on the installed wheel.

`venv/bin/archkeel validate --root <project> --summary`

Exit codes: 0 PASS, 1 FAIL, 2 UNKNOWN or not run. Verified with the installed wheel: a Python v6
fixture (`fixtures/Q-approved-window`, with `secret.VALUE = value` replaced by `return value`) gives
PASS (exit 0); the unchanged fixture gives FAIL (exit 1, an unapproved window). No Rust toolchain is
needed.

### Start Studio

`venv/bin/archkeel studio --target --root <project> --no-open --json`

The command prints one JSON object with `url` (`http://127.0.0.1:<port>/`) and keeps the server
running. Press Ctrl-C to stop it. Drop `--no-open` to open the browser. Use `--port <n>` for a fixed
port. `archkeel explore` is an alias. Verified: `/`, `/explorer-app.js`, `/explorer-app.css`,
`/explorer-tokens.css` and `/api/studio-api.js` answer 200.

### Start the MCP server

`venv/bin/archkeel-mcp --target --root <project>`

The server speaks MCP on stdio. Verified: `initialize` and `tools/list` answer (22 tools).

### Rust projects (a separate path; explicit authorization)

The Rust compiler facts need two things: `cargo` on `PATH` and the operator permission
`ARCHKEEL_ALLOW_BUILD=1` in the environment of the run. The tool never gives this permission to
itself. Verified with the installed wheel on a Rust fixture:

| Run | Result |
|---|---|
| without `ARCHKEEL_ALLOW_BUILD` | UNKNOWN, exit 2, cause `operator_not_allowed` named in each held rule. It is not a skip and not PASS. |
| with `ARCHKEEL_ALLOW_BUILD=1` and `cargo` on `PATH` | PASS, exit 0 |

The tests `tests/test_cli_native_rust_one_path.py::test_without_the_permission_the_rule_is_unknown_with_its_cause`
and `::test_mutation_3_with_the_permission_the_rule_is_decided` hold this control.
