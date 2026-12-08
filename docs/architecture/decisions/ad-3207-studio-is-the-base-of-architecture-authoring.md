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
