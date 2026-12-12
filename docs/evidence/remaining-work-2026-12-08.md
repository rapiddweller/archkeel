# Remaining work register (2026-12-08)

Reference: the independent audit `c64e9c46f` (PR #2527 comment 7512829790). One register; finding IDs are the audit's. Head: `cutover/v6` (`git log`). Gate: **PR** = before #2527 merges, **REL** = before the 5.0 release, **POST** = after.

## Current verified snapshot (2026-12-08, `cutover/v6` @ `19f23dea3`)

- **Integrated P0 & SND-02 (`657ab4c8e`)**: P0.1 (`contract_revision`, `6f534fe5f`), P0.2 (lossless Studio authoring + legacy snapshot rejection, `c026956ec`), P0.3 (Python `signature_conformity` with measured receiver + selective S8, `e645120b3`), SND-02 (`DuplicateModule` with namespace/scan-roots, `619e1ab64`), P0.4 (installed-wheel E2E, `34fed4469` + `37fd4e452`).
- **Installed `macOS-arm64` wheel E2E (`657ab4c8e`)**: `LOCAL VERIFIED` **11 passed, 1 skipped (manual protected Git authorization), 0 failed** (`dist/native-657ab4c8e/archkeel-4.0.2.dev3098+g657ab4c8e-py3-none-macosx_11_0_arm64.whl`), and Hosted CI **`48083277922`** `wheel-e2e / Native wheel: macOS arm64` **SUCCESS**.
- **All 10 `Tests: CLI and core` CI failures resolved (`1e82a991b`)**:
  - 4 Rust fixtures (`P-rust-story*`, `R-rust-*`): `test_cli_fixture_matrix.py` now sets `ARCHKEEL_ALLOW_BUILD=1` when `language == "rust"` and `facts_unavailable` is false (no lost violations: `UNKNOWN` on `operator_not_allowed` was intended by AD-1130/AD-3426).
  - 1 TS reflective write (`data-again-value-of-set-prototype`): `Object.setPrototypeOf(table.valueOf(), ...)` is an unapproved runtime window under AD-2260 rule 9 (`FAIL`); moved to `WINDOW_FORMS`.
  - 2 `K-python-realworld` UML refusals: deduplicated projected selectors in `native/contract/src/node6_projection.rs` (`grant_selectors`).
  - 1 Python perf (`test_a_statement_with_thousands_of_sites_is_hashed_once`): bounded long-line excerpts in `native/python/src/module.rs` (`Module::evidence`), eliminating O(N^2) ~768 MB line duplication (3.29s local).
  - 2 Studio tests: `SOURCE_LINE = 166` in `test_explorer_target_interface.py`; relative-to-parent-layer persistence check in `test_explorer_real_target_browser.py[target-shop]`.
- **All 63 `REQUIRES` crossings resolved by intent (`19f23dea3`)**: declared 10 intentional provider symbols across `native/{contract,model,eval}/.archkeel.json` and narrow `through` grants on `native/{collect,snapshot}/.archkeel.json`.
- **Gap delta (`1,108 -> 419` on Hosted CI, `-62%`)**: Hosted CI `48083277922` (`PR base checks` job `147536783213`) measured **419 gaps** (down from `1,108` at `c64e9c46f` via AJV function-write fix `-742`). The local `1,919` count was caused by the local worktree symlink `native/target/debug -> ak-cut-target/debug` triggering `+1,551` `Overrides.all` gaps in `native/rust/src/registry_overrides.rs`.
- **Remaining #2527 / #2458 blockers**:
  - **#2527 (`cutover/v6` → `release/5.0`)**: Hosted CI green on new candidate SHA; remaining Self-Check items (`13` module cycles, `21` files > 500 lines, `2` `SHELL-ONLY-*` violations, `99` windows) and `AUTH-01` (19 `decided_by: agent` root rules — `EXTERNAL-SHA2` must be tightened by removing `python_collector`, `snapshot`, `report` before owner authorization).
  - **#2458 (`release/5.0` → `main`)**: Full Architecture Acceptance (`make self-check` exit 0, `AUTH-01`, Shell & Studio layer/interface contracts), real human protected-Git authorization, multi-platform wheels (`Full`), release notes and owner release approval.

## Delivery plan (top section)

Goal: ONE frozen SHA with green hosted CI, a legacy-free tree, Studio authoring on the existing Writer, and the end-to-end workflow. Dates assume work starts 2026-12-09 and owners work in parallel; they are NOT promises. Effort comes from the affected code counted below.

| # | Task | Owner | Depends on | Effort (actual code) | Target |
|---|---|---|---|---|---|
| 1 | CON-01/02 removal batch: `node6_bridge.rs` (376 lines, 1 caller), `provisional()`, `flat_contract()` (6 callers), `Fate`/M0 hold words, `rules.rs` schema_version gates (10 lines); grammar change batch listed, ONE regeneration | Integrator | none | about 6 files in contract/core/model, 1 day | 2026-12-10 |
| 2 | Studio authoring on the Writer (STD-01): HTTP binding with revision, typed edit request, refusal display, two edits on one revision | Studio (`cutover/studio-fix-1`) | none (Writer exists) | not measured by me; the Studio owner states it | owner states; I list it as the critical path |
| 3 | 71 + 19 REQUIRES crossings decided per crate | Data (`harness-fix-1`), Compiler (`compiler-fix-1`) | task list `owner-tasks-2026-12-08.md` | 90 sites, 4 crates | 2026-12-10 |
| 4 | 12 module cycles, 14 oversize files at real seams | crate owners | none | 12 cycles, 6 native files, 8 test files | 2026-12-11 |
| 5 | 132 test failures by cause (31 files): rerun alone, classify contention / fixture move / defect, fix | Integrator + Compiler/Data/Studio per file | 1 | 31 files; 2 of 8 sampled pass alone | 2026-12-11 |
| 6 | SND-01, SND-02 (derive/prelude, homonyms) | Compiler (`compiler-fix-1`) | none | 6 tests | 2026-12-10 |
| 7 | Studio assets built once; wheel + installed-artifact test; Node 22 browser tests | Integrator + Studio | 5 | 1 build, 3 test files | 2026-12-11 |
| 8 | Owner decisions: 19 root rules, external dependency table, LAYERS (one table) | OWNER | none | 1 table | 2026-12-09 |
| 9 | Self-check: remaining findings decided (fixed or owner decision) | Integrator | 1, 3, 4, 8 | 444 windows, 2661 gaps (SIM-01) | 2026-12-12 |
| 10 | Freeze: announce SHA; hosted gate once; fix only demonstrated blockers | Integrator | 1-9 | 1 hosted run (11 cancelled, 3 failed, 0 success so far) | 2026-12-13 |
| 11 | End-to-end workflow check and manual Studio acceptance | Studio + Integrator | 2, 10 | 1 session | 2026-12-14 |

Critical path: 2 (Studio authoring) and 8 (owner decisions) -> 9 -> 10 -> 11. Largest uncertainty: task 2 and the 444 windows (403 of them TypeScript in Studio); a hosted-gate failure after the freeze adds one cycle of fixes and one more run.
Confidence: 1, 3, 4, 6 are small and bounded (medium-high). 2, 9 and 10 are low: I did not measure the Studio authoring code, and the hosted gate never ran green. A calendar date for the freeze of 2026-12-13 is a plan, not a prediction.

## Owner decision table (the one table for the owner)

Nothing below is authorized yet. Every row is a PROPOSAL; a `Cargo.toml` entry or an observed use is not an authorization. I did not change any `decided_by` string.

| # | Decision | Recommendation | Why |
|---|---|---|---|
| 1 | The 19 root rules marked `decided_by: agent` (18 `EXTERNAL-*` / `EXTERNAL-COMPLETE`, `LAYERS`) | Accept the external scopes as a group ONLY after rows 2 to 4 below; keep `LAYERS` as a proposal until row 3 | the old architect-decided contract had module-level scopes (196 `allowed_sources`); these are weaker (whole crates) |
| 2 | External dependency scopes (table below) | Authorize per dependency; the rule checks `use` statements in the scan, not `Cargo.toml` | Cargo already limits what a crate may declare; the rule adds the check that code only uses what the crate declares |
| 3 | `LAYERS`: foundation < transport < collector < collection < contract < model < evaluation < report < core | Keep as proposal. The direction matches the 47 crate pairs of the old architect-decided `requires` (all in the order). I did not re-justify each against the responsibility text: `store` (transport) is used by `model` (model) and `collect` (collection) which is in order; `contract` (above collection) is not used by any collector, which is in order | not evaluated: the rule is UNKNOWN in every self-check run (it waits on unresolved evidence) |
| 4 | Generated-artifact scope (SIM-01): a distinct scope for generated code (serde/derive, generated TypeScript) | Decide whether a distinct scope exists at all; AJV: standard generation and esbuild stay, no heuristics, no blanket approval | 2661 gaps; 1000+ from serde/derive, 800+ from generated Studio code |
| 5 | The 444 windows | No blanket approval. Each: code becomes a door, or a named approval by a person other than the author | 403 TypeScript, 28 Python `escaped_write`, 9 Rust callback handovers |
| 6 | `NATIVE-INTERFACE-BOUNDARY` | Port after the interface design (ARC-02); it works through the real Core (default-deny tests) | not ported today |

### External dependency review (PROPOSAL for every row)

Kind: prod = `[dependencies]`, build = `[build-dependencies]`, dev = `[dev-dependencies]` (the rules do not allow dev use as such: dev code is in the scan only where tests are not excluded). Enforcement: the rule `EXTERNAL-<NAME>` reports an import of the dependency from a source outside the listed crates; it reads the code of the scan, not `Cargo.toml`. Authorization: none cited for any row; I found no decision record for these scopes.

| Dependency | Crates (kind) | Architectural purpose | Proposed permission |
|---|---|---|---|
| serde | 12 crates (prod) | typed facts and frames on the wire | all crates that own a typed record: keep |
| serde_json | 12 prod, eval dev | JSON text at the boundaries | same; `eval` and `model` should not need it in production: check |
| schemars | eval, model, core, report, facts, contract (prod) | JSON Schema of frames and the grammar | `facts`, `contract`, `core`, `report`; question `eval`, `model` |
| sha2 | python, facts, snapshot, store, contract, build-support (prod); report, dart-grammar (dev) | digests | `snapshot`, `store`, `facts`, `contract`; question `python`, `build-support` (digest logic belongs to `facts::identity` and `snapshot`) |
| flate2 | wire, store (prod); 7 crates dev | compressed replies | `wire`, `store` only |
| toml | python, collect (prod) | `archkeel.toml` and `pyproject.toml` | `collect` (configuration); `python` reads `pyproject` scripts: keep, say so |
| tree_sitter | typescript, dart (prod); dart-grammar dev | parsers | the two collectors |
| tree_sitter_typescript | typescript | TypeScript grammar | same |
| tree_sitter_language | dart-grammar | the Dart grammar crate | same |
| cc | dart-grammar (build) | compiles the C grammar | same |
| syn, proc_macro2 | rust (prod) | reads Rust source | `rust` only |
| ruff_python_parser / _ast / _text_size | python (prod) | reads Python source | `python` only |
| saphyr | dart (prod) | reads `pubspec.yaml` | `dart` only |
| unicode_ident | contract (prod) | names in the grammar | `contract` only |

## Grant review: 8486 -> 71 -> 69

| Class | Count | Evidence |
|---|---|---|
| migrated: carried from the old requires and public lists | 47 crate pairs, 1210 public items, 474 distinct target modules used | `native/architecture-contract.json` before `ea1bca38a`; every grant text names its origin |
| newly authorized by intent (not in the old lists) | `facts.inventory_written` to `rust` and `collect`; `collect` to `facts` (6 operations), to `snapshot` (3); the four collectors' entry points at their published path | commits `4e8d348be` and its parents; the reason is in each grant text; DRAFT, the owner confirms |
| removed dependency (a production edge that vanished) | crate level: 0 (48 Cargo edges between the Archkeel crates in the base and in the head); module level: not measured | `git diff` of the 17 `Cargo.toml`: only `test-support` features added |
| consolidated interface | 4 collector nodes cut to their real entry points (183 carried operations -> 13); the old `provides` of `collect` replaced by the Compiler owner's narrow lists | `f230f8132`, `4e8d348be` |
| remaining violations (findings) | 69: core->contract 37, eval->contract 17, eval->model 5, report->contract 5, core->eval 4, report->facts 1 | `self-check-findings-2026-12-08.md`; routed to `harness-fix-1` |

The reduction from 8486 is NOT evidence of removed coupling: no import was removed; crossings were named instead. 0 crate-level edges vanished.

## Findings: audit criterion, status, evidence

Status: REMOVED / PARTIAL / NOT REMOVED / UNKNOWN. "Independent verification" is empty everywhere: nothing has been verified by a second person yet. Candidate commit: none yet; the head for each row is the SHA in the evidence column.

| ID | Original criterion (audit) | Status | Implementation evidence | Remaining blocker + owner | Gate |
|---|---|---|---|---|---|
| CI-RUST-CLIPPY | Keep native tests within the Clippy limits. | NOT REMOVED | On the 5.0 branch based on `a6fb5a93d`, `make native-clippy` reports complexity 19/15 and length 102/100 in the unchanged `src/native/core/src/scan_scope_external_type_tests.rs:10`. | Core tests | PR |
| MIG-01 | Studio, Compiler und Python-Deltas nicht vollständig integriert | REMOVED at the time of writing | ancestors of the head: studio `2eb39f6ba`, compiler `0a5986f28`, py-flat-2 `2a8237ce1`, harness `4d04ddec4`, harness-fix-1 `6a56ed696` (checked with `merge-base --is-ancestor`); `cutover/compiler-fix-1` and `studio-fix-1` are merged per batch | later pushes by owners are merged again | PR |
| ARC-01 | Provider Interfaces vollständig machen: nicht neue Wrapper entwickeln, sondern die tatsächlich benötigten Operationen der vorhandenen Provider deklarieren. Acceptance: Ein erlaubter Eval-Aufruf besteht; ein Aufruf einer nicht erlaubten Eval-Operation scheitert aus dem erwarteten Grund. | PARTIAL | providers declare the operations of the OLD public lists (carried, not designed), `6a56ed696`; default-deny tests through the real Core: permitted PASS, non-permitted FAIL, absent and empty `provides` FAIL (`scan_parts_mixed_tests.rs::default_deny_*`) | 90 REQUIRES crossings are findings; owners decide intended operation or removal. Nodes without a published interface: dart-grammar (0 ops), the shell and Studio nodes | PR |
| ARC-02 | (same) Grants gezielt binden | PARTIAL | Collect `through` lists by intent (`f230f8132`); the other crates carry the whole old public list as `through` | narrow each carried grant: Data and Compiler | PR |
| AUTH-01 | 19 Root Rules als Agent-Entscheidung gekennzeichnet; Autorisierung offen | NOT REMOVED | no role string changed | OWNER decision, task 8 | PR |
| CON-01 | Produktiv verwendete M0 Bridge bleibt bestehen | NOT REMOVED | classification below (consumers with file:line) | task 1 | PR |
| CON-02 | Der Freeze-Test in `native/contract/src/node6_tests.rs:229-238` schlägt fehl. Acceptance: Semantische Änderungen sind autorisiert, Schema- und Grammar-Kontrollen stimmen überein, keine stillschweigend zurückgehaltene benötigte v6-Semantik. | PARTIAL | grammar regenerated once at `cc441ea7f` from the generator (budget definitions removed, `scan.exclude`, optional scan fields); the test passes; the digests changed only for these changes | task 1 may change the grammar once more; the owner authorizes the semantic changes | PR |
| SND-01 | Erwartete bekannte Verletzung ergibt UNKNOWN. Acceptance: Ein gültiges Beispiel und eine gezielte Verletzung für jeden betroffenen Evidence Path; keine bekannte Verletzung verschwindet durch zusätzliche Unsicherheit. | NOT REMOVED | the 4 tests named by the owner are on `compiler-fix-1` | Compiler | PR |
| SND-02 | Identitätskontrolle erwartet nicht ausgelösten CoreError (same acceptance) | NOT REMOVED | on `compiler-fix-1` | Compiler | PR |
| CI-01 | Fehlende Testmodule und alte Fixtures | REMOVED | `pytest --collect-only`: 0 errors; 6 files migrated | none | PR |
| CI-02 | Wheel-Test kann das Build-Script nicht finden | PARTIAL | cause verified: `copy2` onto a missing directory made a file named `native`; fixed `e1f565c39` | the wheel test has not run with assets: task 7 | PR |
| CI-03 | Studio-Assets fehlen in Test-Setups | NOT REMOVED | 452 tests skipped, most with "Install Node.js 22" | task 7 | PR |
| CI-04 | System Self-Check FAIL | PARTIAL | the gate reads the verdict (`c64e9c46f`..`e1f565c39`); verdict FAIL; counts in `self-check-findings-2026-12-08.md`; 8486 -> 71 -> 90 REQUIRES (see grant review) | tasks 3, 4, 8, 9 | PR |
| STD-01 | Studio an den existierenden Writer anschließen. Acceptance: Studio und MCP ändern denselben Contract; zwei Edits auf derselben Revision können nicht beide erfolgreich sein. | NOT REMOVED | the Writer exists (`contract_edit`, `core/src/contract_edit*.rs`) | Studio, task 2; release criterion AD-3207; the directive now also needs it before the candidate | PR |
| STD-02 | Verification-Browser-Kontrollen nicht vollständig erfolgreich | UNKNOWN | skipped without Node 22 | Studio, task 7 | PR (Node 22 run) |
| SIM-01 | Generierter Code erzeugt umfangreiche Analysebefunde | NOT REMOVED | 2661 gaps; serde/derive 1000+, Studio generated TypeScript 800+; the AJV decision stands: standard generation, no heuristics, no blanket approval | a distinct scope for generated artifacts needs an OWNER decision: PROPOSED, not built | REL |
| SIM-02 | Möglicherweise mehrfaches Contract Preflight | UNKNOWN | `scan_parts.rs` calls `preflight` once for each part; the tree is read once in `parts_of_tree` and again in each preflight | measure by a counter test: not done | POST unless the counter shows a cost problem |
| SIM-03 | Zwei Studio-Rendering-Einstiege | NOT REMOVED | `MapDiagram.tsx` and the UML board | Studio; no big rework (audit) | POST |
| DX-01 | Init hat Partial-Completion-Lifecycle | NOT REMOVED | `init_discovery.py` writes the node, then each component through the Writer; a refusal leaves the files already written ("the files written so far remain") | Studio/Shell | REL |

## Classification: node6_bridge, provisional, grants, flat_contract, directory_usable, Usable (CON-01/02)

| Item | Consumer evidence | Class |
|---|---|---|
| `node6_bridge::provisional()` | `contract/src/policy/directory_tree.rs:155` (the only caller) | KEEP as the typed projection of a node into `Component` (meaning-preserving); name stays |
| `node6_bridge::grants()` / `surface()` | `directory_tree.rs:181`; `node6_semantic.rs:324` has a second `grants` | MIGRATE: two readers of one rule; merge into one |
| `Fate` table `FIELDS` with `Held("S4 layout" / "S6 lifecycle" / "S8 ...")` | `node6_bridge.rs:33-124`; `node6_tests.rs` (the unmapped-field control) | KEEP the control that every field is projected or held; DELETE the milestone names (S4, S6, S8) from the hold text: they are M0 migration words |
| `ContractTree::flat_contract()` | `core/src/part.rs:30`, `core/src/contract.rs:157`, `contract/src/contract.rs:96`, `contract/src/testing.rs:289`, `policy/tree.rs:84` | MIGRATE: it builds the marker-5 `Contract` shape (`schema_version`, `mount`) that rules and the model read; DELETE when Model and Eval read the tree directly (not done: it is the one reader seam) |
| `core::contract::directory_usable()` / `Usable` | `core/src/contract.rs:156,190`; 12 users in `provenance.rs`, `scan_contracts.rs`, `engine.rs` | KEEP `Usable` (verified tree + digests + node walk); rename after `flat_contract` goes |
| marker-5 gates `... requires contract schema_version 3.x` | `contract/src/rules.rs:69-118` | DELETE: version words of the retired flat format; no flat contract is read |
| `Contract.version`, `mount`, `schema` fields | `contract/src/document.rs`, `directory_tree.rs:78-86` | MIGRATE with `flat_contract` |

## Classification: legacy (SND-01/02)

| Item | Consumer evidence | Class |
|---|---|---|
| `fixtures/archkeel-target` | `tests/archkeel_target_fixture.py` and 8 tests (`test_explorer_target_real.py`, ...) | KEEP until those tests migrate; the owner of the Studio target tests decides |
| `ARCHKEEL_TARGET_IS_MARKER_5` skips | `git grep` | MIGRATE per test |
| Reach declarations `trojan_horse_reach`, `door_reach` | contract `declarations`, `eval/src/premises.rs`, `model/src/door_reach.rs` | KEEP the required compiler evidence (reach of declared sites); the retired Reach semantics are `door_reach`/`door` spellings, already refused by name |
| `Component.packages` (always empty in v6) | `selection.rs`, `ownership.rs` | DEBT (named in the PR text) |
| `native/report` HTML Rust | Data owner removes | OWNER Data |

## Regeneration

The grammar and `docs/rules.md` were regenerated once at `cc441ea7f` (budget definitions removed, `scan.exclude` and optional scan fields in). Nothing in this register changes the grammar yet. If CON-01/02 changes it, there is one more regeneration, and its digest change is justified by that change only.

## Hosted gate failures by job (run 48034062176, head 4e8d348be, 2026-12-08 PR gate)

Source: `gh run view 48034062176 --json jobs` and the job logs. Passed: Windows native type check, Rust checks and dependency policy, native collectors, native impl oracle, native collector evidence.
Each row names the FIRST causal error of the job.

| Hosted job | Count | First causal error | Owner | Status |
|---|---|---|---|---|
| Native: Rust tests with compiler facts | 2 tests | `rust_tests::the_native_workspace_collects_without_a_shell_reply`: the test copies `native/` but not the root `.archkeel.json`, so the core refuses "cannot read the contract" | CI-Rust | Fixed on `cutover/ci-rust-1` |
| Native: Rust tests with compiler facts | 1 test | `a_shop_direct_call_needs_its_binding_and_not_whole_scan_coverage`: `self._root = root` in `shop/store/repository.py:24` reads as `escaped_write: module namespace can change`, so `full_scope` is false | Compiler | Open |
| Tests: core scans (3 tests) and CLI and core (about 100 tests) | many | The tests build a flat `architecture-contract.json` (`tests/smoke_test.py` `CONTRACT`, 21 test files); the core reads only a marker-6 `.archkeel.json` and refuses "cannot read the contract .archkeel.json" | CI-Rust / Data | Open: test fixtures must become v6 trees |
| Tests: reports | 22 errors | Job installs Node but never runs `make studio-ui-generate`; the step runs only for areas `CLI and core` and `native collectors`; `tools/studio_ui.py:37` raises "Install Node.js 22" because `studio/node_modules` is missing | Studio / workflow | Decision needed (workflow is read-only here) |
| Tests: collectors | 2 tests | `test_collector_false_pass_rust_serde_dispatch.py`: `cargo check failed in the default configuration`, so the Rust type-reach fact is missing and WINDOWS-ACCEPTED is incomplete | Compiler | Open |
| Tests: self-check and CI | 1 test | `test_phase_timings.py::test_reference_report_writes_distinct_pages_and_measures_render`: the timings page is the JSON frame, not HTML | Data (publication) | Open |
| PR base checks | 1 | `make self-check`: system FAIL, 542 violations (NATIVE-FILE-SIZE on 15 files over 500 lines; 12 module cycles) and 1108 UNKNOWN gaps (first: `Unbounded runtime operation`, 403) | Compiler / Integrator | Open |
| PR gate | 1 | Aggregates the jobs above | n/a | n/a |

## Hosted native job, run 48040167607 (head 62e414362)

The job "Native: Rust checks and dependency policy" failed in the step "Run native checks" with exit code 2.
The first failed command was `cargo fmt --all --check` (`make native-fmt`): a diff in `native/collect/src/rust_tests.rs:186`.
The head held an unformatted `fs::copy` line of the collector test. The fix `f5ca2c986` is in `cutover/v6` since `c9dd3f550`.
`make -k` runs all native targets and prints the failure of the first one in the middle of the log; the end of the log shows only `native-check: Error 2`.
Clippy (three variants), `cargo deny` and the workspace tests all passed in that run.

## Test migration ledger (owner: CI-Rust, branch `cutover/ci-rust-1`)

Files that still fail on `62e414362` (74 tests, run on the merged tree). The explorer files of the first hosted list pass now and are not in this table.
Each file moves to a marker-6 tree through `tests/v6_projects.py` or `tests/v6_tree.py`. No assertion is relaxed.

| File | Failing tests | Cause | State |
|---|---|---|---|
| `test_cli_v6_scan.py` | 1 | removes a flat contract file that the fixture no longer has | Done |
| `test_cli_typescript_import_call.py` | 6 | expects the flat gap path `architecture-contract.json/components/1/public/N`; the public list was not in the v6 nodes | Done: v6 gap id; symbol entries go through operations and keep the refusal |
| `test_cli_core_interface_receipt.py` | 9 | flat plants with `packages`, `exact_modules` and a `inside` mount | Done for 3 plants (hidden violation outside the scan roots). 6 plants not portable, see below |
| `test_cli_core_uml_needs.py` | 12 | the `verification` block shifts list indexes; new commit-head pointer | Done: the block is keyed by row id; its status, counts and digest join the existing classes; no class widened |
| `test_cli_python_symbols.py` | 7 | fixed UML row digest | Done: the row id comes from the frame |
| `test_cli_python_literal_call.py` | 12 | pinned UNKNOWN for an unproven import call | Done: the pin is FAIL for every form; an unapproved window is FAIL (AD-2260 rule 3); never PASS is kept |
| `test_cli_native_python_target_symbol.py` | 4 | flat contract | Done: `forbidden_dependency` with `target_symbol` in a v6 tree; the four statuses are unchanged |
| `test_cli_frame_nullable.py`, `test_cli_native_windows.py` | 2 | the shared fixture grants `client -> service` and a rule forbids it: hygiene exit 2 | Done: the clean run states no FORBID rule |
| `test_cli_fetch_sources_gate.py` | 1 | the test cut comment lines of the next workflow step into the script | Done |
| `test_cli_shop_system.py` (6), `test_cli_fixture_matrix.py` F-architecture and F-architecture-tests (2) | 8 | `escaped_write` false window at `shop/store/repository.py:24` | Compiler owner |
| `test_cli_fixture_matrix.py` I-flutter-shop, J-compass (2) | 2 | hygiene `directory_unscanned`: a grouping node (`lib/presentation`) holds no module itself, only its child nodes | Decision: core or fixture |
| `test_cli_fixture_matrix.py` M-review-workflow (1) | 1 | hygiene: a `public` entry that no module reaches | Decision: fixture or core |
| `test_cli_native_prototype_patch.py` | 4 | TypeScript collection gap `role: resolution` on `tsconfig.json`, so no PASS | Compiler owner |
| `test_cli_python_gap_effects.py` | 1 | `x: eval('1') = 1` in a function reads UNKNOWN, the test expects PASS | Compiler owner |
| `test_cli_explorer_flat_python.py` (and `test_explorer_entry_points.py`) | 1 | `core_explorer._observed_scan` no longer exists (commit `05554c859`) | Studio owner |
| `test_cli_timings.py`, `test_cli_timings_protocol.py` | 2 | the timings page is the JSON frame; the protocol error text differs | Data owner |
| `test_cli_python_trojan_horse_name.py` | 1 | wall-clock bound (9 s against 6.7 s) on a shared machine | Measure again on the hosted runner |
| `test_cli_core_topology_identity.py` | 1 | passes on the merged tree (`77c0384a7`) | Done by others |

Retired guarantees (`tests/golden/mounted-receipt/interface-plants.json`). The plants `41`, `41b`, `41c`, `41f`, `41h` and `42` are RETIRED with no v6 equivalent: the guarantee (ownership by package name or `exact_modules`) is retired by the v6 directory-ownership decision. The v6 ownership is by directory: AD-3405 section "Ownership (O4)" (a component owns the modules below its directory). AD-2470 refuses a contract field that the core cannot check, and the v6 schema has no `packages` or `exact_modules` field. No single AD names "package ports retired"; the two ADs together and commit `9c2554f39` are the basis.

| Retired plant | Claim it made | Covered by |
|---|---|---|
| `41`, `41f` | a component package `app.gone` that the scan never sees | not covered: no package claim exists in v6 |
| `42` | the same, at the root | not covered |
| `41b`, `41h` | `exact_modules` that names no module | not covered; the nearest v6 case (a public entry that names no module) reads PASS: routed to `iface-1` |
| `41c` | a component with zero modules | not covered; v6 node with zero modules reads PASS: routed to `iface-1` |
| `41i`, `61`, `62` (kept) | a hidden violation outside the scan roots | `test_an_interface_row_without_the_scan_check_is_never_pass[41i-...]`, `[61-...]`, `[62-...]` in `tests/test_cli_core_interface_receipt.py` |

MOVED VERDICT for the independent reviewer: `tests/python_literal_forms.py` `Form.core` for an unproven Python import call moved from UNKNOWN to FAIL. Reason: the effect of the call is not bounded, so it is a window; an unapproved window is FAIL (AD-2260 rule 3, confirmed by the Integrator). A coverage or evidence gap stays UNKNOWN. The assertion "never PASS" and the proven-call text check are unchanged.

Retired in `tests/test_explorer_topology_local.py`: the assertion "the source module is unowned". A directory owns every module with a file below it (AD-3405 O4), so an unowned module with a file cannot exist. The test keeps the asset resolution, the shared-query and the no-`component:unowned`-edge assertions.

The matrix row M-review-workflow now expects UNKNOWN with the named hold (`expect.hold`: "No import of this module reaches the component"), not PASS; the fixture is unchanged. The core states a hygiene hold (`interface.usage_unknown`, "no module reaches the component") as UNKNOWN by design (AD-3405 section "Holds"; AD-2404 for the rule `unused_public`). A published entry that nobody uses does not FAIL unless a rule `unused_public` selects it. Fixture or expectation: for the Data owner.

## Corpus decision (tests/corpus/cases.json)

The only reader of the corpus is `tests/test_cli_native_core_scan_rust.py`. Its guarantee is unique: the facts of the Rust collector are byte-equal through both store doors, over many Rust inputs. The Rust tests `equal()` in `native/collect/src/rust_tests.rs` give the same check for 3 inputs only, so the corpus is kept for its Rust breadth.
Converted once, by hand, in the working tree (no converter is kept): the 95 Rust cases got a marker-6 root `.archkeel.json` and lost the retired `contract =` key of their `archkeel.toml`. Before the change those cases were refused at the config and the test passed with named refusals. After the change the run prints "99 equal fact sets; 0 named refusals".
Dropped: 147 cases with no reader by id (Python, TypeScript, Dart and flat-contract probes), the shared texts that nothing cites, and `HONEST` stays (read by `core_support.case_root`).
The test also needed `"mode": "verification"` in its request, the `frame` key of the reply, and `tests/frozen_native.py` now copies the root `.archkeel.json` (the copy of `native/` was refused without it).
`F811`: `ruff check --select F811 tests/` reports nothing on this tree; the idiom `from frozen_native import frozen_root as frozen_root` is the one that three other test files use.

Explorer files: `test_explorer_*` belong to `ci-py-1`. My edits to them are dropped; the files equal the `ci-py-1` versions after the merge. Findings for `ci-py-1` that remain: `test_explorer_verdict_snapshot.py` (7 tests, `shop/archkeel.toml` missing in the `shop_alone` tree) and `test_explorer_target.py` (2 tests, exit 2 instead of 0).
`test_cli_fixture_matrix.py` on the merged tree: 4 failures remain. `F-architecture` and `F-architecture-tests` hold the `escaped_write` window (Compiler owner). `K-python-realworld` and `K-python-realworld-plant-models-db` were not in the first list: Compiler or Data owner to triage.
