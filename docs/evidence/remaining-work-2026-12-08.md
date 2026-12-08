# Remaining work register (2026-12-08)

## Ready branches (integration coordinator; updated at each merge)

| Branch | Head | Ahead of `cutover/v6` | Blocking dependency | Owner | Merged at |
|---|---|---|---|---|---|
| `cutover/studio-fix-1` | `7e432a9cd` | 0 | none | Studio | `7e432a9cd` (in `cutover/v6`) |
| `cutover/harness-fix-1` | `06891ad4f` | 0 | none | Data | `77c0384a7` |
| `cutover/ci-rust-1` | `61d9e36e5` | 0 | none | CI Rust | `e60cea90f` |
| `cutover/ci-pack-1` | `fe394cfba` | 0 | none | CI pack | in `cutover/v6` |
| `cutover/e2e-1` | `ecbf3c3c8` | 0 | none | E2E | in `cutover/v6` |
| `cutover/compiler-fix-1` / `-2` | `b1482d3c4` / `fd2928ff0` | 0 | none | Compiler | in `cutover/v6` |
| `cutover/ci-py-1` | (no branch yet) | - | waits for the branch | CI Python | - |
| `cutover/iface-1` | (no branch yet) | - | waits for the branch | Interface agent | - |
| `cutover/legacy-1` | `66029d789` | 1 | **REBASE ONTO cutover/v6. `as_contract()` (harness-fix-1 `7e54c39f1`) is the ONE typed projection (step a done): drop your flat_contract renames, keep only what is still missing: marker-5 version machinery (`version.rs`, `Feature`, `document.rs`, `node.rs`, `canonical.rs`, `error.rs`), `provisional()`, second `grants()` reader, `node6_bridge.rs`, Drift Gates/Reach/RACI removal, the `wpa-1` partial work (do not merge it as is), then the ONE regeneration. Do not re-implement what v6 already has.** Conflict now: 19 files (contract, core, model, eval and report tests) | Legacy (WP-A) | - |
| `cutover/wpa-1` | `see git` | 1 | **DO NOT MERGE AS IS: it does not compile.** Handoff note below | Integrator (WIP), then Legacy | never merged |

`cutover/v6` = `77c0384a7`. Run `48047134026` is on it. It was pushed while run `48045400004` on `c9dd3f550` was still in progress, because the owner asked for the Data and CI fixes within 15 minutes; if the gate shows `48045400004` as cancelled, that is the reason.

**Handoff note for `cutover/wpa-1` (for the Legacy owner).** It holds my one commit of WP-A step b, partial.
- Done: deleted `KIND_GATES`, `FIELD_GATES` and `check_rule_features` (`contract/src/rules.rs`); removed the `version` parameter and the version gates from `contract/src/{read,premises,window_patterns,declarations,trojan_horse_reach,contract}.rs`; removed the `since` fields, `FieldVersion` and `rule_field_versions` from `contract/src/catalog.rs`, `contract/src/lib.rs` and `core/src/capability.rs`.
- Does not compile: `contract/src/node6_rules.rs:77` still passes `version`; unused imports in `declarations.rs` and `rules.rs`; unused `version` in `contract.rs:35`; `trojan_horse_reach.rs:253` unused `named`.
- Not done: `version.rs` (`ContractVersion`, `Feature`, `start`, `supports`) itself; `document.rs`, `node.rs`, `canonical.rs` (`version_text`), `error.rs` still use `ContractVersion`; `tools/rule_catalog.py` still reads `since` and `rule_field_versions`; `docs/rules.md` and the catalog schema are not regenerated.
- Rule: do not merge this branch as is, and do not add a compat path to make it compile.


## E2E workflow and the legacy rejection (facts from `cutover/e2e-1`)

Reproduce, wheel mode: `ARCHKEEL_ALLOW_BUILD=1 ARCHKEEL_BUNDLE_NATIVE=1 uv build --wheel --no-sources --out-dir dist/native`, then `ARCHKEEL_E2E_WHEEL=$PWD/dist/native/<wheel> uv run --extra mcp python -m pytest tests/test_e2e_v6_workflow.py -p no:xdist`. Source mode runs without the variable. Result of the E2E owner: both modes pass the same flow (4 passed, 1 skipped = step 8, the authorization, which is manual).
**Gap:** no hosted job sets `ARCHKEEL_E2E_WHEEL` (`git grep` in `.github`, `Makefile`, `tests/areas.py`: no hit), so the wheel mode is SKIPPED in hosted CI. It is a skipped mandatory check until the owner decides on a workflow change; I made none.
**WP-A acceptance for the Legacy owner:** a retired contract is refused with a named error that says RETIRED FORMAT and what to do (run init or rewrite): a flat `contract =` file, a marker-5 or older `.archkeel.json`, and a system document. Today a flat file gives "missing root" and a marker-5 file gives `expected schema "archkeel-contract-6"`: neither names the format. One negative test through the real Core per form; the E2E test asserts the named text.
**Heavy-run slot:** it is the bottleneck. CI agents pause broad full-suite runs while the wheel E2E runs.
The Writer has no `add_rule`: rules stay human-edited (authorization). Accepted.

## Gate delta: run `48040167607` (head `62e414362`) against run `48034062176` (head `4e8d348be`), first causal error per job

| Job | Before | Now | First causal error (now) | Owner |
|---|---|---|---|---|
| Tests: reports | 22 setup errors, no Studio assets | same 22 | `tools/studio_ui.py:37` Node/assets missing for the `reports` area | FIXED in `c9dd3f550`: the area builds the assets |
| Native: Rust tests with compiler facts | 2 failed | 1 failed | `a_shop_direct_call_needs_its_binding_and_not_whole_scan_coverage` (`shop/store/repository.py:24` `escaped_write`) | Compiler (SND-01) |
| Tests: core scans | 3 failed | 3 failed | `test_clean_typescript_scan_has_the_exact_rule_set`, 2 x `core_scan_target_tag` (refused) | ci-rust-1 fix merged, not yet in a run |
| Tests: collectors | 2 failed | 2 failed | 2 x `serde_dispatch`: `cargo check failed in the default configuration` | Compiler |
| Tests: CLI and core | many | many | `test_an_interface_row_without_*` (refused), `('FAIL', 1, 4) == ('FAIL', 1, 3)`, `too many values to unpack` | ci-py-1 / Data |
| Tests: self-check and CI | 1 failed | 1 failed | `test_phase_timings::test_reference_report_writes_distinct_pages_and_measures_render` reads JSON as HTML | Data |
| PR base checks | self-check FAIL | self-check FAIL | the gate reads the verdict FAIL: 12 module cycles, 91 REQUIRES, file size 15, 446 windows | owners of the findings |
| Native: Rust checks and dependency policy | failed | failed | no error line in the log (the job ended in the checkout cleanup); not diagnosed | CI Rust |

Reference: the independent audit `c64e9c46f` (PR #2527 comment 7512829790). One register; finding IDs are the audit's. Head: `cutover/v6` (`git log`). Gate: **PR** = before #2527 merges, **REL** = before the 5.0 release, **POST** = after.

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

Decisions of 2026-12-08, option A: the self-check, the required checks, branch protection, security policy and verdict semantics are not weakened. Columns keep three states apart: PROPOSED (written in the contract by an agent), AUTHORIZED (a person decided it, with the decision cited), ENFORCED (a rule reads it today and what it proves).

| # | Rule / permission | Proposed | Authorized | Enforced and what it proves | Owner decision of 2026-12-08 |
|---|---|---|---|---|---|
| 1 | `EXTERNAL-*` (18 rules) and `EXTERNAL-COMPLETE` | one rule per dependency, allowed set = the crates that declare it (`decided_by: agent`) | none | enforced: an import of the dependency from a crate outside the set FAILs; it does not prove the crates need the dependency | individual narrow authorization only; Data investigates `serde_json`/`schemars` in eval/model, Compiler `sha2` in python/build-support |
| 2 | `LAYERS` | order foundation < transport < collector < collection < contract < model < evaluation < report < core | none | not decided: it reads UNKNOWN in every run (waits on unresolved evidence), so it proves nothing today | stays a proposal until justified by responsibilities and actual dependencies; no silent removal or waiver |
| 3 | Generated code (SIM-01) | none | none | the scan reports 2661 gaps; the AJV decision stands: standard generation, no exclusion, no approval, no weaker scope | generated provenance is distinct from evidence completeness; do not weaken the scope |
| 4 | The 446 windows | none | none | `WINDOWS-ACCEPTED` FAILs for each unapproved window | grouped by root cause by Compiler (`compiler-fix-2`); no blanket approval; a window becomes a door only with binding evidence |
| 5 | `NATIVE-INTERFACE-BOUNDARY` | not ported | the old rule was architect-decided | not enforced for the native crates | agent on `cutover/iface-1` |
| 6 | The other ported root rules (assignment, cycles, file size, neutral-profile, public-has-a-user, shell rules) | carried with their old role | the old architect decision is the only authorization | enforced: each FAILs at its site | no group authorization; each keeps its own row |

### External dependency review (PROPOSAL for every row; the owner decision of 2026-12-08: individual narrow authorization only)

Kind: prod = `[dependencies]`, build = `[build-dependencies]`, dev = `[dev-dependencies]`. Enforcement: the rule `EXTERNAL-<NAME>` reports an import of the dependency from a source outside the listed crates; it reads the code of the scan, not `Cargo.toml`. A `Cargo.toml` entry or an observed use is not an authorization. No row is authorized.

| Dependency | Crates (kind) | Purpose | Investigation | Proposed permission |
|---|---|---|---|---|
| serde | 12 crates (prod) | typed facts and frames | not investigated | keep for crates that own a typed record |
| serde_json | 12 prod crates | JSON text at the boundaries | eval: dev only, no production use (Data, `external-dependency-investigation-2026-12-08.md`); model: 3 uses (`gaps.rs:257` digest, `symbols.rs:293`, `symbols/inventory.rs:42` enum words) | eval: none in production; model: remove by moving the digest to `facts::identity::stable_id` and the two word conversions to the enum owner `facts` (not a one-line change; keep for this candidate) |
| schemars | eval, model, core, report, facts, contract (prod) | JSON Schema of frame types | eval: derive on `Conformity`, `RunScope`, `WindowDecision`, `ApprovalRejection`, `RejectedApproval`; model: derive on `Window`, `WindowOrigin`, `WindowDiagnosis`, `Measures`; the derive must sit on the type | eval and model: derive only, on frame-published types |
| sha2 | python, facts, snapshot, store, contract, build-support (prod); report, dart-grammar (dev) | digests | `EXTERNAL-SHA2` lists `report`, which has `sha2` only as a dev dependency (Data narrows the rule); Compiler investigates python and build-support | `snapshot`, `store`, `facts`, `contract`; python and build-support await the Compiler's finding |
| flate2 | wire, store (prod); 7 crates dev | compressed replies | not investigated | `wire`, `store` |
| toml | python, collect (prod) | `archkeel.toml`, `pyproject.toml` | not investigated | `collect`; python reads `pyproject` scripts |
| tree_sitter, tree_sitter_typescript, tree_sitter_language, cc | typescript, dart, dart-grammar | parsers and the C grammar build | not investigated | the owning collector crates only |
| syn, proc_macro2 | rust (prod) | reads Rust source | not investigated | `rust` only |
| ruff_python_parser / _ast / _text_size | python (prod) | reads Python source | not investigated | `python` only |
| saphyr | dart (prod) | reads `pubspec.yaml` | not investigated | `dart` only |
| unicode_ident | contract (prod) | names in the grammar | not investigated | `contract` only |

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
