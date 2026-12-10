# Remaining work register (2026-12-08; updated 2026-12-10 through `release/5.0` @ `d7d4c9848`)

## Current verified snapshot (2026-12-10, `release/5.0` @ `d7d4c9848`)

Authoritative release branch: `origin/release/5.0` at `d7d4c98485454edcae8f9c246d4646bea10b1710` (PR `#2458` -> `main` is the **sole active release PR**). `#2531` and `#2532` verified on wheel `archkeel-4.0.2.dev3198+g0dfb15b78-py3-none-macosx_11_0_arm64.whl` and closed; Final Wave 3 closure landed at `d7d4c9848`. Architecture acceptance is NOT yet granted (`Grant.constants` grammar decision pending).

### Candidate Progression (`cc51abd20` -> `d7d4c9848`)

12. **W3-P1C (`5200db856`, reviewed `APPROVE`):**
    - Consolidated `WhyUnknown` display strings into `core_words.UNKNOWN_CAUSES`, dropped duplicate `WHY` & `NOT_FOUND_PREFIX`, grouped findings by Core `(rule, ends, cause)`, bounded `windows()`, fixed `init` existing-file refusal, aligned `README.md`/`docs/onboarding.md`, captured 13 live CLI transcripts (`w3_cli_transcripts.md`).
    - **LOCAL VERIFIED:** `ruff`/`mypy` 0 errors, `281` targeted pytests passed.
13. **W3-P0A (`1f33e4275`, reviewed `APPROVE`):**
    - Broke 2-member `native/eval` cycle (`annotation_core.rs`, `0` cycles across `native/eval`); removed `crossing::grant_covers` & `has_grants` empty-selector wildcards (`empty_grant_selectors_permit_nothing`); cleared syntactic TS symbols when `typescript_declarations = true` opts into compiler declarations; aligned all 14 CLI/collector regressions from Run `48494369106`.
    - **LOCAL VERIFIED:** `archkeel-eval` `299 passed + 4 doc-tests`, `archkeel-collect` `164 passed`, `84/84` targeted pytests. Closed `#2276`.
14. **W3-P1B (`6b76d907d`, reviewed `APPROVE`):**
    - Isolated `CARGO_TARGET_DIR` per temp repo in `native/core/src/{scan_tests,scan_attribute_tests}.rs` (`2,215` parallel Rust workspace tests + `15` doc-tests = `0` failures); eliminated $O(N^2)$ `utf8_text`/span scans in `native/typescript/src/` (`200k` TS debug ~2.7–2.9× faster; `test_cli_native_core_scan_large.py` `42 passed in 45.18s`); profiled `eval` (`25.78s`) & warm `rustc-facts` (`46.89s`).
    - **HOSTED CI (`48510473740` on `6b76d907d`):** **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASS** (incl. Linux 200k TS controls; closed `#2529`); `PR base checks` & `PR gate` remain red pre-`W3-P0C`.
15. **W3-P0B (`33e7e8b72` + `accca887b`, reviewed `APPROVE`):**
    - Honored explicit `scan.exclude` in `init_areas.py` + `discover.rs` (`is_excluded_path` bypasses heuristic `test_*.py`/`*_test.py` exclusion when configured -> recovers DATAMIMIC CE production modules `test_result_exporter.py` & `data_mimic_test.py` without blanket directory heuristics); forwarded `usable.node_walk.excluded` out-of-band to `survey/outside.rs` (zero protocol `10.0.0` change, zero `tests_ce/conftest.py` false holds while preserving `outside_file_withholds_symbols` on included scripts); wired `Need::GrantUses` + `Symbols::join` + deterministic Python member sites (`sites.rs`, `member_index.rs`, `member_scope.rs`, `member_sites.rs`, `call_count.rs` aligned).
    - **LOCAL VERIFIED (`accca887b`):** `ruff`/`mypy` 0 errors, `cargo fmt`/`clippy` 0 warnings, `archkeel-python-collector` (`423`), `archkeel-model` (`160` + `4` doc-tests), `archkeel-collect` (`164` + `7` isolated), `archkeel-core` (`225`), `278` pytests (`17.24s`), plus DATAMIMIC CE (`RandomSource` `PASS`/`FAIL`, `StrEnum` `UNKNOWN`, `484` DATAMIMIC unit tests).
16. **W3-P1A (`0d5bfe267`, reviewed `APPROVE`):**
    - Removed `ModelTree` (`native/model/src/tree.rs`), `HygieneScope`, `RunScope`, unmounted `native/report/src/report.rs`, fixed `D15` pre-eval `Named`/`Ruling` coupling (`core/{engine,dual_run,rules}.rs` -> post-eval `eval::decide_run`), narrowed `capability.rs` (`-7`) and crate exports (`contract`, `model`, `eval`, `report`, `core`, `facts`), fixed `door_match::sites_of` silent fallback & `IndirectWindow::anchor` (`Option<String>` + regenerated `archkeel-core-frame-2.schema.json`), and deduplicated `written_coverage::holds` (`evaluate` `26.815s -> 18.993s`, `-29.2%`). Net `-94` lines (`78` files).
    - **LOCAL VERIFIED (`0d5bfe267`):** `ruff`/`mypy`/`cargo fmt`/`cargo clippy` 0 issues; full Rust workspace (`164+122+155+6+298+57+160+423+53+277+38+40+148+38+5+225` unit + `4+4+7` doc tests) + `144` pytests (`17.16s`).
17. **W3-Perf-Rustc (`00c960f99` + `c934a45a2`, reviewed `APPROVE`):**
    - Short-circuited Pass-1 (`CheckDev`/`CheckIndex`) & Pass-2 (`CheckRelease`) warm `rustc-facts` cache hits without deleting `raw.index` or invoking Cargo (`prepare.producer` `52.957s -> 3.612s` median, `-93.2%`, `14.7x` faster; `100%` cold/warm frame parity), hashed deduplicated `job.manifest` + `members.manifests` (`manifests_sha256`), and shared `SourceDigestCache` across configs while keeping uncached disk TOCTOU hashing on seal.
    - **LOCAL VERIFIED (`c934a45a2`):** `cargo fmt`/`clippy` 0 warnings, `archkeel-collect` (`164` + `7` isolated), `archkeel-core` (`225`), and `--ignored` controls (`virtual_workspace_root_manifest_edit_invalidates_both_caches`, `warm_receipts_changed_during_cargo_are_not_complete`) + `make core` passed.
18. **W3-Studio-UX (`90ddb2f70` + `cb91c44ac`, reviewed `APPROVE`, [#2531](https://github.com/rapiddweller/archkeel/issues/2531)):**
    - Replaced `<Studio key={round}>` remount with `artifactVersion` (`App.tsx`), seeded persisted mode synchronously, waited on `contractSnapshot` before `design` restore (zero false fallback on planned-only reloads), reconciled removed selections to nearest parent (`#studio-reconcile-notice`); added pure `positionsRef` + `.archkeel.layout.json` clearing on Reset/Auto arrange (`workspace.ts`, `useContractDraft.ts`); enabled ~3s/focus live refresh when clean with dirty guard (`#studio-revision-banner`, `StudioControls.tsx`); enabled node dragging (`UmlBoard.tsx`, `MapDiagram.tsx`), pan isolation (`DesignCanvas.tsx`), and `Opaque`/`Record`/`Enumeration` tooltips (`studio-model.ts`, `inspector/**`).
    - **LOCAL VERIFIED (`cb91c44ac`):** `make studio-ui-generate && make studio-ui-check`, `ruff`, **61/61** Studio tests (`28.93s`), **101 passed, 2 skipped (wheel)** Explorer browser tests (`57.79s`), plus 11/11 DATAMIMIC CE Chrome scenarios (`#2531` stays open until installed-wheel E2E + CI).
19. **Workstream C (`dee5344c8`, reviewed `APPROVE`, [#2532](https://github.com/rapiddweller/archkeel/issues/2532)):**
    - Added `src/archkeel/explorer_mcp_diagnostics.py` (`session_diagnostics` / `diagnose_host_setup` / all 7 diagnostic classes / `contract_edit_schema_summary` derived from `archkeel-edit-outcomes-1.json`, `archkeel-contract-6.schema.json`, `core_contract`, and `CONTRACT_OPERATIONS`), updated `explorer_mcp_session.py` (`mode`, `config`, `system`, `binary`), updated `skills/archkeel/SKILL.md` (+ symlinked `cli/assets/SKILL.md`), `README.md`, `docs/explorer.md`, `docs/onboarding.md` for MCP-first agent workflow + pinned Codex setup + 10-step `contract_edit` flow, and added real `StdioTransport` workflow tests (`tests/test_mcp_transport_workflow.py`).
    - **LOCAL VERIFIED (`dee5344c8`):** `ruff check`/`format`, `mypy` (`65` files), and **`98/98` passed in `9.95s`** (with `studio_assets` built). `register_session_diagnostics` hook ready for `explorer_mcp.py` wiring alongside Workstream B.
20. **Workstream B & MCP `session_info` Wiring (`66a35feeb`, `7dcce65c0`, `f856b2214`, reviewed `APPROVE`, [#2532](https://github.com/rapiddweller/archkeel/issues/2532)):**
    - Added cohesive shared `relationship_review` query (`explorer_review.py`, `/api/v1/review` fingerprinted, MCP `relationship_review`) + `findings(group_by="pair_cause")` drill-down (`explorer_verdict.py`, `explorer_verification.py`), enforcing `_uses_allows` & `:uses:`/`:opaque:` matching (preventing false `covered`), skipping `lifecycle == "planned"` grants, filtering direction consistently across `_SITE_KINDS` and `kind='import'` fallback, matching boundary units (`explorer_map_relations.py`), enforcing 16 KiB `_bounded` budget, detecting newly created `.archkeel.json` files, resolving `definition:...` parents to modules, and wiring `register_session_diagnostics` (`session_info` + `relationship_review` -> 26 MCP tools) into `explorer_mcp.py`.
    - **LOCAL VERIFIED (`f856b2214`):** `ruff check`/`format` (`570` files), `mypy` (`66` files), and **`136/136` passed in `13.85s`** (`test_explorer_review_{query,drilldown}.py`, `test_mcp_transport_workflow.py`, `test_studio_http_contract.py`, `test_explorer_verdict*.py`, `test_explorer_mcp*.py`, `test_explorer_agent.py`, `test_skill.py`, `test_shipped_skills.py`).
21. **W3-P0C (`99f0cdfb2`, reviewed `APPROVE`):**
    - Closed Rust crate-root/internal leaks (`native/rust/src/{lib,type_reach,type_reach_facts}.rs`, `native/report/src/explorer.rs` `DirectCall` facade, removed `RuleKind` aliases in `native/eval` & `native/core`), deduplicated `STANDARD_LIBRARY` via `owner_table_rows`, scoped `requires_uses::profile_uses` via `component_in_evidence`, normalized `opaque` vs `record`/`enumeration` drift, removed duplicate cross-contract bindings, and authored minimal `provides` + `requires`/`uses` grants across 16 native crates (zero `*` or empty grants): **`INTERFACE-BOUNDARY: 109 -> 0`**, **`REQUIRES: 8,555 -> 25`** (remaining 25 are solely 14 `pub const` items across 11 constants because `node6` `Grant` has no constants grant selector), `0 binding_mismatch`, `0` new `UNKNOWN`.
    - **LOCAL VERIFIED (`99f0cdfb2`):** `ruff` clean (`570` files), `cargo fmt`/`clippy` 0 warnings, full Rust workspace tests + `make core` + impacted Python native/CLI suites passed.
22. **CI Area + `Need::GrantUses` Soundness + Workstream A+D Studio Review (`b92c24f44`, `f931f0f8f`, `a1b140954`, `fc64753f5`, reviewed `APPROVE`, [#2532](https://github.com/rapiddweller/archkeel/issues/2532)):**
    - `b92c24f44` (`APPROVE`): Mapped `"test_mcp_*.py"` in `"CLI and core"` (`tests/areas.py`), preserved `Need::GrantUses` on lifecycle-less `DeclaredTypeKind::Opaque` (`native/core/src/contract.rs`), trimmed `scan_signature_tests.rs` <= 500 lines (`298` eval + `4` doc-tests, `234` core tests, `65` pytests, `157` non-rust fixture matrix).
    - `f931f0f8f` + `a1b140954` (`APPROVE`): Integrated Studio Review Intent-vs-Impl comparison, resizable `>= 80%` Findings drawer with grouped source previews, addressable `Runtime -> IO` selection across facets, neighbor focus, unit-labeled counts, target-mode disclosure, and Inspector order/contradiction fix (`174 passed in 62.51s` across `tests/test_make_gate.py`, `tests/test_studio_*.py`, `tests/test_explorer_*_browser.py`). Quiescent `make self-check` on `a1b140954`: `0` files > 500 lines, `0` cycles, `INTERFACE-BOUNDARY: 0`, `REQUIRES: 25`, `binding_mismatch: 0`, `136` total findings (`core_seconds: 210.228679`, `evaluate: 27.068107`, `collect: 6.648919`, `prepare: 175.209011`).
    - `fc64753f5`: Aligned `tests/test_e2e_v6_browser.py` MCP tool count `24 -> 26` (`relationship_review`, `session_info`).
23. **16 KiB `relationship_review` Budget + Scoped Review Latency Optimization (`5f2deea51`, `11ef6e2af`, `0dfb15b78`, [#2532](https://github.com/rapiddweller/archkeel/issues/2532)):**
    - `5f2deea51` + `11ef6e2af` (`APPROVE`): Bounded all variable-length `relationship_review` arrays (`explorer_review_budget.py`) within `16 KiB` (`_ANSWER_BYTES`) while preserving unfiltered `condition_counts`, `counts["underlying_sites"]`, `counts["unresolved_sites"]`, and minimum 1 `observed_accesses` entry (`32 passed`).
    - `0dfb15b78`: Pre-indexed findings (`build_finding_index` / `match_indexed_findings` in `explorer_review_budget.py`), added per-batch SQLite element cache (`present_finding` in `explorer_finding.py` + `explorer_verdict.py`), and computed `boundary_for(0)` once in `fit_review_answer` — reducing DATAMIMIC CE `io` scoped review latency from `5.26s–8.56s` to `0.904s` (`bytes=15788`, identical `component_boundary` & `counts`).
    - **LOCAL VERIFIED (`0dfb15b78`):** `file_size.py` (`0` > 500 lines), `ruff check`/`format`, `mypy` (`4` source files clean), `pytest` (`34 passed in 7.01s`), `make native-wheel` (`archkeel-4.0.2.dev3198+g0dfb15b78-py3-none-macosx_11_0_arm64.whl`: `twine check --strict` PASSED, `1` `native_wheel`, `10 passed, 1 skipped` `test_cli_installed_wheel.py`, `7 passed, 1 skipped in 26.62s` `test_e2e_v6_{workflow,browser}.py`), and complete installed-wheel DATAMIMIC CE (`53ada3d2b`) acceptance (`accept_5_0_wheel.py` exit `0` in `57s`: all `#2531` UX checks + all `#2532` MCP `26` tools / `StdioTransport` / HTTP parity / Chrome Studio scenarios `PASS`; `validate` `core_seconds: 1.199578`). Closed `#2531` and `#2532`.
    - **HOSTED CI (`48557612039` on `0dfb15b78`):** **12/12** functional, native, Windows type check, and macOS arm64 wheel E2E jobs **PASS** (only `PR base checks` & `PR gate` fail on pre-existing self-check findings).
24. **Final Wave 3 Closure (`d7d4c9848`):**
    - **§2 Eval Authority Preserved (`explorer_finding.py`, `explorer_review_budget.py`, `explorer_review.py`):** `_matching_grant` flags `via_type_or_uses`; `eval_requires_state` reads `complete_requires` + `rule_unknown` holds from Eval SQLite tables; `classify_granted_site` & `_classify_sites` forbid `"covered"` when `mgaps` exist, when no `complete_requires` rule exists, when `REQUIRES` is `UNKNOWN`, or when a `type`/`uses` match lacks member-access evidence (`test_incomplete_member_evidence_with_matching_grant_is_never_covered` negative control passes).
    - **§3 Complete Query Access (`explorer_review_budget.py`, `explorer_queries.py`):** `fit_review_answer` emits `drilldown` pointers (`relationship_review` + `cursor`, `findings`, `unknowns`, `contract_read`, `relations`) for every truncated bucket within `16 KiB`; verified full cursor & `findings` recovery (`280` sites, `200` findings).
    - **§4 Layout/Rescan Race Closed (`core_explorer_http.py`, `useContractDraft.ts`, `App.tsx`):** Added server `_ExplorerServer.write_lock` serializing `run_edit` and `run_rescan` (preserving `409` on overlapping rescans via `rescan_lock`) and client `layoutQueueRef` + `waitForLayout` awaited in `runRescan` before `rescanViews()`. Verified concurrent HTTP `set_layout` + `rescan` (`200`/`200`) and zero-delay Chrome `Auto Arrange` -> `Rescan source`.
    - **LOCAL VERIFIED (`d7d4c9848`):** `make studio-ui-generate && make studio-ui-check`, `tools/file_size.py` (`0` > 500 lines), `ruff check`/`format`, `mypy` (`0` issues), `pytest` (`51 passed in 26.41s`), and local `make self-check` (`0` files > 500 lines, `0` cycles, `139` violations, `59` UNKNOWN).
    - **HOSTED CI (`48564953347` on `d7d4c9848`) & Self-Check Reconcile:** **12/12** functional, native, Windows type check, and `wheel-e2e / Native wheel: macOS arm64` jobs **PASS** (`2` matrix/Windows wheel skipped; `PR base checks` & `PR gate` fail on pre-existing/open Self-Check findings). Reconciled `selfcheck-frame`: **`67` rules** (`PASS: 6`, `FAIL: 2`, `UNKNOWN: 59`), **`139` findings** (`REQUIRES: 25` across `14` qualified constant bindings awaiting `Grant.constants` owner decision; `WINDOWS-ACCEPTED: 114` = `111 + 3` from §4 lock/queue writes with preserved individual finding/evidence IDs), **`382` gaps** (`262` `collection_gaps` [`215 source_resolution_gap`, `47 collection_gap`] + `120` `gaps` [`117 interface.usage_unknown`, `3 contract_hygiene_not_ported`]).

### Earlier Candidate Progression (`117b331ad` -> `cc51abd20`)

8. **D3 Dogfooding Integration (`055371bbd` + `91db66c79`):**
   - Merged frozen target architecture contract (`055371bbd`) and refactored `native-model`, `native-eval`, and consumers (`91db66c79`) directly into `release/5.0` (closing `NATIVE-NEUTRAL-EVAL-NO-PROFILE` and `NATIVE-NO-MODULE-CYCLES` introduced at `8c14786b0`, reducing findings `243 -> 70`).
   - **HOSTED CI (`48469511975` on `91db66c79`):** **11/12** functional/native/Windows/macOS-arm64 jobs **PASS** (`Windows native type check`, `wheel-e2e / Native wheel: macOS arm64`, `Native: Rust checks and dependency policy`, `Native: Rust tests with compiler facts`, `Tests: core scans`, `Tests: native impl oracle`, `Tests: reports`, `Tests: native collector evidence`, `Tests: native collectors`, `Tests: collectors`, `Tests: self-check and CI`). `Tests: CLI and core` had **3** test-alignment failures (`test_explorer_target_interface.py::test_declared_signature_is_the_signature_in_the_source`, `test_studio_geometry_browser.py` `[1440-900]` & `[1920-1080]`), all fixed in `f32151fb7`. `PR base checks` failed on honest Self-Check (`70` violations: `3` `INTERFACE-BOUNDARY` crate-root leaks outside `native-model`/`native-eval`, `67` `WINDOWS-ACCEPTED` AJV/Python; `CYCLES` `0 found / 2 wait`). `PR gate` failed accordingly.
9. **Wave 1 Closure & Schema/Fixture Alignment (`2c15b40f0` -> `ec96d64f2` -> `3a6b47666` -> `f32151fb7`):**
   - `2c15b40f0` (**W1-C / F15**): Dropped legacy `frame.details` matching (`_match_detail`, ordinal `rows.pop(0)`) in `src/archkeel/cli/core_explorer_verdict.py` and preserved Core's canonical `verification.findings` order in `src/archkeel/explorer_verdict.py` (closes `D03`, advances `D13` & `PATHS-10` on the Shell side).
   - `ec96d64f2` (**W1-B / F2 + F4 + F13**): Replaced ad-hoc contract projection with typed `node6_grants.rs` (narrowed `type_bindings`) and `node6_declarations.rs` (`model.rs`, `node6_projection.rs`, `node6_references.rs`, `node6_signatures.rs`), and simplified `native/core/src/hygiene.rs` (closes `D29` & `R02`; finishes `hygiene.rs` cleanup after `D28`/`D31`–`D33`).
   - `3a6b47666` (**W1-A / F1 + F2-Sig + F3 + F9**): Added Rust structural symbols (`native/rust/src/{definitions,scan_definitions,symbols}.rs`), `signature_conformity` + `signature_annotation` + `signature_relation` (`native/model`, `native/eval`), missing-definition fails, and F9 soundness fixes across `interface.rs`, `proof.rs`, `scope_receipt.rs`, `uml_facts.rs` (closes `ST-7975-2`).
   - `f32151fb7` (**Schema & Fixture Alignment**): Regenerated `schema/archkeel-core-contract-2.schema.json` and aligned fixtures (`fixtures/F-architecture/...`) and tests (`contract_operation_v6_tests.rs`, `written_doors_soundness_tests.rs`, `test_collector_false_pass_rust_module_and_item.py`, `test_explorer_target_interface.py`, `test_studio_geometry_browser.py`) for Wave 1 F4, empty-interface enforcement, and the 3 Run `48469511975` `Tests: CLI and core` failures.
   - **LOCAL VERIFIED (`f32151fb7`):** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, **1,165** Rust tests + **15** doc-tests, and **391** targeted pytest cases passed (**0 failed**).
   - **HOSTED CI (`48474017448` on `f32151fb7` — `in_progress` at snapshot time):** **10 completed (`success`)** (`Windows native type check`, `Tests: native collector evidence`, `Native: Rust checks and dependency policy`, `Tests: collectors`, `Native: Rust tests with compiler facts`, `Tests: core scans`, `Tests: self-check and CI`, `Tests: native collectors`, `Tests: reports`, `Tests: native impl oracle`); **3 still `in_progress`** (`PR base checks`, `wheel-e2e / Native wheel: macOS arm64`, `Tests: CLI and core`); **2 `skipped`** (`wheel-e2e / Native wheel: Windows x86_64`, `Native wheel: ${{ matrix.target }}`).
10. **Wave 2 + Track B + Track D + #2276/#2529 Integration (`f32151fb7` -> `cc51abd20`):**
    - Cherry-picked `5d314b5e7` + `e6cd63459` (**W2-B**): `R06` fallible thread spawning (`native/collect/src/facts_lock.rs`, `native/core/src/main.rs`), `R10`/`D44`/`D47` `Snapshot::read` digest coherence (`native/snapshot/src/snapshot.rs`), `R13`/`D24` positive completeness evidence (`native/collect/src/producer.rs`), `D15` audit (`native/core/src/rules.rs` `archkeel_report::{Named, Ruling}` pre-Eval import retained and audited for Wave 3), and obsolete fallback removals in `src/archkeel/cli/core_explorer_verdict.py`, `src/archkeel/explorer_records.py`, `src/archkeel/explorer_mcp_session.py`, and `native/report/src/verification.rs`.
    - Cherry-picked `e8d712bb4` (**W2-A**): deterministic contract enforcement in Eval (`type_conformity.rs`, `variant_conformity.rs`, `requires_grants.rs`, `requires_uses.rs`, `signature_conformity.rs`) for `record` fields/types, `enumeration` plain/carrying variants, `opaque` field restriction, `DataType.methods`, `Constant.type`, `Grant.uses`, `Grant.obligation`, empty public interfaces (`interface_empty_tests.rs`), and honest `native/core/src/hygiene.rs` hold retirements; Rust enum variants and constant annotations (`native/rust/src/{definitions,scan_definitions,symbols}.rs`).
    - Cherry-picked `a22e6cee0` + `12532eb13` + `83c84f070` (**W2-D + AD-3405**): TypeScript structural symbols in `native/typescript/src/symbols*.rs`, `Profile::TypeScript => symbol_facts: true` (`native/facts/src/profile_traits.rs`), `Capability` (`native/core/src/capability.rs`), `signature_annotation_ts.rs`, `Use.members` `Seq<Name, 0, true>` (`FROZEN_FILE_SHA256 = 5de14ea0...`), regenerated `schema/archkeel-{contract-6,core-contract-2}.schema.json` + Studio bundles + `docs/rules.md`.
    - Cherry-picked **`#2276`** (`2f17ea5b2`, `55c25c4e4`, `1957488e9`): Python chained/destructured/`__import__`/walrus/lambda/RHS-starred construct alias soundness (`native/python`: `419 passed`).
    - Cherry-picked **`#2529`** (`e60dd837f`, `2167ae6b2`): eliminated all upward `.parent()` AST walks in `native/typescript/src/` via iterative `TreeCursor` passes + 200k-link linear parse test (`143 passed`; `test_cli_native_core_scan_large.py` `42 passed in 51.75s` on quiet CPU).
    - Cherry-picked **Track D** (`4ff01603e`, reviewed `APPROVE`): fixed silent `--all` hold/package truncation (`core_verdict_view.py`), `Not a directory` error-rewrite bug (`core_words.py:150`), truncated contract-issue metadata (`core_contract.py:217`), unified `studio --target` refusal formatting (`core_only.py:276`), plus `tests/test_cli_human_acceptance.py` and 13-scenario transcripts.
    - Cherry-picked **Track B** (`4d17a5c45`, `284da383d`, reviewed `APPROVE`): extended `archkeel init` (`init_discovery.py`, `init_areas.py`, `init_binding.py`, `init_draft.py`) to Python (`src/`, flat, multi-package, namespace, `[tool.setuptools.packages.find]`, `archkeel.toml` refusal), fixed `core_init.py:27` (`archkeel studio` + `--out`), updated `core_help.py` & docs/skills.
    - **Shop-System alignment (`cc51abd20`):** Updated `tests/test_cli_shop_system.py:124-139` so the `TYPE_ONLY` removal proves the `Connection` import hold clears while `REQUIRES-COMPLETE` remains honestly `UNKNOWN` (`"collector states no member-access evidence for grant.uses"`). **Routed to Wave 3:** 4-part Python multi-part `Grant.uses` member-access evidence (`Needs::symbols()`, `Graph::join_profile` multi-part symbols, Python `survey/declared/sites.rs` `ExprAttribute`/method calls).
    - **Quiescent `make self-check` on immutable `cc51abd20` (2026-12-10, `binding_mismatch = 0`, `size: 0 files > 500 lines`):**
      - Verdicts (`67` rules): `PASS=6`, `FAIL=4` (`REQUIRES`, `INTERFACE-BOUNDARY`, `WINDOWS-ACCEPTED`, `NATIVE-NO-MODULE-CYCLES`), `UNKNOWN=57`; `169` gaps (`0` `binding_mismatch`; unresolved written sites dropped `3,225 -> 842` distinct after fixing concurrent `cargo fmt` interference!).
      - **Cycle reconciliation:** **30-member** `native-contract` cycle (`f32151fb7`) is **100% BROKEN (0 cycles in `native-contract`)**. **1** new **2-member** cycle introduced in W2-D between `native/eval/src/signature_annotation.rs:255` and `native/eval/src/signature_annotation_ts.rs:9` (`VIO-d0f84f859bb81c95`, routed to Wave 3).
      - **`NATIVE-PUBLIC-HAS-A-USER` reconciliation (`150 FAIL -> 0 findings, UNKNOWN`):** With valid `rustc-facts` (`0` `binding_mismatch`), all false `150` `FAIL` items vanished (`0` findings); the rule now holds `UNKNOWN` solely due to `31` undecided public items under `380` unresolved Rust written sites + `47` gaps (`12` unauthorized gap pairs), matching Wave 3's exact `31`-item ground-truth audit (`wave3_api_abstraction_analysis.md`).
      - **`REQUIRES` reconciliation (`8,024 -> 8,577` findings):** `8,530` `"missing dependency port"` (`+506` from TypeScript structural symbols + P0-1 blanket type-grant removal on `15/17` un-annotated `native/*` self-contracts) + `47` `"undeclared component dependency"` (`native.archkeel_wire -> native.archkeel_facts`). `INTERFACE-BOUNDARY`: `8 -> 110` (`102` `"missing provider publication"` on `native.archkeel_contract.node6_declarations` + `8` crate-root leaks). `WINDOWS-ACCEPTED`: `67 -> 71`.
      - **Wave 3 API & Abstraction-Fitness Blueprint (`wave3_api_abstraction_analysis.md`):** Mapped all 6 core crates (`model` `94` root exports / `ModelTree` wrapper to remove / `24/78` `opaque` drift; `eval` `46` exports / `RunRows::into_parts()` 4-tuple / `HygieneScope` / `20/39` `opaque` drift; `contract` `80` exports / `pub mod testing` 21 items / `FieldPresence`; `facts` `24 pub mod` / `75/189` `opaque` drift / untyped `VisibilityDetail`/`Parameter` strings / 3x `STANDARD_LIBRARY` parsers; `report` `19` exports / `RunScope` pass-through / `Named` D15 pre-eval coupling / dead `Ruling` methods; `core` 7 bare `pub` items in binary `capability.rs` + `rules.rs`/`hygiene.rs` D15 inversion), plus 5 W2-B silent-fallback/precision fixes.
      - **Installed-Wheel Wave C Acceptance (`archkeel-4.0.2.dev3176+gcc51abd20-py3-none-macosx_11_0_arm64.whl`):**
        - **Track B2 (DATAMIMIC CE @ `53ada3d2b29c4c2922a05217ab44da3dea409c5a`):** `archkeel init` drafted `8` v6 files (`exclude_test_sources = true`, 6 subpackages); `studio --discovery` served `verification: null`, `verdict.status: null` (`4,681` symbols, `13,469` calls, `6,394` imports); contracted `studio` snapshot -> `init --from-snapshot` wrote `16` proposed grants (`exit 0`, whereas Discovery snapshot cleanly refused `exit 2`); Studio `--target` `/api/v1/overview` and `archkeel-mcp` `overview`/`contract_read` matched on `contract_revision = 868f02b0718fb37400dcdea0dbf4251c8a07a0bafe8a362f8048f2a2dfe440e5`; bounded rules verified `CE-FILE-SIZE` = `PASS`, unmodified `DEP-ERRORS-NO-ENGINE` (`datamimic_ce.errors -> datamimic_ce.engine`) = `UNKNOWN`, unauthorized internal import (`from datamimic_ce.engine.io.exporters.registry import ExporterRegistry`) = `FAIL` (`forbidden dependency` + `REQ` `undeclared component dependency`, despite `1,307` gaps), and dynamic import (`importlib.import_module`) = `UNKNOWN` (`gaps 1307 -> 1308`). **Real-world DATAMIMIC CE findings (routed to Wave 3):** `exclude_test_sources = true` false-excluded production modules `test_result_exporter.py` and `data_mimic_test.py` (`Production import targets excluded test source`), and `tests_ce/conftest.py` (`sys.path`) triggers whole-scope `outside_file_withholds_symbols` (`FIXED-RUNTIME-LOAD = UNKNOWN`).
        - **Track C (Quiet Cold/Warm Performance, idle CPU, real `RUSTUP_HOME`/`CARGO_HOME`):** Init mixed refused `0.123s` (29 areas), `--area native` `1.271s`, `--area src/archkeel` `0.227s`, DATAMIMIC CE `0.548s`; Discovery Shell `1.606s -> 1.265s`, DATAMIMIC CE `5.219s -> 4.526s`; Studio `--target` `0.219s` (`0.213s` URL ready; mutex `--system`/`--config` refused `exit 2`); Validate Shell `0.873s -> 0.868s` (core `0.482s -> 0.478s`), DATAMIMIC CE `2.342s -> 2.164s` (core `1.551s -> 1.426s`), Native single-part `212.636s` cold (`producer 186.417s`, `eval 18.041s`) -> `75.387s` warm (`producer 48.970s`), System `--system` `227.000s` cold (`producer 190.258s`, `eval 27.265s`) / `234.225s` warm `$CARGO_TARGET_DIR` + cold `$XDG_CACHE_HOME/archkeel` (proving `rustc-facts` keeps its build target in `$XDG_CACHE_HOME/archkeel`) -> `86.702s` warm (`producer 50.318s`, `collect 6.329s`, `validate 0.391s`, `join 0.354s`, `eval 26.709s`, `render 0.459s`).
        - **Track D (Installed-Wheel CLI Spot-Transcripts):** `--version` (`0.070s`), `--help` (`0.063s`), `init --help` (`0.063s`), `validate --text` / `--all` (`0.205s` / `0.183s`), invalid root & `[scan] roots = ["missing_dir"]` (`exit 2`, intact `"scan root is not a directory or file: missing_dir"`). Minor Track D note: missing `archkeel.toml` `Fix:` line still mentions `archkeel explore --discovery`.
11. **Empirical Classification of `8,024 -> 8,577` `REQUIRES` Findings (`f32151fb7` -> `cc51abd20`):**
    - **Measured totals:** `8,100` findings (`PASS=6`, `CONDITIONAL_PASS=0`, `UNKNOWN=57`, `FAIL=4`; `437` gaps): **`8,024` `REQUIRES`** across **37** consumer-provider pairs (`0` declared `decl_op`, all `"missing dependency port"`), **`67` `WINDOWS-ACCEPTED`**, **`8` `INTERFACE-BOUNDARY`** (`6` `native-contract`, `1` `native-rust`, `1` `native-python`), and **`1` `NATIVE-NO-MODULE-CYCLES`** (`30` members, `7` path steps — broken in Wave 2 above).
    - **Cause breakdown:** `~99%` arise from missing `provides.*.signature` (`15/17` `native/*` self-contracts lack complete operation signatures: `14` have `0` signatures + `native-model` misses `1/16`) / `grant.uses` (`0/17` declare `uses`) plus re-export vs defining-submodule binding differences after W1-B narrowed `type_bindings`, alongside `4` internal submodule accesses (`native-eval -> native-model: symbols.types.*`, `92` occurrences) and missing constant grants.
    - **Root cause & target:** Deferred to **Wave 3** (`native/*` self-contracts + `native/wire` wait for Wave 3 dogfooding).

### Earlier Candidate Progression (`5721f2518` -> `117b331ad`)

1. **Review baseline (`5721f2518`, register `4392ff5f`):** 8-agent independent architecture review (A1–A8) identified P0 false-PASS soundness defects (`P0-1`/`NEW-5721-01`, `P0-2`, `P0-3`, `REV-TS-REFL`), Batch 2 architectural drift, and Studio/CLI UX gaps.
2. **R0 + R1 milestone (`cc5a0fd1e7c6d3edd81363e3bcafc7dd90a84e3b`, commits `c3f38d808`..`cc5a0fd1e`):**
   - **HOSTED CI (`48289177298`):** **12/12** functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs **PASS**; Self-Check (`PR base checks`): `111` violations, `36` UNKNOWN, `196` gaps, `prepare=714.60s / core=754.04s`.
   - **LOCAL VERIFIED (Diagnostic Installed-Wheel E2E on `cc5a0fd1e`):** Wheel `archkeel-4.0.2.dev3130+gcc5a0fd1e-py3-none-macosx_11_0_arm64.whl` (SHA-256 `812eabd7...`) passed **Discover -> Init -> Design -> Authorize -> Implement -> Verify -> Enforce**; surfaced 4 product bugs (`ChildScan` out-of-part root scan, phantom `archkeel.toml` config path, reversed `CYCLES` summary direction, `contract edit` discoverability + `--system` JSON refusal wrapping) — all 4 closed in R2-B/R3-B (`2a3e18861` / `358b25b2c`).
3. **R2 + R3 + P1/P2 Studio Workflow integration (`69acf84dc8b3ac01c2fe1afefa97a715c49f349c`, combining `ce97edb91`, `19bd7aa73`, `2a3e18861`, `358b25b2c`, `7ace46f72` P1, `790e61064` P2, `8d48d8545`, `69acf84dc` map-edge schema):**
   - **LOCAL VERIFIED — All Native Self-Check Violations Closed:** `REQUIRES=0`, `EXTERNAL-COMPLETE=0`, `NATIVE-NO-MODULE-CYCLES=0` (`0` cycles found), `NATIVE-FILE-SIZE=PASS` (`0` files > 500 lines), `LAYERS=PASS`, Rust `WINDOWS-ACCEPTED` `4 -> 0`, `duplicate-module` gaps `16 -> 0`, `closure_call` `1 -> 0`.
   - **LOCAL VERIFIED — Semantic Differential (`cc5a0fd1e` -> `69acf84dc`):** Total findings `111 -> 106` (`WINDOWS-ACCEPTED` `79 -> 71` Python/TS only; `SHELL-PUBLIC-HAS-A-USER` `31 -> 35`), `collection_gaps` `196 -> 171`, rules `43 -> 44` (`PASS 4 -> 4`, `FAIL 3 -> 2`, `UNKNOWN 36 -> 38`: `NATIVE-NO-MODULE-CYCLES` `FAIL -> UNKNOWN` + new `EXTERNAL-RUSTIX` with `decided_by: "agent"`).
   - **LOCAL VERIFIED — Shared Cargo Target Preparation Speedup:** Cold full-system self-check `~201s` (down from `754s`), warm full-system studio scan `73s` (~10x faster).
   - **LOCAL VERIFIED — Semantic Projection End-to-End (`through` / `granted_operations` / `type_bindings`):** `native-core -> native-facts` = `3 ops / 192 type_bindings`; `shell -> native-core` = `4 ops / 5 type_bindings`; `api -> shell` = `7 ops / 0 type_bindings`.
   - **LOCAL VERIFIED — Installed-Wheel Studio + MCP Acceptance (`9/9 PASS`):** Wheel `archkeel-4.0.2.dev3138+g69acf84dc-py3-none-macosx_11_0_arm64.whl` (SHA-256 `8a36765d64d4b312763caa7f78068776a1375f1959dbd0949f23e0ebef0fca30`) verified: Unified `Explore`+`Design`+`Verification` (`0` rescans on switch), contract identity `acme-billing`, hidden React Flow badge, light-theme canvas, `+ Component`, real `archkeel-mcp` `add_interface`, automatic revision detection in `1.02s` without interaction/scan, pending edit preservation + stale refusal, two-click `Connect` (`1 op`), invalid grant controls (`SM2`/`SM3`), `FAIL -> Refactor -> PASS` on same `contract_revision`.
   - **HOSTED CI (`48308007835` on `69acf84dc`):** `wheel-e2e / Native wheel: macOS arm64` + all 7 native/collector jobs **PASS**; surfaced 3 small CI issues (Windows `repository_tests.rs`/`repository_root.rs`, `VerificationPanel.tsx` single-file `changed:` text, AD-3429 `archkeel-facts-11/13.schema.json` + `test_shipped_skills.py` `contract` parser).
4. **CI & Wheel-Acceptance UX Follow-up (`424400b6c882217077d6b2f1a8a6f24a837bc513`):**
   - Fixed all 3 CI issues from Run `48308007835` plus 2 wheel-acceptance UX fixes (`liveRevision` regex + `Changes` Save button).
5. **Studio Verification Summary Bar + D1 Thin MCP Adapter + W1/W3 (`e317fea7b` -> `944b7c390` -> `410f7dc6a`):**
   - Prominent Verification Summary Bar visible across Explore & Design (`declared_rules_count`, `builtin_checks_count`, `evaluated_rules_count`, `RuleRow.origin`, auto-draining paginated rules).
   - Thin MCP adapter + Contract Writer (`set_type`, `add_rule`, `set_rule`, `remove_rule`, `contract_read`, `rescan` atomic hot-swap + `--system`, bounded `windows` payload `30.9 MB -> 3,463 B`, 24 MCP tools); **Hosted CI Run `48327786762` (`944b7c390`)**: **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASS**.
   - W1 127-rule historical reconciliation completed (see W1 section below); W3 closed Shell `SHELL-PUBLIC-HAS-A-USER` `35 -> 7` (remaining 7 are OD-5 `studio-http` endpoints), `WINDOWS-ACCEPTED` `86 -> 67`, and split `studio/src/application/app.css` into `app.css` + `panels.css` (`<= 500` lines).
   - **W2 regression caught in Hosted CI Run `48370800957` (`410f7dc6a`)**: 66 functional test failures (false-PASS regressions on unread macros / outside-crate routes) caused by overbroad `written_doors_supersede_syntax()` in `native/eval`.
6. **P0 Soundness Recovery & D4 Queryable Architecture Conformance Closure (`d24d4491d` -> `117b331ad`):**
   - `d24d4491d`: Reverted all 8 overbroad `native/eval/src/*.rs` files while preserving the independently valid `rustc-facts` enum type-alias fix (`tools/rustc-facts/src/{written,written_bindings}.rs`). **Hosted CI Run `48376574810` (`d24d4491d`)**: **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASS** (all 66 regressions removed).
   - `8c14786b0` + `c8c9ea280` + `117b331ad`: Closed `CE2`/`CE3` (`DataType::Opaque` + consumer grant -> `UNKNOWN`), closed `CE1` (Rust `lib.rs` crate-root undeclared `pub` items fail `interface_boundary`) and `CE4B` (Python explicit `__all__` fails `interface_boundary`), published canonical `observed_binding` and `contract_declaration` (`null` when absent) in Core `Finding`, unified SQLite finding indexing, and exposed all undecided rules in `unknowns()`.
   - **HOSTED CI (`48390478696` on `117b331ad`)**: **11/11 completed** functional/native/Windows jobs **PASS** (`macOS arm64` cancelled on fast `PR base checks` fail).
   - **LOCAL VERIFIED — Independent D4 Re-Verification on Installed Wheel `117b331ad`** (`archkeel-4.0.2.dev3154+g117b331ad-py3-none-macosx_11_0_arm64.whl`): **ZERO false `PASS`** across all 6 conformance classes in Python & Rust + `CE1`–`CE4B`; **7/7 scans** showed **100% verbatim equality** across all 22 canonical fields. **1 newly uncovered edge case**: Rust inline private `mod internal_inline { pub fn helper_inline() }` in `lib.rs` (`02b_ce1_inline_private_mod`) falsely triggers `BOUNDARY` because `native/model/src/published_items.rs:fields()` checks only `parent.is_none()` without excluding inline-module segments in `qualified_name` (routed to **W2-A**).
7. **D3 Full-System Dogfooding Re-Verification Baseline (`055371bbd` -> `91db66c79`, now integrated into `release/5.0`):**
   - **BEFORE (`055371bbd`) -> AFTER (`91db66c79`)** via installed `117b331ad` wheel (`ARCHKEEL_ALLOW_BUILD=1`, `--system`): total findings **`243 -> 70`** (`-173`, `-71.2%`); `FAIL` rules **`5 -> 2`** (`PASS=3`, `CONDITIONAL_PASS=0`, `FAIL=2`, `UNKNOWN=62`); `REQUIRES` **`80 -> 0`**; `INTERFACE-BOUNDARY` cross-component **`80 -> 0`**, crate-root (`CE1`) **`14 -> 3`** (3 genuine crate-root `pub` leaks remain outside `native-model`/`native-eval`: `native/python/src/lib.rs:69 compressed_reply`, `native/rust/src/lib.rs:73 encoded_reply`, `native/store/src/lib.rs:92 Sealed`); `NATIVE-NEUTRAL-EVAL-NO-PROFILE` **`1 -> 0`**; `NATIVE-NO-MODULE-CYCLES` **`1 -> 0`**; `NATIVE/SHELL/STUDIO-FILE-SIZE` **`PASS` (0)**; `WINDOWS-ACCEPTED` **`67`** (49 generated AJV + 18 Python shell).
   - **Root cause of `STUDIO-LAYER-ORDER` tree-wide `UNKNOWN` blocker diagnosed (routed to W2-A):** All 12 Studio child components declare `layer`, but `studio/src/api/.archkeel.json` declares cross-part `requires: [{ component: "shell" }]`; `native/eval/src/selection.rs:layer_components` expands selected components to `requires` targets, pulling `shell` (`layer: None`) into `STUDIO-LAYER-ORDER` and emitting a tree-wide `Cause::LayerMetadata("STUDIO-LAYER-ORDER")` hold across all 62 `UNKNOWN` rules.

### Verification Ledger (LOCAL VERIFIED vs HOSTED CI vs PENDING OWNER AUTHORIZATION)

| Scope | Status | Verified evidence |
|---|---|---|
| **LOCAL VERIFIED** | **PASS on `d7d4c9848` (Final Wave 3 + `#2531` + `#2532`)** | Prior `0dfb15b78` wheel acceptance (`archkeel-4.0.2.dev3198+g0dfb15b78-py3-none-macosx_11_0_arm64.whl`: `twine check --strict`, `1` `native_wheel`, `10 passed, 1 skipped`, `7 passed, 1 skipped`, DATAMIMIC CE `accept_5_0_wheel.py` exit `0`, `#2531` & `#2532` closed); **`d7d4c9848` verified**: `make studio-ui-generate && make studio-ui-check`, `file_size.py` (`0` > 500 lines), `ruff check`/`format`, `mypy` (`0` issues), `51` review/HTTP-concurrency/Chrome-UX/MCP pytests (`26.41s`), and local `make self-check` (`0` files > 500 lines, `0` cycles, `139` violations). |
| **HOSTED CI** | **12/12 Functional PASS on `d7d4c9848` (`48564953347`)** | Run [`48564953347`](https://github.com/rapiddweller/archkeel/actions/runs/48564953347) (`d7d4c9848`): **12/12** functional, native, Windows type check, and `wheel-e2e / Native wheel: macOS arm64` jobs `success`; `2` skipped; only `PR base checks` (`67` rules: `6 PASS / 2 FAIL / 59 UNKNOWN`, `139` findings = `25` REQUIRES constants + `114` WINDOWS-ACCEPTED, `382` gaps) and `PR gate` fail pending owner grammar/window authorization. |
| **PENDING OWNER AUTHORIZATION** | **BLOCKING RELEASE (`#2458`)** | Formal human Git review required for: **19+ root/restored rules** (`AUTH-01` / `W05`, all `"decided_by": "agent"` entries across `.archkeel.json`, incl. `055371bbd` Batch A/B restorations + `EXTERNAL-RUSTIX` + OD-5 `requires`), **4 merged ADs** (`AD-2190`, `AD-2594`, `AD-2616`, `AD-2617`, `AD-GOVERNANCE-ACCEPTANCE` / `AD-2616-STATUS` / `REG-AD-GOV`, plus `AD-3433`/`AD-3405`), **`PYTHON-WRITER-WINDOWS`** (25 stateful windows), **`TYPESCRIPT-RUNTIME-WRITES`** (49 AJV + runtime windows), **`W10`** (6 written-site rule decisions), and **`W11`** (cold 60s compiler budget). |

---

## PR #2458 141-Finding Complete Reconciliation (`f32151fb7` + `cc51abd20`)

**Audit scope:** Complete forensic reconciliation of all **141** distinct technical and governance findings extracted from GitHub PR `#2458` (`rapiddweller/archkeel`, `release/5.0 -> main`: PR body + issue comments `#7417237816`, `#7441244993`, `#7441249055`, `#7441682632`), verified against `release/5.0` HEAD `cc51abd20` (incorporating `91db66c79`, Wave 1 `f32151fb7`, Wave 2, `#2276`, `#2529`, Track B, Track D, and Shop alignment). *(Non-technical process/index notes `CODEX-RECON`, `CODEX-UNVERIFIED`, `MEASUREMENT-INTEGRITY`, `OWNER-BRIEFING-PROCESS`, `PROFILE-JOIN-DESIGN`, and superseded intermediate note `#7452374265` are excluded from the 141-item defect count.)*

### Summary Counts (141 Findings: Zero Duplicate Tasks)

| Status | Count | Breakdown by Source | Consolidated Disposition |
|---|---:|---|---|
| **Total PR #2458 findings** | **141** | 64 `D` + 15 `R` + 12 `W` + 14 Codex + 9 `PATHS` + 21 `2026-12-08` + 6 Studio/PR-body | Reconciled 100% below |
| **`REMOVED`** | **60** | 23 `D` + 5 `R` + 6 `W` + **14/14 Codex** + 9 `2026-12-08` + 3 Studio | Closed on `release/5.0` (`91db66c79`) |
| **`ADDRESSED_IN_WAVE_1`** | **4** | `D03` (`W1-C`), `D29` & `R02` (`W1-B`), `ST-7975-2` (`W1-A`) *(plus `W1-B` F13 finishes `hygiene.rs` after `D28`/`D31`–`D33`; `W1-C` F15 advances `D13`/`PATHS-10`)* | **DONE** at `f32151fb7` |
| **`ADDRESSED_IN_WAVE_2`** | **6** | `D24` & `R13` (`producer.rs`), `D44` & `D47` & `R10` (`snapshot.rs`), `R06` (`Builder::spawn`) *(plus `D15` audited in `W2-B` -> Wave 3; fallback removals in `5d314b5e7`+`e6cd63459`)* | **DONE** at `cc51abd20` |
| **`PARTIAL`** | **36** | 25 `D` + 5 `R` + 3 `W` + 3 `PATHS` | Mapped to `W2-B`, `W3`, `W4`, `Deferred / Accepted 5.0 Limit` |
| **`OPEN`** | **27** | 10 `D` + 1 `R` + 6 `PATHS` + 8 `2026-12-08` + 2 Studio/PR-body | Mapped to `W2-A`, `W2-B`, `W3`, `Deferred / Accepted 5.0 Limit` |
| **`PENDING_OWNER_AUTH`** | **8** | `D57`, `W05`, `W10`, `W11`, `AD-2616-STATUS`, `AD-GOVERNANCE-ACCEPTANCE`, `PYTHON-WRITER-WINDOWS`, `TYPESCRIPT-RUNTIME-WRITES` | **R5 Governance** (Owner Git Review) |

### Highlighted Newly Surfaced Items (Routed to Wave 2 & Wave 3/4)

- **Wave 2 Soundness & Core/Report (`W2-A`):**
  - **`R13` / `D24` (`ADDRESSED_IN_WAVE_2` at `5d314b5e7`, P1 soundness):** Closed positive completeness evidence in `native/collect/src/producer.rs` (no longer defaults `_ => CollectionState::Complete` without evidence under `AD-2260`).
  - **`D15` (`OPEN`, SoC — audited in `W2-B`, deferred to `W3`):** `native/core/src/rules.rs:12-13` still imports `archkeel_report::{Named, Ruling}` to carry pre-Eval inputs.
  - **`REFERENCE-PACKAGE-UNSCANNED`, `FACADE-PORT-UNIT-STRUCT`, `INHERENT-OWNER-FALSE-FAIL` (`OPEN`, 2026-12-08 limits):** Soundness/precision checks in Eval/Compiler (`orders`/empty node `complete_assignment` `PASS`, unit-struct through facade port `UNKNOWN`, caller reach into 3rd-module operator impl false `FAIL`).
  - *Plus D3/D4 operational catches routed to `W2-A`:* `STUDIO-LAYER-ORDER` `shell` target-expansion fix (`native/eval/src/selection.rs:layer_components`), `02b_ce1_inline_private_mod` (`native/model/src/published_items.rs:fields()`), and closing the remaining `INTERFACE-BOUNDARY` crate-root leaks (`native/python/src/lib.rs:69`, `native/rust/src/lib.rs:73`, `native/store/src/lib.rs:92`).
- **Wave 2 Integrity & Hardening (`W2-B`):**
  - **`R10` / `D44` / `D47` (`ADDRESSED_IN_WAVE_2` at `5d314b5e7`, P1 revision coherence):** Closed `Snapshot::read` digest overwrite in `native/snapshot/src/snapshot.rs` (`snapshot_tests.rs`).
  - **`R06` (`ADDRESSED_IN_WAVE_2` at `5d314b5e7`, P2 reliability/abort):** Replaced infallible `std::thread::spawn` with fallible `std::thread::Builder::spawn` in `native/collect/src/facts_lock.rs` and `native/core/src/main.rs` (`main_tests.rs`).
  - **`D16` / `D23` / `R05` (`PARTIAL`, Store/Collect origin):** `native/store/src/lib.rs:125` `ingest_typed` marks replies `linked` before Collect origin checks; **`D25` (`PARTIAL`)** post-collection digest freshness parity; **`TYPESCRIPT-LONG-CALL-CHAIN` (`OPEN`)** deep dynamic-import proof.
  - **W2-B foreign-crate observations (deferred to `W3`):** `native/eval/src/decide.rs:72`, `native/model/src/door_match.rs:97-120`, `native/model/src/symbols.rs:247-248,403`, `native/rust/src/builder_gap_record.rs:72`, and `native/typescript/src/source_input.rs:194`.
- **Wave 3/4 Cross-Cutting Items (`W3` / `W4` / `Deferred`):**
  - **`REQUIRES` `8,024 -> 0` & `native/wire` (`OPEN`, `W3`):** Close `15/17` `native/*` self-contract `provides.*.signature` / `grant.uses` gaps, re-export vs defining-submodule binding differences, `4` internal submodule accesses (`native-eval -> native-model: symbols.types.*`), missing constant grants, and `native/wire` dogfooding.
  - **Newly added GitHub Issues (`#2276` CLOSED IN CODE @ `1957488e9`, `#2467`, `#2094`, `#2038`):** See 103-issue reconciliation below (`#2276` P1 fixed in `2f17ea5b2`, `55c25c4e4`, `1957488e9`; `#2467`, `#2094`, `#2038` remain open for Wave 3/Deferred).
  - **`RUST-MATRIX-CI` (`OPEN`, `W3`):** `grep ARCHKEEL_ALLOW_BUILD .github/workflows/*` = **0** matches (12 Rust compiler-matrix pytest cases unrun in CI; requires `.github/AGENTS.md` owner approval).
  - **`V6-CONTRACT-ERROR-CONTEXT` (`OPEN`, `W3`):** V6 Contract validation errors still omit `#1324`/`AD-776` file/place/fix context (`native/contract/`).
  - **`D54` & `PATHS-2`–`PATHS-10` (`OPEN`/`PARTIAL`, `W3`):** `src/archkeel/explorer_agent.py:39-131` and `src/archkeel/cli/init_discovery.py:178-278` run direct SQLite `SELECT`s; `src/archkeel/explorer_queries.py:69` uses `Row = dict[str, object]`; `src/archkeel/cli/core_target.py` (498 lines) decodes generic JSON.
  - **`PR-BODY-STUDIO-TYPES` (`OPEN`, `W3`):** `studio/src/model/studio-model.ts:4,60` still hand-writes `StudioItem` and `StudioEdge` instead of generating from schema (overlaps `D58`, `PATHS-7`).
  - **`D22`, `D27`, `D35`, `D37`, `D38`, `D41`, `D42`, `D49` (`OPEN`, `W3` or defer post-5.0):** Historical Rust crate SoC items (`rustc_facts_preparation.rs`, `wire/typed.rs`, `facts/pyrepr.rs`, `snapshot/work.rs:140`, `store/bindings.rs`, `python/claims.rs`, `facts/envelope.rs`, `wire/stream.rs`), aligned with `F5`–`F8`/`F11`–`F16` (`D36`/`D39`).
  - **`ST-7975-3` (`OPEN`, `Deferred / Post-5.0`) & 2026-12-08 limits:** `native/rust/src/calls.rs:382` withholds cross-crate Rust callers (`Err(CROSS_CRATE)`); `UNUSED-MODULE-FLOW-PRECISION` (`orders/api.py:22`) & `R11` (`ids.rs:34` `id_type!`) deferred/documented; **`TYPESCRIPT-CROSS-PART-IMPORTS`:** `#2529` 200k-link walk FIXED in `e60dd837f`+`2167ae6b2` (cross-part TS imports still documented limit).

### A. Original Architecture Boundary Review (`D01`–`D64`, Comments `#7417237816` & `#7441244993`)

| Ref | Finding | Status | Exact Code / SHA Evidence (`f32151fb7` / Wave 1) | Mapped Package |
|---|---|---|---|---|
| `D01` | Explorer report delivery rescans | `REMOVED` | `src/archkeel/cli/core_explorer.py` scans once on launch; report delivery reads stored frame | None (keep scan-spy control) |
| `D02` | Parallel Discovery/Verification exchange paths | `PARTIAL` | `src/archkeel/cli/core_only.py` still exists with separate paths | **W3** (Shell; or accept distinct semantics) |
| `D03` | Raw vs typed frame drift | `ADDRESSED_IN_WAVE_1` | `W1-C` (`2c15b40f0`) deletes `_match_detail` / `frame.details` fallback in `core_explorer_verdict.py`; `core_frame.py` stays typed | **W1-C (`DONE`)** (`F15`) |
| `D04` | Shell frame 1 vs system contract frame 2 | `REMOVED` | `docs/architecture/target/shell-contract.json` & `docs/architecture/architecture-system.json` deleted in v6 cutover (`#2527`) | None |
| `D05` | Model precomputes grant values | `REMOVED` | `native/model/src/direction_types.rs` deleted; Eval sole grant authority | None |
| `D06` | `requires` without `through` admits internal provider symbols | `REMOVED` | P0-D4 closure in `8c14786b0` & `117b331ad` (`native/eval/src/interface.rs`, `test_collector_false_pass_*`); `W1-A` (`3a6b47666`) adds F1/F2/F9 | None |
| `D07` | Fallback interface excludes forbidden imports | `REMOVED` | Independent holds & per-rule evidence scoping in `093680c6e` (AD-3035) | None |
| `D08` | Repeated crossing/publication calculations | `PARTIAL` | `91db66c79` unified `Model` lookups; cost remains unmeasured | **W4** (perf; measure first) |
| `D09` | Conditional second `Graph::derive_for` in Engine | `REMOVED` | Only one `Graph::derive_for` call remains (`native/core/src/engine.rs:337`) | None |
| `D10` | Report repeats deepest owner selection | `REMOVED` | `native/report/src/topology_projection.rs:159-160` delegates to `model.owner(id)`; `91db66c79` exposes `owner_of(&Model, &str)` | None |
| `D11` | Report reconstructs relationships from raw targets | `REMOVED` | `native/report/src/topology_projection.rs:254-263` projects `Model` targets & preserves `Resolution::Unresolved` | None |
| `D12` | Core baseline depends on Report violation rows | `REMOVED` | `native/core/src/baseline_frame.rs` deleted (Drift baseline retired in v6 cutover) | None |
| `D13` | Harness vs Frame separate Violation projections | `PARTIAL` | `native/report/src/sections.rs:44,83` still has harness `violation_rows`; `W1-C` (`2c15b40f0`) removes Shell `frame.details` reliance | **W1-C (`DONE`)** + **W4** (harness cleanup) |
| `D14` | Gap-to-rule links keep only first rule | `REMOVED` | `native/eval/src/run_scope.rs` deleted; per-rule evidence scoping in `093680c6e` | None |
| `D15` | Core imports Report `Named` before Eval | `OPEN` | `native/core/src/rules.rs:12-13` imports `archkeel_report::{Named, Ruling}`; audited in `W2-B` | **W3** (Core/Report boundary) |
| `D16` | Store marks reply `linked` before producer provenance | `PARTIAL` | `native/store/src/lib.rs:125` `ingest_typed` sets `linked` before Collect checks (overlaps `R05`) | **W2-B** (Store/Collect) |
| `D17` | `ByModule` maps External/Builtin to Local | `REMOVED` | `ByModule` removed from `native/model/src/imports.rs` | None |
| `D18` | Overlapping Store & Model indexes | `PARTIAL` | `native/store/src/validate.rs` vs `Model` indexes; distinct purposes, unmeasured | **W4** (perf; measure first) |
| `D19` | Standard-library lookup exact/union/intersection contexts | `PARTIAL` | `native/store/src/standard.rs` still exists; exact normal path protected | **W3** (Store) |
| `D20` | Settings invalidate derived graphs / `dual_run` | `PARTIAL` | `native/core/src/dual_run.rs` still exists; `engine.rs:337` now derives only 1 graph | **W4** (perf; measure first) |
| `D21` | `save_reply` exported from Store | `REMOVED` | `save_reply` completely removed from `native/store/src/` | None |
| `D22` | Rust receipt interpretation lives in Collect | `OPEN` | `native/collect/src/rustc_facts_preparation.rs` still resides in `native/collect` | **W3** (Collect/Rust SoC) |
| `D23` | Split admission vs Collect validation | `PARTIAL` | `native/collect/src/run.rs` + `native/store/src/lib.rs:125` (overlaps `D16`/`R05`) | **W2-B** (Store/Collect) |
| `D24` | Generic collection infers `Complete` from silence | `ADDRESSED_IN_WAVE_2` | `W2-B` (`5d314b5e7`): `native/collect/src/producer.rs` requires positive completeness evidence (`R13`, AD-2260) | **W2-B (`DONE`)** |
| `D25` | Post-collection input digest checks differ by language | `PARTIAL` | Python/Dart reread in Collect vs Rust receipt / TS provider (`provider.cjs:85`) | **W2-B** (Collect freshness parity) |
| `D26` | Request validation at multiple entries | `PARTIAL` | `native/collect/src/run.rs` + `producer.rs` (protective admission) | **W3** (Collect) |
| `D27` | Python collector parses stdlib data also in Store | `OPEN` | `native/python/src/claims.rs` vs `native/store/src/standard.rs` | **W3** (SPOT) |
| `D28` | Hygiene serializes Contract to JSON | `REMOVED` | `native/core/src/hygiene_refs.rs` deleted; `W1-B` (`ec96d64f2` F13) simplifies `native/core/src/hygiene.rs` | None (`W1-B` F13 complete) |
| `D29` | `Usable` duplicates `ContractTree` + root | `ADDRESSED_IN_WAVE_1` | `native/core/src/contract.rs:77-94` owns only projected `root: Contract`; `W1-B` (`ec96d64f2` F2/F4) replaces ad-hoc projection with `node6_grants.rs`/`node6_declarations.rs` | **W1-B (`DONE`)** (`F2`/`F4`) |
| `D30` | Capability / model-needs / file-size planned in several places | `PARTIAL` | `native/core/src/capability.rs` still exists; single-run prep consolidated in `5721f2518` | **W3** (Core) |
| `D31` | Core hygiene reassigns owners & root pairs | `REMOVED` | `native/core/src/hygiene_pairs.rs` deleted; `W1-B` (`ec96d64f2` F13) simplifies `hygiene.rs` | None |
| `D32` | Core interface hygiene duplicates Eval usage | `REMOVED` | `native/core/src/hygiene_interface.rs` deleted | None |
| `D33` | Core hygiene produces policy-like forbidden-pair decisions | `REMOVED` | `native/core/src/hygiene_pairs.rs` deleted; Eval owns hygiene decisions (`91db66c79`) | None |
| `D34` | Stopped-scan frame/exit behavior vs AD-2621/2622 | `PARTIAL` | `b165fa269` aligned timings refusal; full AD-2621/2622 parity unverified | **W3** (Core) |
| `D35` | Wire assembles domain replies | `OPEN` | `native/wire/src/typed.rs` still assembles domain replies | **W3** (`F5`–`F8` FACTS/Wire) |
| `D36` | Typed vs legacy stream observation differences | `PARTIAL` | Facts 15/17 cutover & legacy archive removal still open | **W3** (`F5`–`F8`/`F11`–`F16`) |
| `D37` | Serde-skipped `Facts` fields lost in `SavedReply` | `OPEN` | `native/facts/src/envelope.rs` archive round-trip limit | **W3** (`F5`–`F8` FACTS) |
| `D38` | Wire `Head` holds generic JSON/string values | `OPEN` | `native/wire/src/stream.rs` still uses untyped `Head` fields | **W3** (`F5`–`F8` Wire) |
| `D39` | Codec/archive split across FACTS/Wire/Store | `PARTIAL` | Split remains across `native/facts`, `native/wire`, `native/store` | **W3** (`F5`–`F8` FACTS/Wire) |
| `D40` | `Coverage::of` passes `0` for unparsed count | `REMOVED` | `native/facts/src/envelope_build.rs:146-147` uses `selected_files.len().abs_diff(files_parsed)` (same as `R07`) | None |
| `D41` | Store repeats one-part stable-ID generation | `OPEN` | `native/store/src/bindings.rs` still duplicates one-part ID | **W3** (SPOT) |
| `D42` | `pyrepr.rs` in language-neutral FACTS | `OPEN` | `native/facts/src/pyrepr.rs` still exists in `native/facts` | **W3** (SoC) |
| `D43` | Root & Snapshot overlap in repository access | `PARTIAL` | `native/collect/src/repository.rs:55-125` adds typed `ContractDirectories`; Snapshot separate (overlaps `R03`) | **W3** (Collect/Snapshot) |
| `D44` | `Snapshot::read` replaces digests on re-read | `ADDRESSED_IN_WAVE_2` | `W2-B` (`5d314b5e7`): `native/snapshot/src/snapshot.rs` (`snapshot_tests.rs`) preserves recorded digests (`R10`) | **W2-B (`DONE`)** |
| `D45` | Python rereads parsed inputs with linear digest lookup | `PARTIAL` | `native/python/src/inputs.rs` freshness reread kept; perf unmeasured | **W4** (perf; measure first) |
| `D46` | Path check/open race & platform guarantees | `PARTIAL` | `07d7fe021` anchored Unix contract reads to dir handles; advisory-lock limit documented | **Deferred / Accepted 5.0 Limit** |
| `D47` | File-size measurement not type-bound to snapshot revision | `ADDRESSED_IN_WAVE_2` | `W2-B` (`5d314b5e7`): `Snapshot::read` digest coherence fixed (`snapshot.rs`, overlaps `R10`/`D44`) | **W2-B (`DONE`)** |
| `D48` | Per-thread distinct-input budget != RSS | `PARTIAL` | `native/snapshot/src/work.rs:57-60`; AD-420 documents limit; RSS unmeasured (overlaps `R04`) | **W4** (perf; measure first) |
| `D49` | Rust operator guard in language-neutral Snapshot | `OPEN` | `native/snapshot/src/work.rs:140` still checks `rust_operator_work` | **W3** (SoC) |
| `D50` | Explorer Git fingerprint vs Core collector inventory | `PARTIAL` | Freshness & revision identity unified in `19bd7aa73` & `ce3ef02ef`; full equivalence unproved | **W3** (Shell) |
| `D51` | Verdict queries repeatedly compute fingerprints | `PARTIAL` | Freshness checks preserved (`explorer_verdict.py`); latency unmeasured | **W4** (perf; measure first) |
| `D52` | HTTP/MCP operation sets differ; untyped shared query | `PARTIAL` | Thin MCP workflow & parity in `ce3ef02ef` (`944b7c390`, 24 tools); `Row = dict[str, object]` remains | **W3** (`PATHS-3`/`PATHS-6`) |
| `D53` | `windows` returns unbounded locations/coverage/gaps | `REMOVED` | `ce3ef02ef` filters locations & coverage to returned page and enforces `_ANSWER_BYTES` | None |
| `D54` | `explorer_agent.py` queries SQLite directly | `OPEN` | `src/archkeel/explorer_agent.py:39-131` still executes raw SQLite `SELECT`s | **W3** (Shared Query) |
| `D55` | Source readers differ in path/digest checks | `PARTIAL` | `src/archkeel/explorer_source.py` vs Core `repository.rs` | **W3** (Shell) |
| `D56` | New UUID DB per Explorer launch | `PARTIAL` | `ce3ef02ef` added live MCP session hot-swap; CLI `explore` still creates UUID DB | **W3** (Shell) |
| `D57` | System contract omits HTTP / Studio dependencies | `PENDING_OWNER_AUTH` | `7ace46f72` declared OD-5 cross-process `requires` (`shell -> native-core`, `api -> shell`) with `decided_by: "agent"` | **R5 Governance** (`AUTH-01`) |
| `D58` | Different relation vocabularies / free strings in Studio | `PARTIAL` | Generated `map-page.ts`/`contract-6.ts` added, but `studio/src/model/studio-model.ts` still hand-written | **W3** (`PR-BODY-STUDIO-TYPES`) |
| `D59` | Report JS & Studio SQL duplicate edge aggregation | `REMOVED` | `native/report/assets/explorer/report-scene.js` deleted (offline HTML report removed) | None |
| `D60` | Studio state spread across stores/DOM | `REMOVED` | `studio/src/studio-state.ts` deleted; React Flow Workspace state (`790e61064`) | None |
| `D61` | Shared layout / graph routing overlap | `REMOVED` | `studio/src/explorer-map-layout.ts` deleted; React Flow + ELK (`27f6583b5`) | None (`SIM-03` POST) |
| `D62` | Generic `api<T>` trusts runtime JSON | `PARTIAL` | Generated AJV validators (`map-page-validate.ts`, `contract-validate.ts`) added; full client validation partial | **W3** (Studio) |
| `D63` | Separate browser runtime & Studio build freshness checks | `REMOVED` | `tools/browser_runtime.py` deleted; `tools/studio_ui.py:40-65` checks both schemas & generators | None |
| `D64` | Report layout reads browser DOM/font metrics | `REMOVED` | `native/report/assets/explorer/report-placement.js` deleted | None |

### B. Rust Engineering Audit (`R01`–`R15`, Comment `#7441249055` §3)

| Ref | Finding | Status | Exact Code / SHA Evidence (`f32151fb7` / Wave 1) | Mapped Package |
|---|---|---|---|---|
| `R01` | Ignored compiler registry marker write | `REMOVED` | `tools/rustc-facts/src/main.rs:68`: `std::fs::write(&marker, "").unwrap_or_else(\|e\| out::fail(&marker, e))` | None |
| `R02` | Duplicate Contract ownership (`Usable` + `Model`) | `ADDRESSED_IN_WAVE_1` | `native/core/src/contract.rs:77` drops duplicate tree; `W1-B` (`ec96d64f2` F2/F4) replaces ad-hoc projection | **W1-B (`DONE`)** (`F2`/`F4`) |
| `R03` | Repository error classification & containment | `PARTIAL` | `native/collect/src/repository.rs:55-125` typed `DirectoryReadError` + `07d7fe021` Unix dir-handle reads; advisory-lock limit | **Deferred / Accepted 5.0 Limit** |
| `R04` | Implicit thread budget & global `Mutex` lock scope | `PARTIAL` | `native/snapshot/src/work.rs:57-60` still holds global `Mutex`; unmeasured (overlaps `D48`) | **W4** (perf; measure first) |
| `R05` | Admission (`linked`) vs verified origin | `PARTIAL` | `native/store/src/lib.rs:125` `ingest_typed` (overlaps `D16`/`D23`) | **W2-B** (Store/Collect) |
| `R06` | Hidden panic paths in `std::thread::spawn` | `ADDRESSED_IN_WAVE_2` | `W2-B` (`5d314b5e7`): `native/collect/src/facts_lock.rs` & `native/core/src/main.rs` use `std::thread::Builder::spawn` (`main_tests.rs`) | **W2-B (`DONE`)** |
| `R07` | `Coverage::of` ignores unparsed count | `REMOVED` | `native/facts/src/envelope_build.rs:146-147` checks `selected_files.len().abs_diff(files_parsed)` | None |
| `R08` | Ambiguous build digest framing | `REMOVED` | `native/build-support/src/lib.rs:138-156` uses `archkeel-native-build-tree-v2\0` + per-file `Sha256::digest` | None |
| `R09` | `Makefile` `native-report` hides failed Clippy exit | `REMOVED` | `Makefile:239-244` captures Clippy exit status and exits non-zero on failure | None |
| `R10` | `Snapshot::read` can change digest across reads | `ADDRESSED_IN_WAVE_2` | `W2-B` (`5d314b5e7`): `native/snapshot/src/snapshot.rs` (`snapshot_tests.rs`) locks digest coherence (overlaps `D44`/`D47`) | **W2-B (`DONE`)** |
| `R11` | Typed table IDs lack instance scope | `OPEN` | `native/model/src/ids.rs:34` bare `u32` (risk reduced by `91db66c79` hiding `Table`) | **Deferred / Accepted 5.0 Limit** |
| `R12` | Whole-frame HTML clone & TS source bytes clone | `PARTIAL` | `native/report/src/engine_frame.rs` HTML clone removed; `native/typescript/src/collection.rs:126` `.clone()` remains | **W4** (perf; measure first) |
| `R13` | Window completeness defaults to `Complete` | `ADDRESSED_IN_WAVE_2` | `W2-B` (`5d314b5e7`): `native/collect/src/producer.rs` replaces default `Complete` with positive evidence (overlaps `D24`) | **W2-B (`DONE`)** |
| `R14` | Repeated ownership & receipt lookups | `PARTIAL` | `topology_projection.rs:159` + `91db66c79` `Model` methods close authority duplication; cost unmeasured | **W4** (perf; measure first) |
| `R15` | Collect/Core tests conflate parity with complete coverage | `REMOVED` | All 12 functional + native Rust jobs green in hosted gate `48244462173` (`1e82a991b`, `5973b6170`) | None |

### C. Tracked Work Items (`W01`–`W12`, Comment `#7441249055` §4)

| Ref | Finding | Status | Exact Code / SHA Evidence (`f32151fb7` / Wave 1) | Mapped Package |
|---|---|---|---|---|
| `W01` | Full typed Contract read, serialization & shared Writer | `REMOVED` | `#2499`, `ce3ef02ef` (`writer.rs`, `writer_edit.rs`, `set_type`/`add_rule`/`set_rule`/`remove_rule`) | None |
| `W02` | Discovery-based Init | `REMOVED` | `#2497` + `091908832` (replaced init regex parsers) | None (`PATHS-9` in `W3`) |
| `W03` | Shared authoring & safe repository boundary | `PARTIAL` | Shared Rust Writer + revision checks + `07d7fe021`; advisory-lock threat model documented | **Deferred / Accepted 5.0 Limit** |
| `W04` | New v6 grammar Verification cutover & legacy removal | `REMOVED` | `#2527` cutover merged; `0` `architecture-contract.json` files; `flat_contract`/`node6_bridge`/`directory_usable` deleted | None |
| `W05` | Human authorization (`#9`) | `PENDING_OWNER_AUTH` | `"decided_by": "agent"` entries across `.archkeel.json` files (incl. `055371bbd` Batch A/B restorations + `EXTERNAL-RUSTIX`) | **R5 Governance** (`AUTH-01`) |
| `W06` | React Flow Studio replacement | `PARTIAL` | React Flow Studio live (`790e61064`); `SIM-03` dual `MapDiagram.tsx`/`UmlBoard.tsx` + `StudioItem` hand-written remain | **W3** (`PR-BODY-STUDIO-TYPES`) + **Deferred** (`SIM-03` POST) |
| `W07` | CI: six Clippy diagnostics | `REMOVED` | `make native-check` / hosted native job green (`48244462173`, `657ab4c8e`, `48474017448`) | None |
| `W08` | CI: thirteen native test failures | `REMOVED` | Native Rust tests green (`48244462173`, `48474017448`) | None |
| `W09` | Integrated candidate self-check & hosted gate | `REMOVED` | Hosted gate `48244462173` 12/12 functional jobs green; deterministic self-check runs | None (final `PR gate` in **W4**) |
| `W10` | Rust written-site/coverage & 6 rule decisions | `PENDING_OWNER_AUTH` | Written-site precedence/scoping progressed (`8c14786b0`, `117b331ad`, `3a6b47666` W1-A); pending owner rule decisions | **R5 Governance** |
| `W11` | Cold compiler 60s budget & warm cache | `PENDING_OWNER_AUTH` | Warm cache + shared cargo target (`2a3e18861`, `dcbb60e0c`); cold budget awaits owner decision | **R5 Governance** |
| `W12` | Self-adoption & final architecture acceptance | `PARTIAL` | `055371bbd` + `91db66c79` cut self-check to `70` violations (`3` non-model/eval Rust `INTERFACE-BOUNDARY`, `67` Python/TS); owner auth pending | **W2-A** + **W3** + **W4** + **R5 Governance** |

### D. 2026-12-07 Codex Review Findings (14 Named Items, Comment `#7441249055` L266–279)

| Ref | Finding | Status | Exact Code / SHA Evidence (`f32151fb7`) | Mapped Package |
|---|---|---|---|---|
| `PR-2495-DIRECTORY-COVERAGE` | False PASS from flat-projection directory coverage | `REMOVED` | Flat reader deleted; `Usable.directories` authoritative (`native/core/src/contract.rs:85`) | None |
| `PR-2496-CHILD-CONTRACT-DIGESTS` | Stale child-contract digests omitted from frame | `REMOVED` | `native/core/src/contract.rs:86-88` binds every `node_files` path+digest (`Codex #2496`) | None |
| `PR-2504-GLOB-BINDING` | Glob import can hide local crate binding | `REMOVED` | `native/rust/src/calls.rs:382-398` withholds cross-crate resolution (`Err(CROSS_CRATE)`) | None |
| `PR-2504-SAME-NAMED-CRATE` | Same-named crate masks external dep | `REMOVED` | `native/rust/src/calls.rs:382-400` withholds cross-crate resolution | None |
| `PR-2504-MODULE-MACRO-BINDING` | Module macros hide local crate binding | `REMOVED` | `native/rust/src/calls.rs:387-390,454` withholds macro/cross-crate resolution | None |
| `PR-2491-TYPESCRIPT-DIAGNOSTICS` | TS `parsed.errors` dropped | `REMOVED` | `native/typescript/provider/provider.cjs:79-82` emits `tsconfig_error` gap & `finish(0)` | None |
| `PR-2491-TSCONFIG-IDENTITY` | Compiler identity ignores configured tsconfig | `REMOVED` | `src/archkeel/cli/core_explorer_identity.py:102-113` resolves from `project.tsconfig().parent` | None |
| `PR-2490-ASSOCIATED-TYPE-BOUNDS` | Associated-type bounds dropped in `written_visit.rs` | `REMOVED` | `tools/rustc-facts/src/written_signature.rs:191-206` checks `args.constraints` (`AssocItemConstraintKind::Equality`) or marks unproven | None |
| `PR-2498-STUDIO-GENERATED-MODULES` | Generated Studio modules unowned | `REMOVED` | `tools/studio_ui.py:51-56` places them in owned `studio/src/{model,api,design-interface}/` | None |
| `PR-2502-DECLARED-V6-OWNER` | `declared-v6.ts` unowned | `REMOVED` | Moved to owned `studio/src/design-interface/declared-v6.ts` | None |
| `PR-2502-OMITTABLE-SIGNATURE` | `omittable` dropped from signatures | `REMOVED` | `studio/src/design-interface/declared-v6.ts:49,59` & `studio/src/design-model/contracts.ts:219,233` | None |
| `PR-2502-QUALIFIED-TYPES` | Qualified referenced types dropped | `REMOVED` | `studio/src/design-interface/declared-v6.ts:195-204` resolves `component.Type` across documents | None |
| `PR-2502-SIGNATURE-FORMATTERS` | Two signature formatters can drift | `REMOVED` | `studio/src/design-model/contracts.ts:209` single shared formatter for Whiteboard & Inspector | None |
| `PR-2498-ASSET-FRESHNESS` | Freshness check omits schemas & generators | `REMOVED` | `tools/studio_ui.py:40-47` includes both schemas & both generators in `generator_inputs()` | None |

### E. 2026-12-07 `PATHS-2`–`PATHS-10` (Comment `#7441249055` L280–288)

| Ref | Finding | Status | Exact Code / SHA Evidence (`f32151fb7`) | Mapped Package |
|---|---|---|---|---|
| `PATHS-2` | Contract tree crosses Core as generic JSON -> Python model | `OPEN` | `src/archkeel/cli/core_target.py` (498 lines) still decodes generic JSON | **W3** (Shell/Query typing or classify) |
| `PATHS-3` | Generic `Row = dict[str, object]` leaves query untyped | `OPEN` | `src/archkeel/explorer_queries.py:69` (`Row = dict[str, object]`) | **W3** (Shared Query) |
| `PATHS-4` | SQLite body JSON acts as second domain representation | `OPEN` | `src/archkeel/explorer_store.py` (271 lines) + `core_target.py` | **W3** (Shell/Query typing or classify) |
| `PATHS-5` | Target-to-store projection reconstructs topology | `OPEN` | `src/archkeel/cli/core_target.py` still projects topology into SQLite | **W3** (Shell/Query typing or classify) |
| `PATHS-6` | Query operation dispatch uses strings | `PARTIAL` | Thinned in `ce3ef02ef` (`explorer_mcp.py`, `explorer_queries.py`); string keys remain | **W3** (Shared Query) |
| `PATHS-7` | Studio models repeat protocol vocabulary | `PARTIAL` | Generated `map-page.ts`/`contract-6.ts` added; `studio-model.ts` still hand-written | **W3** (`PR-BODY-STUDIO-TYPES`) |
| `PATHS-8` | Python shell re-decodes & checks Contract data | `OPEN` | `src/archkeel/cli/core_target.py` still validates contract JSON | **W3** (Shell/Query typing or classify) |
| `PATHS-9` | Proposal derivation reads SQLite fact rows directly | `OPEN` | `src/archkeel/cli/init_discovery.py:178-278` runs direct SQLite `SELECT`s | **W3** (Shared Query) |
| `PATHS-10` | Owner & uncertainty semantics flatten at Python edges | `PARTIAL` | Findings/unknowns aligned in `c8c9ea280` + `W1-C` (`2c15b40f0`); `core_target`/`init_discovery` remain untyped | **W1-C (`DONE`)** + **W3** |

### F. 2026-12-08 Evidence Index Technical & Governance Entries (Comment `#7441249055` L290–312)

| Ref | Finding | Status | Exact Code / SHA Evidence (`f32151fb7`) | Mapped Package |
|---|---|---|---|---|
| `DERIVE-ERASED-FIELD` | `#[derive(Debug)]` over `Box<dyn Debug>` misses window | `REMOVED` | `tools/rustc-facts/src/written_handovers.rs:31-97` checks `erased_field` on derived bodies | None |
| `CFG-INVENTORY` | `cfg`/`cfg_attr` inventory hook | `REMOVED` | Single hook implemented (AD-2406 amendment) | None |
| `ALIAS-FORBIDDEN-TYPE` | Type alias of forbidden type | `REMOVED` | Fixed in `978f03648` + `7a88323cf` | None |
| `FLAT-CONTRACT-FILES` | 22 flat `architecture-contract.json` files tracked | `REMOVED` | `git ls-files \| grep architecture-contract.json$` returns **0** files | None |
| `STANDALONE-COLLECTOR-BINARIES` | Standalone collector binary removal | `REMOVED` | Intentional (`0be594a8c`), tested in `native/core/src/check_tests.rs` | None |
| `WORKSPACE-SYMLINK-EXCLUDED-DIR` | Symlink workspace member to excluded dir false PASS | `REMOVED` | Fixed in `617b4e52a`, tested in `tests/test_cli_native_rust_non_member_crate.py:148` | None |
| `EVAL-FACADE-988908DD4` | Facade binding none of owner names | `REMOVED` | Fixed in `988908dd4` with 4 real-core plants | None |
| `PYTHON-RECEIVER-WRITE-RULE` | Python receiver-write rule | `REMOVED` | Decided & implemented (`275d281f2`) | None |
| `RUST-ALIAS-RULE` | Rust alias rule | `REMOVED` | Decided & implemented (`978f03648`) | None |
| `AD-2616-STATUS` | AD-2616 has no status line | `PENDING_OWNER_AUTH` | `docs/architecture/decisions/ad-2616-keep-unbound-rust-callbacks-visible.md:1-6` has no status line | **R5 Governance** (`REG-AD-GOV`) |
| `AD-GOVERNANCE-ACCEPTANCE` | ADs 2190, 2594, 2616, 2617 lack owner acceptance | `PENDING_OWNER_AUTH` | All 4 AD files lack status/acceptance line on `release/5.0` | **R5 Governance** (`REG-AD-GOV`) |
| `PYTHON-WRITER-WINDOWS` | Stateful `python_writer` windows in `src/archkeel` | `PENDING_OWNER_AUTH` | Stateful own-state windows (AD-3433 / KL-3; 18 Python `WINDOWS-ACCEPTED` remain) await individual owner approvals or refactoring | **R5 Governance** (`AD-2260`) |
| `TYPESCRIPT-RUNTIME-WRITES` | `typescript_runtime` property-write windows | `PENDING_OWNER_AUTH` | `WINDOWS-ACCEPTED` TS windows (49 generated AJV + runtime) await owner decision/approval | **R5 Governance** (`AD-2260`) |
| `RUST-MATRIX-CI` | 12 Rust matrix tests unverified in CI (`ARCHKEEL_ALLOW_BUILD=1`) | `OPEN` | `grep ARCHKEEL_ALLOW_BUILD .github/workflows/*` = **0** matches | **W3** (CI; needs `.github/AGENTS.md` owner approval) |
| `V6-CONTRACT-ERROR-CONTEXT` | V6 Contract errors omit file/place/fix context | `OPEN` | No `#1324`/AD-776 error-context formatter in `native/contract/` | **W3** (DX) |
| `UNUSED-MODULE-FLOW-PRECISION` | Local flow of unused module value holds window | `OPEN` | Known precision limit (`orders/api.py:22`) | **Deferred / Accepted 5.0 Limit** |
| `FACADE-PORT-UNIT-STRUCT` | Unit-struct through facade port holds `UNKNOWN` | `OPEN` | Sound `UNKNOWN` (`missing_compiler_binding`), 3 pinned tests | **W2-A** (Compiler / Eval) |
| `REFERENCE-PACKAGE-UNSCANNED` | Empty node reads `PASS` under `complete_assignment` | `OPEN` | Tracked precision/soundness item | **W2-A** (Eval soundness) |
| `INHERENT-OWNER-FALSE-FAIL` | Caller reach into 3rd-module operator impl false `FAIL` | `OPEN` | Pinned safe false `FAIL` (`inherent_owner`) | **W2-A** (Eval precision) |
| `TYPESCRIPT-LONG-CALL-CHAIN` | Long TS call chain dynamic-import visibility proof | `OPEN` | Pending deep dynamic-import proof | **W2-B** (TS proof) |
| `TYPESCRIPT-CROSS-PART-IMPORTS` | Cross-part TS imports hold `UNKNOWN` + `#2529` 200k-link timeout | `OPEN` | Known limit + `#2529` | **W3** (TS) |

### G. Comment #3 (`#7441682632`) Studio Acceptance Run & PR Body Known Limits (6 Items)

| Ref | Finding | Status | Exact Code / SHA Evidence (`f32151fb7` / Wave 1) | Mapped Package |
|---|---|---|---|---|
| `ST-7975-1` | Flat 86-name Inspector list without grouping/search | `REMOVED` | Progressive disclosure & grouped Studio Interface views added (`9332b1543`, `790e61064`) | None |
| `ST-7975-2` | No published fact linking public name to definition | `ADDRESSED_IN_WAVE_1` | `8c14786b0` added `observed_binding`; `W1-A` (`3a6b47666`) publishes Rust symbols/fields & signatures | **W1-A (`DONE`)** (`F1`/`F2`) |
| `ST-7975-3` | Operation callers unavailable for Rust methods/cross-crate | `OPEN` | `native/rust/src/calls.rs:382` withholds cross-crate calls (`Err(CROSS_CRATE)`) | **Deferred / Accepted 5.0 Limit** (Post-5.0 Compiler) |
| `ST-7975-4` | `model` component holds only `lib.rs` & `Cargo.toml` | `REMOVED` | Directory ownership under v6 (`#2527`) assigns `native/model` properly | None |
| `ST-7975-5` | React Flow, v6 authoring, MCP+Studio editing & Diff missing | `REMOVED` | Unified Design workspace, React Flow, v6 Writer & MCP/Studio parity (`790e61064`, `ce3ef02ef`) | None |
| `PR-BODY-STUDIO-TYPES` | `StudioItem` and `StudioEdge` still hand-written | `OPEN` | `studio/src/model/studio-model.ts:4,60` still hand-written | **W3** (Studio) |

*(Historical note: the earlier 53-row summary from `5721f2518` is preserved below as the historical baseline prior to the full 141-finding PR `#2458` audit.)*

### Reconciled Findings Summary (53 Historical Findings + Post-`5721f2518` Closures)

| Status | Count | Finding IDs |
|---|---:|---|
| **`REMOVED`** | **32** | `MIG-01`, `SND-02`, `CI-01`, `CI-02`, `CI-03`, `SM6-01`, `FIX-01`, `FIX-02`, `CDX-2498-P1`, `CDX-2498-P2`, `CDX-2502-P1`, `CDX-2502-P2a`, `CDX-2502-P2b`, `CDX-2502-P2c`, `CDX-2495-P1`, `CDX-2496-P2`, `CDX-2504-P1a`, `CDX-2504-P1b`, `CDX-2504-P1c`, `CDX-2491-P1`, `CDX-2491-P2`, `CDX-2490-P2`, `AD3207-AC1`, `AD3207-AC2`, `AD3207-AC3`, `REG-DERIVE-DYN`, `REG-SYMLINK-EXCL`, **`REV-TS-REFL`**, **`MEA-01`**, **`DX-01`**, **`STD-01`**, **`STD-02`** |
| **`PARTIAL`** | **9** | `ARC-01`, `ARC-02`, `CON-01`, `CON-02`, `SND-01`, `SIM-01`, `SIM-02`, `MEA-02`, `REG-STUDIO-SELF` |
| **`NOT REMOVED`** | **7** | `AUTH-01`, `CI-04`, `SIM-03` (POST), `REV-FRAME-D4`, `REG-AD-GOV`, `REG-DROP-RULES`, `REG-STUDIO-SEL` (POST) |
| **`UNKNOWN`** | **2** | `AD3207-B5`, `AD3207-MANUAL` |
| **`SUPERSEDED`** | **3** | `REV-FRAME-PART-RENDER` (D1), `REG-BUDGETS` (AD-3431), `REG-RELEASE-GATE-LEGACY` (AD-2260/AD-3433) |

### Findings Closed Between `5721f2518` and `424400b6c`

- **P0 Soundness & Live CI Regression (CLOSED — `c3f38d808`, `ec8a644b8`, `82f9019c9`, `7af795a5d`, `cc5a0fd1e`):**
  - `P0-1` / `NEW-5721-01` (root scan part retention + `test_a_tree_without_a_part_is_a_named_refusal_with_exit_2` restored, verified 12/12 PASS in hosted `48289177298`).
  - `P0-2` (conflicting `archkeel.toml` scope overrides refused; `ChildNode` `scan` supported).
  - `P0-3` (written-doors Eval bypass closed; AD-2406 precedence preserved).
  - `REV-TS-REFL` (TypeScript reflective write gaps closed).
- **Batch 2 Drift, Collector/Contract Soundness & Native Self-Check (CLOSED — `7af795a5d`, `dcbb60e0c`, `091908832`, `ce97edb91`, `2a3e18861`, `7ace46f72`):**
  - `NEW-5721-02` / `F-A2-01` (`ThreadCounter` removed from production and prep counters gated).
  - `MEA-01` (`Profile::symbol_facts()` mismatch closed).
  - Collect / Report module cycles closed (`NATIVE-NO-MODULE-CYCLES=0`, `0` cycles found; `FAIL -> UNKNOWN` pending upstream gap closure).
  - `outside_module_tree` and `missing_module_binding` gaps closed; `duplicate-module` gaps `16 -> 0`; `closure_call` `1 -> 0`; Rust `WINDOWS-ACCEPTED` `4 -> 0`; `REQUIRES=0`; `EXTERNAL-COMPLETE=0`; `NATIVE-FILE-SIZE=PASS`; `LAYERS=PASS`.
  - Shared Cargo target preparation speedup landed (`~201s` cold / `73s` warm, down from `754s`); production `prepare` phase breakdown stored (`dcbb60e0c` / `2a3e18861`).
- **Diagnostic E2E Bugs, DX-01 & Studio Unified Workflow (CLOSED — `19bd7aa73`, `2a3e18861`, `358b25b2c`, `790e61064`, `69acf84dc`, `424400b6c`):**
  - `DX-01` (init rollback/lifecycle closed in `19bd7aa73`).
  - All 4 `cc5a0fd1e` diagnostic installed-wheel E2E bugs closed (`ChildScan` out-of-part root scan, phantom `archkeel.toml` config path, reversed `CYCLES` summary direction, `contract edit` discoverability + `--system` JSON refusal wrapping).
  - Studio unified workspace (`Explore` + `Design` + `Verification`), contract identity, progressive disclosure, visual authoring, semantic map-edge projection (`granted_operations` / `type_bindings`), and automatic revision sync (`STD-01`, `STD-02`) verified **9/9 PASS** on installed wheel `69acf84dc` (with `liveRevision` regex + `Changes` Save button polished in `424400b6c`).
  - Run `48308007835` CI issues fixed in `424400b6c` (Windows `repository_tests.rs`/`repository_root.rs`, `VerificationPanel.tsx` single-file `changed:` text, AD-3429 `archkeel-facts-11/13.schema.json` + `test_shipped_skills.py` `contract` parser).

### Consolidated release packages (`#2458 -> main`, updated at `f32151fb7`)

Active 5.0 release condition on `main`: **[AD-2260]** (`0 FAIL`, `0 UNKNOWN`, every window approved, no trusted-base comparison) + non-superseded complete-system-frame integrity checks of **[AD-991]** + passing `PR gate`. Superseded decisions **AD-1980** and **AD-2030** remain superseded.

| # / Package | Finding IDs / Scope | Owner | Status | Gate | Acceptance evidence |
|---|---|---|---|---|---|
| **Cutover gate** | `CI-04`, `AUTH-01`, `AD-3433` | OWNER | **DONE (`8b209adc8`)** | Merged | `#2458` sole active release PR (`AD-3433` doc status update in R5). |
| **Pkg R0 — P0 Soundness & CI Regression Closure** | `P0-1`/`NEW-5721-01`, `P0-2`, `P0-3`, `REV-TS-REFL` | Core / Collect / Eval / TS | **DONE (`cc5a0fd1e`)** | **HOSTED CI PASS** | Hosted `48289177298` **12/12 PASS**; all 4 false-PASS probes closed. |
| **Pkg R1 — Batch 2 Architecture Drift & Production Timings** | `NEW-5721-02..05`, `F-A2-01..03`, shared Cargo target | Collect / Core / Dart / Shell | **DONE (`cc5a0fd1e` + `2a3e18861`)** | **LOCAL VERIFIED / HOSTED `48289177298`** | `ThreadCounter` removed; manifest detection unified; cold `~201s` / warm `73s`. |
| **Pkg R2-Native & P1/P2 Studio Workflow + D4 + D3** | Native Self-Check, `MEA-01`, `DX-01`, `STD-01`, `STD-02`, D4 Conformance (`8c14786b0`..`117b331ad`), D3 Dogfooding (`055371bbd` + `91db66c79`) | Core / Model / Eval / Shell / Studio | **DONE (`91db66c79`)** | **LOCAL VERIFIED + HOSTED CI `48469511975` (11/12 PASS)** | 9/9 Studio+MCP wheel PASS; 7/7 D4 verbatim parity; D3 `243 -> 70` findings, `REQUIRES 80 -> 0`; `48469511975` 3 CLI/core failures fixed in `f32151fb7`. |
| **Wave 1 (`W1-A`, `W1-B`, `W1-C`) — Structural Symbols, Typed Grants/Hygiene & Canonical Finding Order** | `W1-A` (`3a6b47666`: F1, F2-Sig, F3, F9, `ST-7975-2`), `W1-B` (`ec96d64f2`: F2, F4, F13, `D29`, `R02`, `D28`/`D31`–`D33`), `W1-C` (`2c15b40f0`: F15, `D03`, `D13`/`PATHS-10` Shell part), `f32151fb7` (schema & fixture alignment) | Rust / Model / Eval / Contract / Shell | **DONE (`f32151fb7`)** | **LOCAL VERIFIED (`f32151fb7`); HOSTED CI `48474017448` (`10/10` completed PASS, 3 running)** | `cargo fmt`, `clippy`, 1,165 Rust tests + 15 doc-tests, 391 targeted pytest passed (0 failed). Hosted `48474017448`: 10 completed PASS, 3 `in_progress`. |
| **Wave 2 + Closure (`W2-A`..`D`, `#2276`, `#2529`, Track B, Track D, Shop)** | **`W2-A` (`e8d712bb4` + `12532eb13`):** Eval enforcement, Rust enums/constants, **P0-1** (`Use.members` `minItems: 0`), 30-member `native-contract` cycle broken (`0` cycles in `native-contract`), **P0-2**.<br>**`W2-B` (`5d314b5e7`+`e6cd63459`):** `R06`, `R10`/`D44`/`D47`, `R13`/`D24`, `D15` audit, fallback removals.<br>**`W2-D` (`a22e6cee0`+`12532eb13`):** TS structural symbols, `Profile::TypeScript`, `signature_annotation_ts.rs`.<br>**`#2276` (`1957488e9`) & `#2529` (`2167ae6b2`):** Python alias soundness & TS linear 200k parse.<br>**Track B (`4d17a5c45`, `284da383d`):** Python `init` + `setuptools` discovery + `core_init.py` `--out` fix.<br>**Track D (`4ff01603e`):** CLI `--all`/error-word/truncation/target-refusal fixes + 13 transcripts.<br>**Shop (`cc51abd20`) & `W2-C`:** Shop `grant.uses` hold alignment, 41 GH issues closed, quiescent Self-Check (`0 binding_mismatch`, `0` `NATIVE-PUBLIC-HAS-A-USER` findings). | Contract / Eval / Collect / Snapshot / TS / Python / CLI / Register | **INTEGRATED (`cc51abd20`)** | **LOCAL VERIFIED (`cc51abd20`; CI pending)** | Quiescent Self-Check confirmed `0 binding_mismatch` and `0` `native-contract` cycles; remaining Wave 3 items (`REQUIRES` `8,577 -> 0`, `INTERFACE-BOUNDARY` `110`, 2-member `eval::signature_annotation` cycle, 4-part Python `Grant.uses`, API surface cleanup in `wave3_api_abstraction_analysis.md`) tracked below. |
| **Wave 3 — `REQUIRES` `8,577 -> 0`, `F5`–`F8`, `F11`–`F16`, Self-Check Closure, API Blueprint, Shell/Studio Typing & Soundness** | `REQUIRES` `8,577 -> 0` (`15/17` `native/*` self-contracts `provides.*.signature`/`grant.uses`, `native-wire -> native-facts` grant, re-export vs defining-submodule bindings, `node6_declarations` `INTERFACE-BOUNDARY` `110 -> 0`, `2`-member `eval::signature_annotation` cycle), **4-part Python `Grant.uses` member-access** (`Shop`), **Wave 3 API Blueprint (`wave3_api_abstraction_analysis.md`)**: drop `ModelTree`/`RunRows::into_parts()`/`HygieneScope`/`RunScope`, fix `24+20+75+2` `opaque` drift & duplicate `.archkeel.json` entries, `D15` (`core/rules.rs`+`hygiene.rs`) + 5 W2-B foreign-crate fallbacks, `binary` `capability.rs` `pub(crate)`, `F5`–`F8`/`F11`–`F16` (`FACTS 15/17` cutover, `D35`–`D39`), `WINDOWS-ACCEPTED` (`71 -> 0`), `shell` decomposition, `D54`/`PATHS-2..10`/`D02`, `PR-BODY-STUDIO-TYPES`/`D58`/`D62`, `D22`/`D27`/`D41`–`D49`, `V6-CONTRACT-ERROR-CONTEXT`, `RUST-MATRIX-CI`, **`#2467`**, **`#2094`**, **`#2038`** (`#2276` & `#2529` FIXED in `cc51abd20`) | Facts / Wire / Shell / Studio / Rust / Python / CI | **OPEN** | **REL (P1)** | Drives `AD-2260` self-check to `0 FAIL` / `0 UNKNOWN`, implements `wave3_api_abstraction_analysis.md` target interfaces, finishes `F5`–`F16`, types Shell/Studio models, and enables Rust compiler-matrix CI. |
| **Wave 4 — Perf, Harness Cleanup, Final Dogfooding & Wheel Acceptance** | `D08`, `D18`, `D20`, `D45`, `D48`/`R04`, `D51`, `R12`, `R14` (measure first), `D13` (`sections.rs` harness `violation_rows`), `W09` (`PR gate`), `AD3207-B5`, `AD3207-MANUAL` | Integrator / Perf / Studio | **OPEN** | **REL (Final)** | Final dogfooding, `AD3207-B5` `FAILED_AFTER_WRITE` E2E, 10-step `AD-3207` wheel acceptance, green `PR gate` on `#2458 -> main`. |
| **R5 Governance — Owner Git Review & Authorizations** | `AUTH-01` / `W05` (all `"decided_by": "agent"` entries across `.archkeel.json`, incl. Batch A/B restorations, `EXTERNAL-RUSTIX`, `D57` OD-5 `requires`), `AD-GOVERNANCE-ACCEPTANCE` / `AD-2616-STATUS` / `REG-AD-GOV` (`AD-2190`, `AD-2594`, `AD-2616`, `AD-2617`, `AD-3433`/`AD-3405`), `PYTHON-WRITER-WINDOWS`, `TYPESCRIPT-RUNTIME-WRITES`, `W10`, `W11` | OWNER | **PENDING OWNER AUTHORIZATION** | **REL (Final)** | Formal human Git review (`0` `decided_by: "agent"`); individual window/AD approvals; cold compiler budget & written-site rule decisions. |
| **Deferred / Accepted 5.0 Limits** | `SIM-03` (`W06` POST), `D46`/`R03`/`W03` (advisory-lock / path-open threat model), `R11` (`id_type!` instance scope), `ST-7975-3` (cross-crate Rust callers post-5.0), `UNUSED-MODULE-FLOW-PRECISION` (`orders/api.py:22`), `OD-6` complexity budgets & Option A `Endpoint` value objects | Contract / Model / Rust / Studio | **DEFERRED / ACCEPTED LIMIT** | **POST-5.0** | Documented as accepted 5.0 boundaries or deferred post-5.0 roadmap items. |

### Gate history

| Run | Head | Result |
|---|---|---|
| `48050518742` | `757f53b1f` | Failed collectors, reports, CLI/core, PR base checks, and PR gate. |
| `48056392951` | `c8cafa3ae` | Failed collectors, CLI/core, PR base checks, and PR gate; reports passed. |
| `48061303050` | `222a9a35a` | Historical snapshot (superseded). |
| `48101692604` | `2e3debb53` | 7 passed, 5 failed, 1 cancelled (historical). |
| `48237197475` | `444fdfe15` | **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; only `PR base checks` failed (Self-Check FAIL 100 violations / 273 gaps + `docs/rules.md` stale). |
| `48244462173` | `dcf77e3d9` | **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; ONLY `PR base checks` failed on honest `make self-check` (`84` violations, `194` gaps, `37` waiting rules). |
| `48249026612` | `1ed585ae9` | **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; `PR base checks` failed on identical honest `make self-check`. Authorized under `AD-3433` and merged to `release/5.0` (`8b209adc8`). |
| `48257769197` | `e562e4484` | Batch 1 on `release/5.0`: 7 CLI/core failures + stale `docs/rules.md` (fixed in `a5196090e`). |
| `48263874539` | `a5196090e` | Batch 1 + P0 soundness closure on `release/5.0`: **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; only `PR base checks` failed on honest `make self-check`. |
| `48270861426` | `5721f2518` | Batch 2 on `release/5.0` (8-agent review baseline): **11/12 functional/native/Windows/macOS-arm64 wheel jobs PASSED**; `Tests: CLI and core` **FAILED** (1 failure); `PR base checks` **FAILED** on honest `make self-check` (`109` violations, `37` UNKNOWN). |
| `48289177298` | `cc5a0fd1e` | R0 + R1 milestone on `release/5.0`: **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; `PR base checks` failed on honest Self-Check (`111` violations, `36` UNKNOWN, `196` gaps). |
| `48308007835` | `69acf84dc` | R2 + R3 + P1/P2 Studio Workflow on `release/5.0`: `wheel-e2e / Native wheel: macOS arm64` + all 7 native/collector jobs **PASSED**; 3 small CI issues surfaced and fixed in `424400b6c`. |
| `48327786762` | `944b7c390` | Studio Verification Summary Bar + D1 Thin MCP Adapter + W3 Shell/TS progress: **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASSED**. |
| `48370800957` | `410f7dc6a` | W2 regression caught: 66 functional test failures from overbroad `written_doors_supersede_syntax()` in `native/eval` (reverted in `d24d4491d`). |
| `48376574810` | `d24d4491d` | P0 Soundness Recovery: **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASSED** (all 66 regressions removed). |
| `48390478696` | `117b331ad` | D4 Canonical Conformance Closure: **11/11 completed** functional/native/Windows jobs **PASSED** (`macOS arm64` cancelled on fast `PR base checks` fail). |
| `48469511975` | `91db66c79` | Integrated D3 Dogfooding on `release/5.0`: **11/12** functional/native/Windows/macOS-arm64 jobs **PASSED**; `Tests: CLI and core` failed 3 test-alignment cases (fixed in `f32151fb7`); `PR base checks` failed on honest Self-Check (`70` violations); `PR gate` failed. |
| `48474017448` | `f32151fb7` | Integrated Wave 1 + Schema/Fixture alignment (`in_progress` at snapshot time): **10 completed (`success`)** (`Windows native type check`, `Tests: native collector evidence`, `Native: Rust checks and dependency policy`, `Tests: collectors`, `Native: Rust tests with compiler facts`, `Tests: core scans`, `Tests: self-check and CI`, `Tests: native collectors`, `Tests: reports`, `Tests: native impl oracle`); **3 `in_progress`** (`PR base checks`, `wheel-e2e / Native wheel: macOS arm64`, `Tests: CLI and core`); **2 `skipped`**. |

---

## Full Reconciliation of All 103 Open GitHub Issues (`rapiddweller/archkeel`)

**Audit scope:** Complete reconciliation of all **103** open GitHub issues on `rapiddweller/archkeel`, verified against `release/5.0` @ `cc51abd20`.

### Summary Counts (All 103 Open GitHub Issues)

| Category | Count | Disposition |
|---|---:|---|
| **Total open GitHub issues** | **103** | 100% reconciled (**41** closed `2026-12-10`; **62** remain open) |
| **`ALREADY_FIXED_ON_RELEASE_5_0`** | **33** | Fixed in code on `release/5.0` (`f32151fb7`); **Closed `2026-12-10`** (`completed`) |
| **`TRACKED_IN_REGISTER`** | **10** | Explicitly covered in `remaining-work-2026-12-08.md` |
| **`SUPERSEDED_OR_DUPLICATE`** | **8** | Retired/superseded by v6 cutover (`#2527`), AD-2260 (`a18344227`), SCIP removal, or gallery/EE scope removal; **Closed `2026-12-10`** (`not planned`) |
| **`UNTRACKED_OPEN`** | **52** | Still open in code (**4** soundness/verification items `#2276`, `#2467`, `#2094`, `#2038` added to Wave 3/Deferred; **48** Post-5.0 precision/DX/epics/housekeeping) |

### Key Issue Verifications & Newly Tracked Soundness/Verification Items

- **`#2530` (`ALREADY_FIXED_ON_RELEASE_5_0`):** Python scan quadratic writer-site regression fixed on `release/5.0` via `392a0cbb0` (`native/python/src/survey/{mod,statement,targets}.rs` `Witnesses::of` caching; 8,000 sites `10.2 s -> 3.3 s`) + `1e82a991b` (`native/python/src/module.rs:145-153` `256`-byte excerpt bound); `tests/test_cli_python_trojan_horse_name.py:324` passes (`3.29 s` vs `6.8 s` bound). Closed `2026-12-10`.
- **`#2529` (`FIXED_IN_CODE` @ `2167ae6b2`, GH issue status pending):** Eliminated all upward `.parent()` walks in `native/typescript/src/` (`references.rs`, `outside_sites.rs`, `outside_names.rs`) via iterative `TreeCursor` passes + 200k-link default `parse()` linear test (`143 passed`; `test_cli_native_core_scan_large.py` `42 passed in 51.75s` quietly).
- **4 Soundness/Verification Items (`#2276` FIXED_IN_CODE; `#2467`, `#2094`, `#2038` remain open):**
  1. **`#2276` (`FIXED_IN_CODE` @ `1957488e9`, GH issue status pending):** Closed chained/destructured/`__import__`/walrus/lambda/RHS-starred construct aliases (`native/python`: `419 passed`).
  2. **`#2467` (P2 Rust Verification — Owner: Compiler/Rust, Target: Wave 3 / `W10`):** `test_binary_closure_caller_is_a_plain_function_path` is absent; `tools/rustc-facts/src/written_ops.rs:160` & `written.rs:104` still key binary closures by `def_path_hash`.
  3. **`#2094` (P3 Soundness — Owner: Compiler/Python, Target: Wave 3 / Deferred):** `K.value = property(hook)` class-attribute descriptor writes still lack non-dunder dispatch site emission.
  4. **`#2038` (P3 Hardening — Owner: Model, Target: Wave 3 / Deferred):** `TypeReach` workspace `members` in `native/model/src/settings.rs` are checked for shape only and not cross-checked against Cargo metadata.

### Complete 103-Issue Reconciliation Table

| # | Title | Category | Code Evidence / Commit | Register Mapping / Package |
|---:|---|---|---|---|
| `#2530` | Python scan time grows about quadratically with the number of writer sites | `ALREADY_FIXED_ON_RELEASE_5_0` | `392a0cbb0` (`survey/{mod,statement,targets}.rs`) + `1e82a991b` (`module.rs:145-153`); `test_cli_python_trojan_horse_name.py:324` passes | Resolved; Closed 2026-12-10 |
| `#2529` | TypeScript scan does not finish on a 200,000-link call chain with an import in the middle | `FIXED_IN_CODE` (`2167ae6b2`) | Iterative `TreeCursor` passes eliminate all `.parent()` walks in `native/typescript/src/`; `test_cli_native_core_scan_large.py` `42 passed` quietly | Fixed in `cc51abd20` (GH issue closure pending) |
| `#2474` | ArchKeel 5.0 milestone: Studio PR, Studio architecture, minimal contract design | `ALREADY_FIXED_ON_RELEASE_5_0` | Deliverables merged: `#2476` (`6218556fa`), `#2479` (`3c47a1225`), `#2470` (`cf0cd70b3`), `#2527` (`8b209adc8`), Wave 1 (`3a6b47666`) | Release gate in `#2458` / **R5 Governance**; Closed 2026-12-10 |
| `#2469` | Clean up the 129 remote branches with unique commits after the 5.0 release | `UNTRACKED_OPEN` | Post-release branch cleanup (gated "Do not start before the release") | **Post-5.0** housekeeping (non-code) |
| `#2468` | Python forbidden_construct on F-architecture: confirm the promised capability on the final candidate | `ALREADY_FIXED_ON_RELEASE_5_0` | `tests/test_cli_python_any_identity.py:297-335` (`test_a_system_run_decides_the_construct_rules_like_the_shop_alone` on `fixtures/F-architecture`) green in CI | Closed 2026-12-10 |
| `#2467` | Rust: binary closure caller key is not named as a plain function path | `UNTRACKED_OPEN` | `test_binary_closure_caller_is_a_plain_function_path` absent; `tools/rustc-facts/src/written_ops.rs:160`, `written.rs:104` use `def_path_hash` | **Wave 3 / `W10`** (Compiler/Rust) |
| `#2466` | Rust: prove that one build configuration cannot erase the gap of another in every consumer | `ALREADY_FIXED_ON_RELEASE_5_0` | `tests/test_cli_native_rust_closure_doors.py:104-140` (`test_a_window_in_one_feature_configuration_keeps_another_gap`), `native/rust/src/builder/written.rs:40-52` | Closed 2026-12-10 |
| `#2465` | Rust cases after PR6 (macro_call_receipts 6, named_doubt 1, facade 1): verify the 8 false-PASS cases | `ALREADY_FIXED_ON_RELEASE_5_0` | `tests/test_collector_false_pass_rust_macro_call_receipts.py`, `tests/test_cli_native_rust_named_doubt.py` migrated to v6 & passing in CI (`48469511975`) | Closed 2026-12-10 |
| `#2464` | Rust guard cases (debug_formatting, generic_caller, c_void, bin_r…): verify the 23 false-PASS cases one by one under the 5.0 model | `ALREADY_FIXED_ON_RELEASE_5_0` | `b6ea1385b`, `bcc852b81`, `6d2091b61`; `tests/test_collector_false_pass_rust_{debug_formatting,generic_caller,c_void,bin_reach,...}.py` green in CI | Closed 2026-12-10 |
| `#2463` | Hold Rust unused_public when the written inventory is unavailable | `ALREADY_FIXED_ON_RELEASE_5_0` | `native/eval/src/written_coverage.rs:58-70` (via `scope_order.rs:205-212`) holds `Rule::UnusedPublic` `UNKNOWN` when `written_doors` missing/failed | Closed 2026-12-10 |
| `#2462` | Preserve a written Rust door when Cargo names its member through a symlink | `ALREADY_FIXED_ON_RELEASE_5_0` | `native/rust/src/collect.rs:310`; `tests/test_cli_native_rust_non_member_crate.py:148-174` (`crates/zapp -> app` symlink test passes) | Closed 2026-12-10 |
| `#2460` | Match the compiler-bound original name in Rust target_symbol rules | `ALREADY_FIXED_ON_RELEASE_5_0` | `native/eval/src/dependency_match.rs:36-48,73-85,92-97` (`possible_reexport_names`); `tests/test_cli_native_rust_target_symbol.py:165,192` | Closed 2026-12-10 |
| `#2461` | Finish the Rust CLI fixture replay from CI 47021588407 | `ALREADY_FIXED_ON_RELEASE_5_0` | `edca9326d`, `66308714e`, `b4ba44c86`; all 6 Rust CLI test files (`outside_*`, `non_member_crate`, `target_symbol`, `type_reach_indirect.py:123`) green | Closed 2026-12-10 |
| `#2459` | Align Python CLI assertions with the 5.0 door and window model | `ALREADY_FIXED_ON_RELEASE_5_0` | `f749c85da`, `795f93648`, `71243e75e`, `d285d903b`, `2c8306ebb`; all 6 Python test files migrated to v6 & passing in CI | Closed 2026-12-10 |
| `#2442` | Local scans count gitignored build copies of the package | `UNTRACKED_OPEN` | `native_scan.py:108-110` uses `git ls-files`, but `native/snapshot/src/listing.rs` & `native/python/src/outside.rs:57-67` still walk without `.gitignore` | **Post-5.0** local DX |
| `#2433` | Attribute-level cfg (`#[cfg_attr(test, derive(..))]`) creates false production reach | `UNTRACKED_OPEN` | `native/rust/src/attrs.rs:124` keeps `cfg_attr(test, ..)` as production; issue notes 0 measured gain on `main` | **Post-5.0** precision |
| `#2387` | Line counting has two implementations (tools/file_size.py and native/pytext) | `ALREADY_FIXED_ON_RELEASE_5_0` | `tools/file_size.py:1-45` no longer defines `line_count()`; reads `result.get("file_sizes", {})` from Core (`native/pytext/src/lib.rs`) | Closed 2026-12-10 |
| `#2376` | A generated _version.py changes 25 shell verdicts | `ALREADY_FIXED_ON_RELEASE_5_0` | `src/archkeel/_version.py` untracked/not generated (`tests/smoke_test.py:23`, `tests/test_cli_installed_wheel.py:75,86,205`) | Closed 2026-12-10 |
| `#2368` | Full verification red: installed CLI smoke test expects one rule | `ALREADY_FIXED_ON_RELEASE_5_0` | `tests/smoke_test.py:66-70` asserts `FIXED-RUNTIME-LOAD`, `NO-CYCLES`, `WINDOWS-ACCEPTED` | Closed 2026-12-10 |
| `#2349` | Main CI red: Rust facts work-cache test fails | `ALREADY_FIXED_ON_RELEASE_5_0` | `b1b84af99` replaced `work_cache_keeps_only_three_recent_paths` (`native/collect/src/rustc_facts_tests.rs`); Rust compiler tests pass | Closed 2026-12-10 |
| `#2346` | Approve a read-only sys.modules lookup with a literal key as a Python window pattern | `UNTRACKED_OPEN` | `'x' in sys.modules` inert (`hazards_inert_tests.rs:304`), but `sys.modules.get("x")` keeps window (`hazards_modules_get_tests.rs:5`); no `window_patterns` form | **Post-5.0** / CE precision (`PYTHON-WRITER-WINDOWS`) |
| `#2345` | Approve finite no-load Python stdlib boundary reads (find_spec probes and resource anchors) | `UNTRACKED_OPEN` | `Traversable` annotation inert (`hazards_inert_tests.rs:88-96`), but `find_spec` / `resources.files` emit `IMPORT_SYSTEM` (`hazards_tests.rs:306`) | **Post-5.0** / CE precision (`#2087`, `#2231`) |
| `#2335` | Segregate wide interfaces: FACTS, MODEL and CONTRACT | `TRACKED_IN_REGISTER` | Narrowing progressed in `91db66c79`, `ec96d64f2`, Wave 2 cycle break; remaining FACTS/Wire/Core seams in Wave 3 | `D15`, `D35`–`D39`, `F5`–`F8` (**Wave 3**) |
| `#2334` | Split PY-SURVEY by responsibility into components with small public interfaces | `TRACKED_IN_REGISTER` | `native/python/src/survey/` files <= 500 lines; `native/python/.archkeel.json` remains 1 crate component | `Batch A` (`7 NATIVE-PY-*` rules, **R5 Governance**) |
| `#2333` | Interfaces at component boundaries: dispatch through a published interface to implementations wired at one root | `TRACKED_IN_REGISTER` | v6 `provides`/`through` + `signature_conformity` landed (`91db66c79`, `3a6b47666`, `e8d712bb4`); full multi-language dispatch pattern remains | `F5`–`F8` (**Wave 3**) / **Deferred** |
| `#2327` | Structured decision trail on declarations and premises (decided_by, date, refs) | `UNTRACKED_OPEN` | `native/contract/src/` has no `decided_on` / `refs` fields on declarations/premises | **Post-5.0** DX/governance |
| `#2326` | Reviewable contract diff: claim, risk and affected rules per changed declaration | `UNTRACKED_OPEN` | `src/archkeel/cli/core_arguments.py` has no `report --diff BASE_REF` | **Post-5.0** DX |
| `#2325` | One source of truth for a public interface stated at the root and in its mount | `ALREADY_FIXED_ON_RELEASE_5_0` | v6 cutover (`8b209adc8` `#2527`) gives each `.archkeel.json` node a single `public` list with no root-vs-mount copy | Closed 2026-12-10 |
| `#2324` | Contract maintenance tooling: canonical format check and a contract lint (duplicates, id pattern) | `UNTRACKED_OPEN` | No `archkeel fmt` / `lint-contract` in `core_arguments.py` (SM1–SM13 schema checks exist in `node6_schema.rs`) | **Post-5.0** DX |
| `#2323` | Let a mounted contract declare the reaches and premises of its own scope | `UNTRACKED_OPEN` | `native/contract/src/node6_tests.rs:174` (`only_the_root_holds_rules_declarations_and_scan_exclude`) still refuses child `declarations` | **Post-5.0** contract evolution |
| `#2322` | Query the contract as a model over MCP and Studio (rule basis, declaration impact, component windows) | `UNTRACKED_OPEN` | `explorer_mcp.py:263-274` has `contract_read`/`contract_edit`, `rules`, `windows`, etc., but lacks `rule_basis`/`declaration_impact` | **Post-5.0** Studio/MCP |
| `#2311` | Pages red: no successful main run in 6 hours | `SUPERSEDED_OR_DUPLICATE` | GitHub Pages / gallery patrol workflows deleted from `.github/workflows/` (`354a19c7e`) | Closed 2026-12-10 |
| `#2309` | Loader identity fails closed: unresolved receivers keep the loader form; computed writes to a loader module withhold the FAIL | `ALREADY_FIXED_ON_RELEASE_5_0` | `3a1163181`; `tests/test_cli_python_loader_inventory.py:21,49-185` (`setattr(importlib, ...)` & shadowed loaders stay open) | Closed 2026-12-10 |
| `#2307` | Quality criteria as doors and windows in the self-contract (Any, cast, type: ignore, computed getattr, string dispatch) | `UNTRACKED_OPEN` | `.archkeel.json` contains `0` `forbidden_construct` quality rules | **Post-5.0** (M6) |
| `#2303` | Dart: analyzer-resolved element facts | `UNTRACKED_OPEN` | `DART_SURFACE`/`DART_NAMESPACE` removed, but `native/dart/src/` still uses tree-sitter syntax survey without Dart analyzer facts | **Post-5.0** |
| `#2302` | Rust: compiler-backed derive and macro expansion facts | `ALREADY_FIXED_ON_RELEASE_5_0` | `RUST_DERIVE`/`RUST_MACRO` removed; `tools/rustc-facts/` (`3c47a1225` AD-3415) + `derive_identity.rs`/`written_handovers.rs` active | Closed 2026-12-10 (`#1962`/`#2237` track remaining gaps) |
| `#2301` | Amend AD-991 and enforce the two-frame release gate (self + CE) | `SUPERSEDED_OR_DUPLICATE` | Release condition A (trusted-base + 2-frame gate) deleted in `a18344227`; AD-1980/AD-2030 superseded | Closed 2026-12-10 |
| `#2300` | Delete the cameras (one family per PR) | `ALREADY_FIXED_ON_RELEASE_5_0` | `0` matches for all 14 camera families (`PY_IMPORTLIB`..`PY_OUTSIDE`) across `native/`, `src/`, `tests/` | Closed 2026-12-10 |
| `#2299` | Self frame: classify every UNKNOWN cause; explain Rust dispatch per rule with compiler facts | `TRACKED_IN_REGISTER` | Self-check UNKNOWN classification & closure tracked in register | `W12`, `W10`, `W2-A` (`STUDIO-LAYER-ORDER`), **Wave 3** |
| `#2297` | Replace misleading decision defaults at their reader (tracker) | `TRACKED_IN_REGISTER` | `P0-1..3`, `W1-A` F9, `W2-B` `5d314b5e7` (`producer.rs`) closed remaining default `Complete` | `R13`/`D24` (**W2-B `DONE`**) |
| `#2284` | One forbidden_dependency rule whose target selects no module leaves 93 rules of the frame undecided | `ALREADY_FIXED_ON_RELEASE_5_0` | Per-rule scoping (`093680c6e`); `Cause::NoRuleSubjects(rule)` (`native/model/src/causes.rs:215`, `gap_effects_tests.rs:248`) | Closed 2026-12-10 |
| `#2281` | Python lazy route accepts a class binder that a descriptor replaces | `ALREADY_FIXED_ON_RELEASE_5_0` | `native/python/src/survey/uses_scan.rs:23` (`Unproven`); `tests/test_collector_false_pass_python_initialization.py:36-40,60-85` | Closed 2026-12-10 |
| `#2276` | forbidden_construct: a chained assignment target (unused = hidden = hasattr) hides an exported construct callable | `FIXED_IN_CODE` (`1957488e9`) | `2f17ea5b2`, `55c25c4e4`, `1957488e9`: chained/destructured/`__import__`/walrus/lambda/starred aliases tracked (`native/python`: `419 passed`) | Fixed in `cc51abd20` (GH issue closure pending) |
| `#2264` | Browser closure: replace the list of loader sinks with an allow-list of members a loaded script may write | `UNTRACKED_OPEN` | `native/typescript/src/outside_forms.rs:43-51,374-420` still uses sink/reflective checks rather than member-write allow-list | **Post-5.0** precision |
| `#2239` | Confine a user-code execution site instead of holding every rule (every_module) | `ALREADY_FIXED_ON_RELEASE_5_0` | `c291ec3fe`, `258e0a87b`, `6acb34741`: `user_code_outside_product` (`trojan_horse_reach.rs:59-62`, `door_reach.rs:59`, `test_cli_python_user_code_site.py`) | Closed 2026-12-10 |
| `#2237` | Rust: a standard derive (Debug, Clone, PartialEq, ...) of a proc-macro-free crate counts as 'a macro may write a trait impl' | `UNTRACKED_OPEN` | Standard `core`/`std` derives still generate macro-derive gaps without compiler facts | **Post-5.0** precision |
| `#2231` | Distinguish typed metadata and resource references from import-system effects | `UNTRACKED_OPEN` | `Traversable` inert (`hazards_inert_tests.rs:88-96`), but `resources.files("pkg")` & `find_spec("x")` stay `IMPORT_SYSTEM` (`hazards_tests.rs:306`) | **Post-5.0** / CE precision |
| `#2229` | Gallery: a scan of '.' can read the gallery output folder (142 MB locally vs the 64 MB scan limit) | `SUPERSEDED_OR_DUPLICATE` | Gallery tool & workflow deleted in `354a19c7e` | Closed 2026-12-10 |
| `#2192` | calls_unresolved counts standard-library methods on typed receivers, pushing consumers to worse code | `UNTRACKED_OPEN` | Stdlib method resolution on typed receivers not implemented (`calls_unresolved` baseline budget also retired in v6) | **Post-5.0** precision |
| `#2173` | Closed Python facade: detect undeclared published names without a consumer import | `ALREADY_FIXED_ON_RELEASE_5_0` | `CE4B` in `native/eval/src/interface.rs:50-194` (`direct_publications` -> `is_externally_public` checks `__all__` on component root/public modules) | Closed 2026-12-10 |
| `#2172` | Consumer check against a trusted base revision, with bound approval of UNKNOWN results | `UNTRACKED_OPEN` | Consumer-side `--baseline`/base-revision comparison & bound UNKNOWN approvals not in `core_arguments.py` | **Post-5.0** consumer workflow |
| `#2171` | Call policies: required-argument presence (encoding, timezone) and selective global-function access | `UNTRACKED_OPEN` | Required-kwarg & selective module-function call rules not in `native/contract/` or `native/eval/` | **Post-5.0** (`#602` child) |
| `#2146` | Outside loader call with the name by keyword: spec_from_file_location(name='x', location=path) is a false hold | `UNTRACKED_OPEN` | `hazards_names.rs:239` + `outside.rs:181-193` unconditionally mark `spec_from_file_location` `IMPORT_SYSTEM` | **Post-5.0** precision |
| `#2142` | Python precision: loader-site tables keyed on a bare name add 37 of 48 new EE/CE sites | `UNTRACKED_OPEN` | `native/python/src/survey/hazards_comprehension.rs:210-219,332-342` (`module_value`) still keys on bare name/import origins | **Post-5.0** precision |
| `#2133` | rustc facts: record the target (lib or bin) of each module in the driver, instead of a name rule for main.rs modules | `UNTRACKED_OPEN` | Low-priority P2/P3 Rust driver target precision | **Post-5.0** precision |
| `#2106` | escaped class: a name imported from a package that the scan cannot prove callable makes the whole package escape | `UNTRACKED_OPEN` | `native/python/src/survey/uses_visit.rs:71,84` (`escape`) still escalates unproven imported names (e.g. lazy `__init__.py`) | **Post-5.0** / EE precision |
| `#2094` | Python: a write of a property or descriptor to a class attribute gives no dispatch site | `UNTRACKED_OPEN` | `K.value = property(hook)` class-attribute descriptor writes still lack non-dunder dispatch site emission | **P3 Soundness** -> **Wave 3 / Deferred** (Compiler/Python) |
| `#2087` | Python: an outside script that only reads metadata and resources withholds the symbol records of the whole scan (CE: 38 rules) | `UNTRACKED_OPEN` | `c233bae48` reverted `#2072`; `tests/test_cli_python_outside_reads.py:205-210` pins `held=True` for outside `find_spec`/`resources.files` | **Post-5.0** / CE precision |
| `#2071` | Python: an annotation-only dunder target (K.__call__: object) is no write site | `UNTRACKED_OPEN` | STILL OPEN: `hazards_walk.rs:335-341` only skips `AnnAssign` annotation inside functions, visiting target `K.__call__` at module level | **Post-5.0** precision |
| `#2046` | Rust scan: the member list in one environment variable breaks workspaces of about 1,000 members | `ALREADY_FIXED_ON_RELEASE_5_0` | `ARCHKEEL_WORKSPACE_MEMBERS` removed in `0db2927ea` (`0` matches in `native/`) | Closed 2026-12-10 |
| `#2038` | Type-reach fact: members and provenance are checked for shape only, not against an independent source | `UNTRACKED_OPEN` | `native/model/src/settings.rs` still does not cross-check `TypeReach` members against Cargo metadata | **Wave 3 / Deferred** (Model) |
| `#2031` | Studio story drafting: add a Claude Code backend | `UNTRACKED_OPEN` | Studio story drafting (`explorer_app.js`) supports Codex only | **Post-5.0** Studio |
| `#2030` | Rust scan: a dev-only dependency on a non-member crate holds the production edges | `ALREADY_FIXED_ON_RELEASE_5_0` | `hold_foreign_edges` removed (`0db2927ea`); `native/rust/src/declared.rs:57` skips `Kind::Dev` when excluding tests | Closed 2026-12-10 |
| `#2023` | Python: a string in Annotated metadata is read as code | `UNTRACKED_OPEN` | STILL OPEN: `hazards_annotation_forms.rs:10-12` (`literal()`) checks `"Literal"` only, not `"Annotated"` (`hazards_walk.rs:392-397`) | **Post-5.0** precision |
| `#2019` | Python: vars(m) of a module is a site although the project shadows vars | `UNTRACKED_OPEN` | STILL OPEN: `hazards_comprehension.rs:183-189,339` (`dict_view()`) ignores `self.binders.builtin_visible("vars")` | **Post-5.0** precision |
| `#1999` | B2 rustc facts: where does the producer run, and hand-built reach model or rustc mono-item collector? | `ALREADY_FIXED_ON_RELEASE_5_0` | Design decided & shipped via `AD-3415` (`3c47a1225` #2479) and `AD-3426` (`b4ba44c86` #2517) | Closed 2026-12-10 |
| `#1998` | init --preset refuses on ArchKeel, flask and requests: allow a loose-module component and name a working --root | `SUPERSEDED_OR_DUPLICATE` | `--preset`, `--layers`, `--adapters` retired (`tests/test_cli_auto_init.py:246-247`), replaced by `init_discovery.py` (`W02`) | Closed 2026-12-10 |
| `#1994` | Slice 1 of #1993: evidence scan for runtime units and external systems (Dockerfile, compose, client imports) | `UNTRACKED_OPEN` | No deploy/runtime-unit collector in `native/` yet | **Post-5.0** |
| `#1993` | Epic: system evidence, onboarding interview and system view (measure first, then ask the owner) | `UNTRACKED_OPEN` | Parent epic of `#1994` | **Post-5.0** |
| `#1963` | P0: Current main cannot run the DATAMIMIC EE architecture gate; 223 of 479 rules are UNKNOWN | `SUPERSEDED_OR_DUPLICATE` | `ad-991-final-5-0-requires-the-complete-system-frame.md:42`: "DATAMIMIC EE is not a release frame for 5.0" | Closed 2026-12-10 (EE items in `#2106`/`#723`) |
| `#1962` | Rust collector: a derive inside a macro_rules body gives no trait-impl home (facts.ids) | `UNTRACKED_OPEN` | `native/facts/src/ids.rs:13-33` (`macro_rules! text_id`) keeps `#[derive]` inside macro body | **Post-5.0** Rust precision |
| `#1961` | Rust SCIP: ArchKeel writes the manifest and guides the user and the agent to `archkeel scip` (no bundled rust-analyzer) | `SUPERSEDED_OR_DUPLICATE` | SCIP completely retired (`0` matches in `native/` and `src/` under AD-2373; replaced by `rustc-facts`) | Closed 2026-12-10 |
| `#1959` | report/validate write files into the repository when archkeel.toml is missing | `ALREADY_FIXED_ON_RELEASE_5_0` | `validate`/`report` no longer auto-write files (`skills/archkeel/SKILL.md`, `tests/smoke_test.py`) | Closed 2026-12-10 |
| `#1958` | Stories: no template, no CLI trace, MCP extra missing from the wheel | `UNTRACKED_OPEN` | `mcp` extra (`pyproject.toml:36`) & `explorer_mcp.py` shipped; `story` CLI retired (`smoke_test.py:147`), `.archkeel/templates/story.md` creation absent | **Post-5.0** DX |
| `#1957` | Call resolution: CLI and Studio numbers differ; Rust has little call evidence without SCIP | `TRACKED_IN_REGISTER` | `native/rust/src/calls.rs:382` cross-crate withholding & `scan_calls.rs:258` lexical gap | `ST-7975-3` (**Deferred / Accepted 5.0 Limit**) |
| `#1955` | Plugin skills describe the old CLI; explore now starts a server | `ALREADY_FIXED_ON_RELEASE_5_0` | `skills/archkeel/SKILL.md` updated for 5.0 CLI (`validate`, `report`, `WINDOWS-ACCEPTED`) | Closed 2026-12-10 |
| `#1954` | init: mixed repositories (Rust with Python/Node bindings) get one language | `UNTRACKED_OPEN` | `src/archkeel/cli/init_areas.py` detects areas by manifests, not mixed PyO3/N-API source pockets | **Post-5.0** onboarding |
| `#1953` | init: TODO decisions are marked decided_by architect | `ALREADY_FIXED_ON_RELEASE_5_0` | `src/archkeel/cli/init_discovery.py:8,54` (`_OPEN = "TODO"`) omits `decided_by: "architect"` | Closed 2026-12-10 |
| `#1951` | init: duplicate part names stop the draft and leave empty folders | `ALREADY_FIXED_ON_RELEASE_5_0` | `DX-01` (`19bd7aa73`) + `W02` (`091908832`) + `init_areas.py:391` unique slugs & rollback | Closed 2026-12-10 |
| `#1942` | Native Rust collector hits 2 GiB on Ruff | `ALREADY_FIXED_ON_RELEASE_5_0` | Addressed in `702d3d2f5` (`#1943`: `impl_flow` dense `u32`/BitSet + `StringPool` + streaming IPC) | Closed 2026-12-10 |
| `#1919` | P0: Current main cannot assess CE contract hygiene and prior baseline budgets | `SUPERSEDED_OR_DUPLICATE` | `--baseline` budgets retired under AD-2260 (`a18344227`) & v6 cutover (`8b209adc8`); v6 hygiene/signatures landed (`3a6b47666`) | Closed 2026-12-10 |
| `#1762` | J-compass UML row: 35 assessments stay undecided after Dart symbol sites (#1533) | `UNTRACKED_OPEN` | `part`-file completeness (AD-796) + missing Dart type facts (overlaps `#2303`) | **Post-5.0** |
| `#1453` | Implicit state in the Rust core, collectors and CLI shell: ten small typed-model cleanups (merged #1455-#1464) | `TRACKED_IN_REGISTER` | `engine.rs:61` (`Result`) & Dart `builder.rs` fixed; `work.rs:57` global `Mutex` in register; 7 low-risk cleanups remain | `D48`/`R04` (**Wave 4**) |
| `#1395` | Docs: about 620 Rust comments name deleted Python private functions | `UNTRACKED_OPEN` | Comment cleanup across `native/` | **Post-5.0** docs |
| `#1375` | Studio 5.1: a tiered, queryable fact package for LLM analysis and storytelling | `UNTRACKED_OPEN` | Explicitly scoped to Studio `5.1` | **Post-5.0** (5.1) |
| `#1360` | Python collector: module- and class-level bindings named like a stdlib module keep a gap (execution order) | `UNTRACKED_OPEN` | Execution-order local bindings in module/class bodies still emit `import_system_change` | **Post-5.0** precision |
| `#1083` | Give each concept one home in the TypeScript and Rust collectors (structure measurement) | `UNTRACKED_OPEN` | Internal TS/Rust collector SPOT/function-size cleanups | **Post-5.0** |
| `#1073` | Core seams left from the checkpoint of native/: branded run proof, one home for in_scope and pyrepr, contract/policy split, unpinned rules | `TRACKED_IN_REGISTER` | Items 1–4 closed (`ff8173978`, `91db66c79`); `pyrepr.rs` & contract/policy split tracked | `D42` (**Wave 3**), `W1-B` |
| `#1059` | Rust core: violation row to eval or report, ModuleId brand, wording of the violations section (follow-up of #1054) | `TRACKED_IN_REGISTER` | Item 1 closed (`D09`, `engine.rs:337`); `sections.rs` row & `ModuleId` brand tracked (`dual_run_tests.rs:278` wording remains) | `D13` (**Wave 4**), `R11` (**Deferred**) |
| `#1013` | Contract option: a module and its private child modules are one unit for the module-cycle rule (opt-in) | `UNTRACKED_OPEN` | No opt-in unit flag in `native/contract/` or `native/eval/src/cycles.rs` | **Post-5.0** |
| `#1005` | Nightly: extend the compiler delete-module oracle to impl blocks and glob-imported traits, over all native/ modules | `UNTRACKED_OPEN` | Nightly compiler oracle expansion | **Post-5.0** QA |
| `#1002` | One probe per limit: a reached limit gives a named gap and UNKNOWN, never a shorter result | `UNTRACKED_OPEN` | Partial (`16ad1cca9` depth gap, `parse_work_limit`, `MAX_LISTING_ENTRIES`); full cross-crate audit open | **Post-5.0** QA |
| `#880` | P0: Native Rust collectors, a bounded host path and a simple IR | `ALREADY_FIXED_ON_RELEASE_5_0` | Rust core + all 4 native collectors (`python`, `typescript`, `rust`, `dart`) are sole production path on `release/5.0` | Closed 2026-12-10 |
| `#829` | React code in the call graph: arrow functions, callbacks and JSX are invisible (94 % unresolved calls) | `UNTRACKED_OPEN` | Partially advanced on `a22e6cee0` (`symbols_ast.rs` extracts arrow/function vars); callback calls & JSX references remain open | **Post-5.0** TS |
| `#783` | Epic: Studio, checked views and flows with an agent chat in the Explorer | `UNTRACKED_OPEN` | React Flow Studio & Story landed; checked view specs (`#784`–`#788`) & Ask bar remain open | **Post-5.0** Studio |
| `#777` | Cycle findings mark deferred (function-local) import edges | `UNTRACKED_OPEN` | `0` matches for `deferred` in `native/eval/src/cycles.rs` | **Post-5.0** DX |
| `#723` | 5.0: declare the possible targets of a non-literal dynamic import | `UNTRACKED_OPEN` | Level 1 adjacent local literal (`f0623545f`) & `loads` (`d67c6a8b5`/`44bc70858`) landed; constant-bound Level 2 claim (`app.main:CONST`) unimplemented | **Post-5.0** precision |
| `#720` | Import effects: bind fresh-process module-load evidence to contract claims | `UNTRACKED_OPEN` | `import_effect` runtime probes not implemented | **Post-5.0** (`#602` child) |
| `#719` | Repository scope: native path, embedded-code and config policies for retired project gates | `UNTRACKED_OPEN` | Path / Markdown-block / YAML-TOML policies not implemented | **Post-5.0** (`#602` child) |
| `#679` | Generate a human-readable architecture guide from the contract | `ALREADY_FIXED_ON_RELEASE_5_0` | `f944d862a` (`archkeel report --format markdown`), documented in `skills/archkeel/SKILL.md` | Closed 2026-12-10 |
| `#667` | Performance study for 5.0: where time goes, and whether a Rust kernel pays | `SUPERSEDED_OR_DUPLICATE` | Rust kernel decision settled & shipped (`#880`); remaining perf items in **Wave 4** (`D08`, `D18`, `D20`, `D45`, `D48`, `D51`, `R12`, `R14`), `W11`, `#2529` | Closed 2026-12-10 |
| `#619` | Rule kinds of the 4.0.1 engine that the core does not port yet: checks to redo at the port | `UNTRACKED_OPEN` | 5 PR `#644` guarded-effects follow-ups remain open | **Post-5.0** (`#602` child) |
| `#602` | Retire project-local drift and SPOT evaluators through the native contract | `UNTRACKED_OPEN` | Parent roadmap epic (`#719`, `#720`, `#2171`, `#619`) | **Post-5.0** |

---

## Historical 127-Rule Reconciliation (93 Native, 28 Shell, 6 Studio -> 42 Current)

**Audit scope:** 100% evidence-backed forensic reconciliation of all **127** pre-cutover architecture rules against the **42** active rules in `.archkeel.json` at `origin/release/5.0` (`944b7c390`). Closes the accounting gap under `REG-DROP-RULES` and cross-links `AUTH-01` (20 root rules currently `decided_by: "agent"`, including new `EXTERNAL-RUSTIX`).

### Authoritative Historical Baseline & Rule-Drop Timeline

- **Pre-cutover 127-rule baseline:** `origin/main` at **`f98007a620a58df2fcba10aabdbb2be65130c408`** (`schema_version: 3.26.0`):
  - `native/architecture-contract.json`: **93 rules**, 80 components
  - `docs/architecture/target/shell-contract.json`: **28 rules**, 26 components
  - `studio/architecture-contract.json`: **6 rules**, 8 components
  - *(Footnote: `docs/architecture/target/browser-contract.json` held 1 legacy rule `BROWSER-COMPLETE-REQUIRES` over 5 legacy HTML-report components, retired with the legacy HTML renderer under AD-3237; outside the 93+28+6 = 127 baseline.)*
- **Two-stage reduction (`127 -> 53 -> 42`):**
  1. **`20203d4e5` / merged `d9e05a794` (`127 -> 53`, AD-2350, 2026-12-01):** Removed **74** `forbidden_dependency` rules (62 Native + 12 Shell) as duplicates of `complete_requires` — **valid at the time only because Native had 80 sub-components and Shell had 26 sub-components**, proved by `test_a_forbidden_survey_import_fails_complete_requires` (`native/python/src/module.rs -> survey`).
  2. **`77f892a4a` (owner decision 2026-12-01):** Deleted `native/python/src/symbols/` (legitimately retiring 5 `NATIVE-PY-*-SYMBOLS` rules). **`1375ea8ba` (2026-12-02):** Deleted `native/model-barrier/` (retiring the `barrier` layer).
  3. **`2d3782aee` + `ea1bca38a` + `b087bf396` (`53 -> 41`, 2026-12-08; pre-deletion snapshot `ea1bca38a~1` = `cd26ab4558d1b0603d68057917ac19213474729e`):** Migrated flat self-contracts into the v6 `.archkeel.json` tree, collapsing Native from 75 sub-components to 17 crate nodes and Shell from 25 sub-components to **1 flat `shell` node**, silently invalidating the AD-2350 equivalence assumption for **7 surviving `NATIVE-PY-*` rules** and **12 `SHELL-NO-*` rules**, dropping **4 Studio rules** (`STUDIO-ASSIGNMENT-COMPLETE`, `STUDIO-LAYER-ORDER`, `STUDIO-INTERFACE-BOUNDARY`, `STUDIO-FILE-SIZE`), dropping `INTERFACE-BOUNDARY` system-wide (AD-608), dropping `SHELL-LAYER-ORDER`, and widening 11 `NATIVE-EXTERNAL-*` rules (`decided_by: "agent"`). Commit `7ace46f72` later added 1 brand-new rule (`EXTERNAL-RUSTIX`, `decided_by: "agent"`), bringing current `.archkeel.json` (`944b7c390`) to **42 rules** (`22 architect` + `20 agent`).

### Exact Reconciliation Summary (127 Historical -> 42 Current)

| Part | Historical (`f98007a62`) | Preserved (exact ID) | Replaced (equivalent / stronger) | Retired with owner decision | Missing or weakened (restore / review) |
|---|---:|---:|---:|---:|---:|
| **Native** | **93** | 9 | 59 *(incl. 50 AD-2350 crate pairs + 7 `AUTH-01` external rules)* | 5 *(`77f892a4a`)* | **20** *(7 `NATIVE-PY-*`, 1 `INTERFACE-BOUNDARY`, 1 `LAYER-ORDER`, 2 crate-widened external, 9 submod->crate external)* |
| **Shell** | **28** | 11 *(incl. `SHELL-PUBLIC-HAS-A-USER`)* | 1 *(`SHELL-NO-MODULE-CYCLES` -> `NATIVE-NO-MODULE-CYCLES`)* | 0 | **16** *(12 `SHELL-NO-*`, `SHELL-LAYER-ORDER`, `SHELL-INTERFACE-BOUNDARY`, `SHELL-REQUIRES-COMPLETE` [26->1], `SHELL-NO-COMPONENT-CYCLES` [26->1])* |
| **Studio** | **6** | 0 | 2 *(`REQUIRES`, `CYCLES`)* | 0 | **4** *(`STUDIO-ASSIGNMENT-COMPLETE`, `STUDIO-LAYER-ORDER`, `STUDIO-INTERFACE-BOUNDARY`, `STUDIO-FILE-SIZE`)* |
| **TOTAL** | **127** | **20** | **62** | **5** | **40** |

**Bidirectional accounting of the 42 current rules in `.archkeel.json` (`944b7c390`):** `20` Preserved (9 Native + 11 Shell) + `2` system-wide consolidated (`REQUIRES`, `CYCLES`) + `1` `LAYERS` (weakened `NATIVE-LAYER-ORDER`, `agent`) + `1` `EXTERNAL-COMPLETE` (`agent`) + `6` equivalent/stronger `EXTERNAL-*` (`CC`, `FLATE2`, `UNICODE-IDENT`, `TREE-SITTER-LANGUAGE`, `SERDE-JSON`, `SHA2`; `agent`) + `11` weakened `EXTERNAL-*` (2 crate-widened + 9 submod->crate; `agent`) + `1` brand-new (`EXTERNAL-RUSTIX`, `7ace46f72`, `agent`) = **42 rules** (`22 decided_by: "architect"`, `20 decided_by: "agent"`).

### Owner-Flagged Gap Highlights (Verified Live State on `944b7c390`)

1. **Studio (4 of 6 historical rules missing):** `STUDIO-ASSIGNMENT-COMPLETE` (`source: "studio"`), `STUDIO-LAYER-ORDER` (all 12 `studio/src/*/.archkeel.json` nodes still declare `layer` and **0 violations** exist today), `STUDIO-INTERFACE-BOUNDARY`, and `STUDIO-FILE-SIZE` were all dropped. **Live regression already escaped:** `studio/src/application/app.css` is **631 lines** (> 500 lines).
2. **Shell (16 of 28 missing/weakened + `SHELL-PUBLIC-HAS-A-USER` collapse side effect):** Collapsing 26 shell components into 1 flat `src/archkeel/.archkeel.json` hollowed out intra-shell `REQUIRES` and `CYCLES`, dropped `SHELL-LAYER-ORDER` and `SHELL-INTERFACE-BOUNDARY`, left all **12 `SHELL-NO-*` internal dependency restrictions** completely unenforced (all 13 target modules still exist in `src/archkeel/cli/`, with **0 live import violations** today), and caused `SHELL-PUBLIC-HAS-A-USER` to fail on 35 intra-shell public symbols because sibling shell modules are no longer in separate components. All 7 `SHELL-ONLY-*` external rules, `SHELL-EXTERNAL-COMPLETE`, `SHELL-ASSIGNMENT-COMPLETE`, and `SHELL-FILE-SIZE` are preserved (with `SHELL-ONLY-BINDING-READS-CONFIGURATION` stronger after SCIP removal under AD-2373); `SHELL-NO-MODULE-CYCLES` is covered system-wide by `NATIVE-NO-MODULE-CYCLES`.
3. **Native (20 of 93 missing/weakened):**
   - **7 surviving `NATIVE-PY-*` internal rules** lost when AD-2350 removed them and v6 later collapsed `native/python` from 6 sub-components to 1 crate (`0` live import violations in `native/python/src/` today; `test_a_forbidden_survey_import_fails_complete_requires` was deleted in `7a29f9d21`).
   - **`NATIVE-INTERFACE-BOUNDARY`** missing (AD-608 crate-root `pub use` publication check is unique to `interface_boundary` in `native/eval/src/interface.rs:24-29` and is NOT covered by `REQUIRES`).
   - **`NATIVE-LAYER-ORDER` -> `LAYERS`** weakened by collapsing `collector-entry` into `collector` + `decided_by: "agent"` (Owner Decision Table #2).
   - **2 crate-widened external rules (`EXTERNAL-SCHEMARS` +2 crates, `EXTERNAL-SERDE` +3 crates + `rust` widened from SCIP-only)** and **9 submodule-to-crate widened external rules** (notably `EXTERNAL-TOML`, `EXTERNAL-RUFF-PYTHON-PARSER`, `EXTERNAL-TREE-SITTER-TYPESCRIPT`, `EXTERNAL-SAPHYR`), all `decided_by: "agent"` (`AUTH-01`).
   - **50 crate-to-crate `NATIVE-NO-*` rules** (AD-2350) are verified 100% covered by `REQUIRES` (**0/50** have a grant in current `native/*/.archkeel.json`; `CompleteRequires` defaults to `include_type_checking: true`).

### Recommended v6 Restoration Plan (Exact MCP `contract_edit` Declarations)

Every payload below validates against `archkeel-contract-6` (`native/contract/src/{rules,dependency,structure,writer_edit}.rs`), cites only verified existing `provenance` paths on `944b7c390`, and sets `"decided_by": "agent"` (to be promoted to `"architect"` only via formal human Git review under AD-1810 / `AUTH-01`). Invoke via MCP `contract_edit(expected_revision=..., edit={"op": "add_rule", "rule": <object>})` (or `"op": "set_rule"` for existing rules).

#### Batch A — Immediate Zero-Violation Restorations via MCP `add_rule` (21 rules: 2 Studio + 7 Native-Python + 12 Shell)

All 21 rules below have **0 live violations** on `944b7c390` and can be restored immediately:

```json
[
  {
    "id": "STUDIO-ASSIGNMENT-COMPLETE",
    "kind": "complete_assignment",
    "source": "studio",
    "rationale": "Each Studio module belongs to one component.",
    "provenance": [
      "studio/architecture.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "STUDIO-LAYER-ORDER",
    "kind": "layer_order",
    "components": [
      "api",
      "application",
      "design-inspector",
      "design-interface",
      "design-model",
      "inspector",
      "model",
      "story",
      "studio-shell",
      "uml",
      "whiteboard",
      "workspace"
    ],
    "layers": [
      "foundation",
      "presentation",
      "startup"
    ],
    "rationale": "Startup can use presentation and foundation components. No component can require a higher layer.",
    "provenance": [
      "studio/architecture.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "NATIVE-PY-UNPARSE-NO-SURVEY",
    "kind": "forbidden_dependency",
    "source": "native.archkeel_python_collector.unparse",
    "target": "native.archkeel_python_collector.survey",
    "include_type_checking": true,
    "rationale": "Expression text is below the survey (AD-389).",
    "provenance": [
      "docs/architecture/native.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "NATIVE-PY-MODULE-NO-SURVEY",
    "kind": "forbidden_dependency",
    "source": "native.archkeel_python_collector.module",
    "target": "native.archkeel_python_collector.survey",
    "include_type_checking": true,
    "rationale": "Shared module data is below the survey (AD-389).",
    "provenance": [
      "docs/architecture/native.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "NATIVE-PY-MODULE-NO-UNPARSE",
    "kind": "forbidden_dependency",
    "source": "native.archkeel_python_collector.module",
    "target": "native.archkeel_python_collector.unparse",
    "include_type_checking": true,
    "rationale": "Shared module data does not write expression text (AD-389).",
    "provenance": [
      "docs/architecture/native.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "NATIVE-PY-TREE-NO-SURVEY",
    "kind": "forbidden_dependency",
    "source": "native.archkeel_python_collector.pyast",
    "target": "native.archkeel_python_collector.survey",
    "include_type_checking": true,
    "rationale": "The tree view is below the survey (AD-389).",
    "provenance": [
      "docs/architecture/native.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "NATIVE-PY-TREE-NO-UNPARSE",
    "kind": "forbidden_dependency",
    "source": "native.archkeel_python_collector.pyast",
    "target": "native.archkeel_python_collector.unparse",
    "include_type_checking": true,
    "rationale": "The tree view does not write expression text (AD-389).",
    "provenance": [
      "docs/architecture/native.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "NATIVE-PY-PARSE-NO-SURVEY",
    "kind": "forbidden_dependency",
    "source": "native.archkeel_python_collector.parse",
    "target": "native.archkeel_python_collector.survey",
    "include_type_checking": true,
    "rationale": "The parse is below the survey (AD-389).",
    "provenance": [
      "docs/architecture/native.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "NATIVE-PY-PARSE-NO-UNPARSE",
    "kind": "forbidden_dependency",
    "source": "native.archkeel_python_collector.parse",
    "target": "native.archkeel_python_collector.unparse",
    "include_type_checking": true,
    "rationale": "The parse does not write expression text (AD-389).",
    "provenance": [
      "docs/architecture/native.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-FRAME-TO-COMMANDS",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_frame",
    "target": "archkeel.cli.core_only",
    "include_type_checking": true,
    "rationale": "The frame reader does not know the command that calls it.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-DISPLAY-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_evidence",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "A display decoder cannot reach the verdict reader.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-TOPOLOGY-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_topology",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The topology decoder cannot supply a verdict or a scope proof.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-BINDING-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_binding",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The binding part reads no rules.",
    "provenance": [
      "docs/architecture/decisions/ad-438-the-default-scan-reads-and-binds-every-inside-contract.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-OUTPUT-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_output",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The output part writes bytes and reads no verdict.",
    "provenance": [
      "docs/architecture/decisions/ad-440-report-files-present-the-same-core-ruling.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-LOCATE-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_binary",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The locate part finds a binary and reads no frame.",
    "provenance": [
      "docs/architecture/decisions/ad-422-core-only-validation-renders-the-scan-frame.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-JSON-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_json",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The foundation knows no frame field.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-SKILL-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.skill",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The skill installer reads no frame.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-INIT-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.init_draft",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The draft reads no frame.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-INIT-AREAS-TO-FRAME",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.init_areas",
    "target": "archkeel.cli.core_frame",
    "include_type_checking": true,
    "rationale": "The draft reads no frame.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-LAUNCH-TO-COMMANDS",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.native_scan",
    "target": "archkeel.cli.core_only",
    "include_type_checking": true,
    "rationale": "The launch part does not know the command that calls it.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "SHELL-NO-UP-TO-ENTRY",
    "kind": "forbidden_dependency",
    "source": "archkeel.cli.core_only",
    "target": "archkeel.cli.__main__",
    "include_type_checking": true,
    "rationale": "Nothing imports upward into the entry point.",
    "provenance": [
      "docs/architecture/shell.md"
    ],
    "decided_by": "agent"
  }
]
```

#### Batch B — Immediate Restoration Surfacing Live Debt via MCP `add_rule` (2 rules restoring 4 historical rules)

- `STUDIO-FILE-SIZE` immediately catches `studio/src/application/app.css` (631 lines > 500; split at a responsibility seam per AD-4 before/with activation).
- `INTERFACE-BOUNDARY` (`kind: "interface_boundary"` has no `source`/`components` filter in v6, so ONE root rule restores `NATIVE-INTERFACE-BOUNDARY`, `SHELL-INTERFACE-BOUNDARY`, and `STUDIO-INTERFACE-BOUNDARY` together, reinstating AD-608 re-export publication checks; clean any newly surfaced unlisted `pub use`/re-exports).

```json
[
  {
    "id": "STUDIO-FILE-SIZE",
    "kind": "file_size",
    "source": {
      "include": [
        "studio/src/**/*.py",
        "studio/src/**/*.cjs",
        "studio/src/**/*.mjs",
        "studio/src/**/*.js",
        "studio/src/**/*.ts",
        "studio/src/**/*.tsx",
        "studio/src/**/*.css"
      ]
    },
    "max_lines": 500,
    "rationale": "A long source file can hold more than one responsibility. Split it at a responsibility boundary.",
    "provenance": [
      "docs/architecture/decisions/ad-1870-file-size-is-a-contract-rule.md"
    ],
    "decided_by": "agent"
  },
  {
    "id": "INTERFACE-BOUNDARY",
    "kind": "interface_boundary",
    "include_type_checking": true,
    "rationale": "Cross-component imports and crate-root/module re-exports use only the declared public interface of each component (AD-428, AD-608; restores NATIVE-INTERFACE-BOUNDARY, SHELL-INTERFACE-BOUNDARY, and STUDIO-INTERFACE-BOUNDARY).",
    "provenance": [
      "docs/architecture/decisions/ad-608-a-crate-root-is-the-one-public-path-of-each-name-it-publishes.md",
      "docs/architecture/decisions/ad-604-the-rust-collector-states-the-item-and-route-of-each-import.md",
      "docs/architecture/native.md",
      "docs/architecture/shell.md",
      "studio/architecture.md"
    ],
    "decided_by": "agent"
  }
]
```

#### Batch C — Shell Structural Decomposition + Layer Restoration (3 Shell rules)

Decompose flat `src/archkeel/.archkeel.json` (`shell`) into bounded sub-component nodes (`add_component`, `set_layer`, `add_interface`, `add_grant`) — which simultaneously restores intra-shell `REQUIRES` (`SHELL-REQUIRES-COMPLETE`), intra-shell `CYCLES` (`SHELL-NO-COMPONENT-CYCLES`), and resolves the 35 `SHELL-PUBLIC-HAS-A-USER` intra-shell findings — then add `SHELL-LAYER-ORDER` via MCP `add_rule`:

```json
{
  "id": "SHELL-LAYER-ORDER",
  "kind": "layer_order",
  "components": [
    "<decomposed shell sub-component IDs>"
  ],
  "layers": [
    "foundation",
    "decoding",
    "frame",
    "process",
    "present",
    "commands",
    "entry"
  ],
  "rationale": "The declared requirements of the shell sub-components point from entry down to foundation and never up.",
  "provenance": [
    "docs/architecture/shell.md"
  ],
  "decided_by": "agent"
}
```

#### Batch D — Owner Tightening / `AUTH-01` Review via MCP `set_rule` (12 Native rules)

- **`LAYERS` (`NATIVE-LAYER-ORDER`):** Owner decides whether consolidating `collector-entry` into `collector` is permanently accepted (`decided_by: "architect"`) or whether collector entrypoints return as sub-components.
- **2 crate-widened external rules (`EXTERNAL-SCHEMARS`, `EXTERNAL-SERDE`):** Owner either narrows via MCP `set_rule` back toward the `origin/main` crate set (removing unauthorized `native.archkeel_contract`/`native.archkeel_eval` on `schemars`, or `native.archkeel_collect`/`native.archkeel_eval`/`native.archkeel_typescript_collector` on `serde` after refactoring) or explicitly authorizes each added crate in Git review (`AUTH-01`).
- **9 submodule-to-crate external rules:** Owner either restores submodule `allowed_sources` via MCP `set_rule` (highest-value confinements: `EXTERNAL-TOML` -> `["native.archkeel_collect.config", "native.archkeel_collect.entry_points", "native.archkeel_python_collector.requirement"]`; `EXTERNAL-RUFF-PYTHON-PARSER` -> `["native.archkeel_python_collector.parse"]`; `EXTERNAL-TREE-SITTER-TYPESCRIPT` -> `["native.archkeel_typescript_collector.syntax"]`; `EXTERNAL-SAPHYR` -> `["native.archkeel_dart_collector.import_survey.pubspec_keys", "native.archkeel_dart_collector.import_survey.workspace"]`) or explicitly authorizes crate-level scope for all 9 under `AUTH-01` (alongside the 7 equivalent/stronger `EXTERNAL-*` / `EXTERNAL-COMPLETE` rules and `EXTERNAL-RUSTIX`).

### Complete 127-Rule Forensic Ledger (`f98007a62` -> `944b7c390`)

| # | Historical Rule ID | Part | Kind | Status | Current Rule / Replacement | Evidence, Scope Check & Control / Restoration Action |
|---:|---|---|---|---|---|---|
| 1 | `STUDIO-ASSIGNMENT-COMPLETE` | Studio | `complete_assignment` | **Missing (restore)** | — (none; `NATIVE-` and `SHELL-ASSIGNMENT-COMPLETE` exclude `source: "studio"`) | Dropped at `ea1bca38a`; `dropped-self-contract-rules.md` falsely claimed root coverage. Restore via MCP `add_rule` (`source: "studio"`; 0 current unassigned Studio modules). |
| 2 | `STUDIO-COMPLETE-REQUIRES` | Studio | `complete_requires` | **Replaced (stronger)** | `REQUIRES` (`decided_by: architect`) | System-wide `complete_requires` evaluates all 12 Studio child nodes (up from 8) with default `include_type_checking: true` (`structure.rs:57`) and AD-3026 provider-door enforcement. Control: `scan_parts_mixed_tests.rs::default_deny_*` + AD-3026 private TS module FAIL/PASS controls. |
| 3 | `STUDIO-NO-COMPONENT-CYCLES` | Studio | `no_component_cycles` | **Replaced (stronger)** | `CYCLES` + `NATIVE-NO-MODULE-CYCLES` (`decided_by: architect`) | System-wide `CYCLES` (`components: None`, `cycles.rs:28-42`) covers all 12 Studio components (up from 8) and `NATIVE-NO-MODULE-CYCLES` adds module-level cycle checks across Studio. Control: `cycle_receipt_tests.rs`. |
| 4 | `STUDIO-LAYER-ORDER` | Studio | `layer_order` | **Missing (restore)** | — (`LAYERS` restricts `components` to 17 Native crates only) | Dropped at `ea1bca38a` even though all 12 `studio/src/*/.archkeel.json` nodes still declare `layer` (`foundation` / `presentation` / `startup`) and 12/12 satisfy the order today. Restore via MCP `add_rule` (0 current violations). |
| 5 | `STUDIO-INTERFACE-BOUNDARY` | Studio | `interface_boundary` | **Missing (restore)** | — (no `interface_boundary` rule in `.archkeel.json`) | Dropped at `ea1bca38a`. `REQUIRES` covers cross-component crossings under AD-3026, but only `interface_boundary` enforces AD-608 unlisted re-export publications (`interface.rs:24-29`). Restore via single root `INTERFACE-BOUNDARY` (`include_type_checking: true`). |
| 6 | `STUDIO-FILE-SIZE` | Studio | `file_size` | **Missing (restore)** | — (neither `NATIVE-` nor `SHELL-FILE-SIZE` includes `studio/src/**`) | Dropped at `ea1bca38a`. **Live regression escaped:** `studio/src/application/app.css` is currently 631 lines (>500). Split at a responsibility seam (AD-4) and restore `STUDIO-FILE-SIZE` via MCP `add_rule`. |
| 7 | `SHELL-ASSIGNMENT-COMPLETE` | Shell | `complete_assignment` | **Preserved** | `SHELL-ASSIGNMENT-COMPLETE` (`decided_by: architect`) | Byte-for-byte identical (`source: "archkeel"`). |
| 8 | `SHELL-REQUIRES-COMPLETE` | Shell | `complete_requires` | **Weakened (restore scope)** | `REQUIRES` (`decided_by: architect`) — cross-part only | Root `REQUIRES` exists, but collapsing 26 shell components (`shell-contract.json`) into 1 flat `src/archkeel/.archkeel.json` (`2d3782aee`/`ea1bca38a`) eliminated ALL intra-shell component dependency enforcement. Restore by splitting `shell` into bounded sub-component nodes. |
| 9 | `SHELL-NO-COMPONENT-CYCLES` | Shell | `no_component_cycles` | **Weakened (restore scope)** | `CYCLES` (`decided_by: architect`) — cross-part only | Root `CYCLES` exists, and `NATIVE-NO-MODULE-CYCLES` guards intra-shell module cycles, but module acyclicity does not prevent intra-shell component cycles (`A.m1->B.m1`, `B.m2->A.m2`) while `shell` is 1 flat node. Regains full enforcement automatically once `shell` is split. |
| 10 | `SHELL-NO-MODULE-CYCLES` | Shell | `no_component_cycles` | **Replaced (stronger)** | `NATIVE-NO-MODULE-CYCLES` (`decided_by: architect`) | Deduplicated in `b087bf396`: `NATIVE-NO-MODULE-CYCLES` omits `components`, so `cycles.rs:62-68` checks module cycles across Native + Shell + Studio (ID is `NATIVE-`-prefixed; consider renaming to `NO-MODULE-CYCLES` in a governance cleanup). Control: `cycle_receipt_tests.rs`. |
| 11 | `SHELL-INTERFACE-BOUNDARY` | Shell | `interface_boundary` | **Missing (restore)** | — (no `interface_boundary` rule in `.archkeel.json`) | Dropped at `2d3782aee`/`ea1bca38a` with 26 shell components; logged `OPEN` in `dropped-self-contract-rules.md`. Restore via single root `INTERFACE-BOUNDARY` (`include_type_checking: true`) + explicit `provides` on decomposed shell sub-components. |
| 12 | `SHELL-LAYER-ORDER` | Shell | `layer_order` | **Missing (restore)** | — (`LAYERS` covers Native crates only) | Dropped at `2d3782aee`/`ea1bca38a` when 26 layered shell components (`foundation` < `decoding` < `frame` < `process` < `present` < `commands` < `entry`) were collapsed into 1 flat `shell` node. Restore after decomposing `shell` into layered sub-component nodes. |
| 13 | `SHELL-EXTERNAL-COMPLETE` | Shell | `complete_external_scope` | **Preserved** | `SHELL-EXTERNAL-COMPLETE` (`decided_by: architect`) | Byte-for-byte identical (`source: "archkeel"`). |
| 14 | `SHELL-ONLY-LAUNCH-STARTS-A-PROCESS` | Shell | `external_dependency_scope` | **Preserved** | `SHELL-ONLY-LAUNCH-STARTS-A-PROCESS` (`decided_by: architect`) | Byte-for-byte identical (`subprocess` -> `native_scan`, `story_model`). |
| 15 | `SHELL-ONLY-COMMANDS-PARSE-ARGUMENTS` | Shell | `external_dependency_scope` | **Preserved** | `SHELL-ONLY-COMMANDS-PARSE-ARGUMENTS` (`decided_by: architect`) | Byte-for-byte identical (`argparse` -> `core_arguments`, `explorer_mcp`). |
| 16 | `SHELL-ONLY-BINDING-READS-CONFIGURATION` | Shell | `external_dependency_scope` | **Preserved (stronger)** | `SHELL-ONLY-BINDING-READS-CONFIGURATION` (`decided_by: architect`) | Narrowed `allowed_sources` by removing retired `archkeel.cli.core_explorer_scip` under AD-2373 (`46a4c4565`); `tomllib` restricted to `core_binding`, `init_binding`. |
| 17 | `SHELL-ONLY-OUTPUT-MAKES-FILES` | Shell | `external_dependency_scope` | **Preserved** | `SHELL-ONLY-OUTPUT-MAKES-FILES` (`decided_by: architect`) | Byte-for-byte identical (`secrets` -> `core_output`). |
| 18 | `SHELL-ONLY-LOCATE-READS-THE-INSTALL` | Shell | `external_dependency_scope` | **Preserved** | `SHELL-ONLY-LOCATE-READS-THE-INSTALL` (`decided_by: architect`) | Byte-for-byte identical (`sysconfig` -> `core_binary`). |
| 19 | `SHELL-ONLY-COMMANDS-REPORT-ERRORS` | Shell | `external_dependency_scope` | **Preserved** | `SHELL-ONLY-COMMANDS-REPORT-ERRORS` (`decided_by: architect`) | Byte-for-byte identical (`traceback` -> `core_only`). |
| 20 | `SHELL-PUBLIC-HAS-A-USER` | Shell | `unused_public` | **Preserved (strictness shift)** | `SHELL-PUBLIC-HAS-A-USER` (`decided_by: architect`) | Same rule ID, `source: "archkeel"`, and 3 `external_users` (consumer text updated after `release_compare.py` retirement under AD-2260). **Interaction:** collapsing 26 shell components into 1 `shell` node made intra-shell imports no longer count as external component users, driving the 35 current FAILs until `shell` is split. |
| 21 | `SHELL-ONLY-EXPLORER-MCP-USES-FASTMCP` | Shell | `external_dependency_scope` | **Preserved** | `SHELL-ONLY-EXPLORER-MCP-USES-FASTMCP` (`decided_by: architect`) | Byte-for-byte identical (`fastmcp`, `exact_sources: ["archkeel.explorer_mcp"]`). |
| 22 | `SHELL-FILE-SIZE` | Shell | `file_size` | **Preserved** | `SHELL-FILE-SIZE` (`decided_by: architect`) | Byte-for-byte identical (`max_lines: 500`, `src/`, `tools/`, `tests/`, `fixtures/`). |
| 23 | `SHELL-NO-FRAME-TO-COMMANDS` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_frame` -> `archkeel.cli.core_only` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 24 | `SHELL-NO-DISPLAY-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_evidence` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 25 | `SHELL-NO-TOPOLOGY-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_topology` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 26 | `SHELL-NO-BINDING-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_binding` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 27 | `SHELL-NO-OUTPUT-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_output` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 28 | `SHELL-NO-LOCATE-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_binary` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 29 | `SHELL-NO-JSON-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_json` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 30 | `SHELL-NO-SKILL-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.skill` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 31 | `SHELL-NO-INIT-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.init_draft` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 32 | `SHELL-NO-INIT-AREAS-TO-FRAME` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.init_areas` -> `archkeel.cli.core_frame` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 33 | `SHELL-NO-LAUNCH-TO-COMMANDS` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.native_scan` -> `archkeel.cli.core_only` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 34 | `SHELL-NO-UP-TO-ENTRY` | Shell | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + 26->1 shell collapse) | `archkeel.cli.core_only` -> `archkeel.cli.__main__` (`include_type_checking: true`). Removed in `20203d4e5` (AD-2350) only because 26 shell components + `SHELL-REQUIRES-COMPLETE` enforced it; when `ea1bca38a` collapsed shell to 1 node, this prohibition vanished while both modules still exist (0 live violations). Restore immediately via MCP `add_rule` (or re-split shell into components). |
| 35 | `NATIVE-LAYER-ORDER` | Native | `layer_order` | **Weakened (owner review)** | `LAYERS` (`decided_by: agent`, 9 layers) | Original had 11 layers (`decided_by: architect`). `barrier` legitimately removed with `native/model-barrier` (`1375ea8ba`), but `collector-entry` was merged into `collector` at `ea1bca38a` without an AD and `decided_by` downgraded to `agent` (`AUTH-01`; Owner Decision Table #2: stays proposal until justified). |
| 36 | `NATIVE-INTERFACE-BOUNDARY` | Native | `interface_boundary` | **Missing (restore)** | — (no `interface_boundary` rule in `.archkeel.json`) | Omitted at `ea1bca38a` (Owner Decision Table #5). `REQUIRES` enforces cross-crate `provides` under AD-3026, but ONLY `interface_boundary` enforces AD-608 unlisted crate-root `pub use` publications (`interface.rs:24-29`) and `through_impl: true` same-crate routes (`interface_written.rs:34-36`). Restore via root `INTERFACE-BOUNDARY`. |
| 37 | `NATIVE-ASSIGNMENT-COMPLETE` | Native | `complete_assignment` | **Preserved** | `NATIVE-ASSIGNMENT-COMPLETE` (`decided_by: architect`) | Byte-for-byte identical (`source: "native"`). |
| 38 | `NATIVE-REQUIRES-COMPLETE` | Native | `complete_requires` | **Replaced (stronger)** | `REQUIRES` (`decided_by: architect`) | System-wide `complete_requires` (`include_type_checking: true` default, `structure.rs:57`) with AD-3026 provider-door + written compiler sites (`requires_written.rs`). Controls: `scan_parts_mixed_tests.rs::default_deny_*`, `written_doors_soundness_tests.rs`. |
| 39 | `NATIVE-NO-COMPONENT-CYCLES` | Native | `no_component_cycles` | **Replaced (equivalent)** | `CYCLES` (`decided_by: architect`) | System-wide `no_component_cycles` covering all 17 Native crates (`cycles.rs:28-42`). Control: `cycle_receipt_tests.rs`. |
| 40 | `NATIVE-NO-MODULE-CYCLES` | Native | `no_component_cycles` | **Preserved (broader)** | `NATIVE-NO-MODULE-CYCLES` (`decided_by: architect`) | Byte-for-byte identical (`level: "module"`, `components: None`); now also checks Shell and Studio modules. |
| 41 | `NATIVE-EXTERNAL-COMPLETE` | Native | `complete_external_scope` | **Replaced (equiv; `AUTH-01`)** | `EXTERNAL-COMPLETE` (`decided_by: agent`) | Identical scope (`source: "native"`), renamed ID. **Governance gap (`AUTH-01`):** `decided_by` downgraded `architect -> agent`; requires human Git review. Control: `external_tests.rs`. |
| 42 | `NATIVE-EXTERNAL-CC` | Native | `external_dependency_scope` | **Replaced (equiv; `AUTH-01`)** | `EXTERNAL-CC` (`decided_by: agent`) | Identical scope (`cc` -> `["native.archkeel_dart_grammar"]`). Pending `AUTH-01` owner re-authorization. Control: `external_tests.rs`. |
| 43 | `NATIVE-EXTERNAL-FLATE2` | Native | `external_dependency_scope` | **Replaced (equiv; `AUTH-01`)** | `EXTERNAL-FLATE2` (`decided_by: agent`) | Identical scope (`flate2` -> `["native.archkeel_store", "native.archkeel_wire"]`). Pending `AUTH-01`. Control: `external_tests.rs`. |
| 44 | `NATIVE-EXTERNAL-UNICODE-IDENT` | Native | `external_dependency_scope` | **Replaced (equiv; `AUTH-01`)** | `EXTERNAL-UNICODE-IDENT` (`decided_by: agent`) | Identical scope (`unicode_ident` -> `["native.archkeel_contract"]`). Pending `AUTH-01`. Control: `external_tests.rs`. |
| 45 | `NATIVE-EXTERNAL-TREE-SITTER-LANGUAGE` | Native | `external_dependency_scope` | **Replaced (equiv; `AUTH-01`)** | `EXTERNAL-TREE-SITTER-LANGUAGE` (`decided_by: agent`) | Equivalent prefix scope (`native.archkeel_dart_grammar` already covered `.cargo_toml`, `external.rs:56`). Pending `AUTH-01`. Control: `external_tests.rs`. |
| 46 | `NATIVE-EXTERNAL-SERDE-JSON` | Native | `external_dependency_scope` | **Replaced (stronger; `AUTH-01`)** | `EXTERNAL-SERDE-JSON` (`decided_by: agent`) | Narrowed from 12 crates to 11 (removed `native.archkeel_model`). Pending `AUTH-01` owner re-authorization. Control: `external_tests.rs`. |
| 47 | `NATIVE-EXTERNAL-SHA2` | Native | `external_dependency_scope` | **Replaced (stronger; `AUTH-01`)** | `EXTERNAL-SHA2` (`decided_by: agent`) | Narrowed from 8 crates (11 entries) to 3 whole crates (`build_support`, `contract`, `facts`; removed `python`, `report`, `rust`, `snapshot`, `store`). Pending `AUTH-01`. Control: `external_tests.rs`. |
| 48 | `NATIVE-EXTERNAL-SCHEMARS` | Native | `external_dependency_scope` | **Weakened (crate-widened)** | `EXTERNAL-SCHEMARS` (`decided_by: agent`) | **Widened 4 -> 6 crates** without owner authorization: added `native.archkeel_contract` and `native.archkeel_eval` (`28c2b0bb6`). Requires owner review/narrowing via MCP `set_rule` or explicit `AUTH-01` approval. |
| 49 | `NATIVE-EXTERNAL-SERDE` | Native | `external_dependency_scope` | **Weakened (crate-widened)** | `EXTERNAL-SERDE` (`decided_by: agent`) | **Widened 8 whole + 1 SCIP-only -> 12 whole crates** without owner authorization: added `native.archkeel_collect`, `native.archkeel_eval`, `native.archkeel_typescript_collector` and widened `native.archkeel_rust_collector` from 4 SCIP submodules to whole crate (`28c2b0bb6`). Requires owner review/narrowing via MCP `set_rule` or `AUTH-01` approval. |
| 50 | `NATIVE-EXTERNAL-TREE-SITTER` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-TREE-SITTER` (`decided_by: agent`) | Same 2 owning crates (`dart`, `typescript`), widened from 75 explicit submodule entries to 2 whole-crate prefixes + `decided_by: agent`. Owner narrows via `set_rule` or approves crate scope (`AUTH-01`). |
| 51 | `NATIVE-EXTERNAL-TREE-SITTER-TYPESCRIPT` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-TREE-SITTER-TYPESCRIPT` (`decided_by: agent`) | Same crate (`typescript`), widened from 2 submodules (`.syntax`, `.cargo_toml`) to whole crate + `decided_by: agent`. High-value confinement candidate for `set_rule`. |
| 52 | `NATIVE-EXTERNAL-SYN` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-SYN` (`decided_by: agent`) | Same crate (`rust`), widened from 10 submodules to whole crate + `decided_by: agent`. |
| 53 | `NATIVE-EXTERNAL-RUFF-PYTHON-PARSER` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-RUFF-PYTHON-PARSER` (`decided_by: agent`) | Same crate (`python`), widened from 4 submodules (`.parse`, `.parse.expressioncheck`, `.parse.limits`, `.cargo_toml`) to whole crate + `decided_by: agent`. High-value confinement candidate for `set_rule`. |
| 54 | `NATIVE-EXTERNAL-RUFF-PYTHON-AST` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-RUFF-PYTHON-AST` (`decided_by: agent`) | Same crate (`python`), widened from 72 submodules to whole crate + `decided_by: agent`. |
| 55 | `NATIVE-EXTERNAL-TOML` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-TOML` (`decided_by: agent`) | Same 2 crates (`collect`, `python`), widened from 5 submodules (`collect.{config,entry_points,cargo_toml}`, `python.{requirement,cargo_toml}`) to whole crates + `decided_by: agent`. High-value confinement candidate for `set_rule`. |
| 56 | `NATIVE-EXTERNAL-PROC-MACRO2` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-PROC-MACRO2` (`decided_by: agent`) | Same crate (`rust`), widened from 9 submodules to whole crate + `decided_by: agent`. |
| 57 | `NATIVE-EXTERNAL-RUFF-TEXT-SIZE` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-RUFF-TEXT-SIZE` (`decided_by: agent`) | Same crate (`python`), widened from 33 submodules to whole crate + `decided_by: agent`. |
| 58 | `NATIVE-EXTERNAL-SAPHYR` | Native | `external_dependency_scope` | **Weakened (submod->crate)** | `EXTERNAL-SAPHYR` (`decided_by: agent`) | Same crate (`dart`), widened from 3 submodules (`.import_survey.{pubspec_keys,workspace}`, `.cargo_toml`) to whole crate + `decided_by: agent`. High-value confinement candidate for `set_rule`. |
| 59 | `NATIVE-NEUTRAL-STORE-NO-PROFILE` | Native | `forbidden_dependency` | **Preserved** | `NATIVE-NEUTRAL-STORE-NO-PROFILE` (`decided_by: architect`) | Byte-for-byte identical (Cut A, AD-668, AD-924). |
| 60 | `NATIVE-NEUTRAL-MODEL-NO-PROFILE` | Native | `forbidden_dependency` | **Preserved** | `NATIVE-NEUTRAL-MODEL-NO-PROFILE` (`decided_by: architect`) | Byte-for-byte identical (Cut A, AD-668, AD-924). |
| 61 | `NATIVE-NEUTRAL-EVAL-NO-PROFILE` | Native | `forbidden_dependency` | **Preserved** | `NATIVE-NEUTRAL-EVAL-NO-PROFILE` (`decided_by: architect`) | Byte-for-byte identical (Cut A, AD-668, AD-924). |
| 62 | `NATIVE-NEUTRAL-REPORT-NO-PROFILE` | Native | `forbidden_dependency` | **Preserved** | `NATIVE-NEUTRAL-REPORT-NO-PROFILE` (`decided_by: architect`) | Byte-for-byte identical (Cut A, AD-668, AD-924). |
| 63 | `NATIVE-NEUTRAL-CORE-NO-PROFILE` | Native | `forbidden_dependency` | **Preserved** | `NATIVE-NEUTRAL-CORE-NO-PROFILE` (`decided_by: architect`) | Byte-for-byte identical (Cut A, AD-668, AD-924). |
| 64 | `NATIVE-PUBLIC-HAS-A-USER` | Native | `unused_public` | **Preserved** | `NATIVE-PUBLIC-HAS-A-USER` (`decided_by: architect`) | Byte-for-byte identical (`source: "native"`, `item_kinds: [function, constant, static_constant]`). |
| 65 | `NATIVE-FILE-SIZE` | Native | `file_size` | **Preserved** | `NATIVE-FILE-SIZE` (`decided_by: architect`) | `max_lines: 500`. Dropped dead globs `crates/**/*.rs` and `native/report/assets/**/*` because both directories no longer exist (legacy HTML report assets retired under AD-3237); zero live Native files excluded. |
| 66 | `NATIVE-PY-SYMBOLS-NO-SURVEY` | Native | `forbidden_dependency` | **Retired (owner decision)** | — (module deleted) | `native.archkeel_python_collector.symbols` -> `native.archkeel_python_collector.survey`. `native/python/src/symbols/` was deleted by explicit owner decision of 2026-12-01 (`77f892a4a`, updating AD-377/AD-396/`docs/architecture/native.md`); previously deduplicated under AD-2350 (`20203d4e5`). |
| 67 | `NATIVE-PY-UNPARSE-NO-SYMBOLS` | Native | `forbidden_dependency` | **Retired (owner decision)** | — (module deleted) | `native.archkeel_python_collector.unparse` -> `native.archkeel_python_collector.symbols`. `native/python/src/symbols/` was deleted by explicit owner decision of 2026-12-01 (`77f892a4a`, updating AD-377/AD-396/`docs/architecture/native.md`); previously deduplicated under AD-2350 (`20203d4e5`). |
| 68 | `NATIVE-PY-MODULE-NO-SYMBOLS` | Native | `forbidden_dependency` | **Retired (owner decision)** | — (module deleted) | `native.archkeel_python_collector.module` -> `native.archkeel_python_collector.symbols`. `native/python/src/symbols/` was deleted by explicit owner decision of 2026-12-01 (`77f892a4a`, updating AD-377/AD-396/`docs/architecture/native.md`); previously deduplicated under AD-2350 (`20203d4e5`). |
| 69 | `NATIVE-PY-TREE-NO-SYMBOLS` | Native | `forbidden_dependency` | **Retired (owner decision)** | — (module deleted) | `native.archkeel_python_collector.pyast` -> `native.archkeel_python_collector.symbols`. `native/python/src/symbols/` was deleted by explicit owner decision of 2026-12-01 (`77f892a4a`, updating AD-377/AD-396/`docs/architecture/native.md`); previously deduplicated under AD-2350 (`20203d4e5`). |
| 70 | `NATIVE-PY-PARSE-NO-SYMBOLS` | Native | `forbidden_dependency` | **Retired (owner decision)** | — (module deleted) | `native.archkeel_python_collector.parse` -> `native.archkeel_python_collector.symbols`. `native/python/src/symbols/` was deleted by explicit owner decision of 2026-12-01 (`77f892a4a`, updating AD-377/AD-396/`docs/architecture/native.md`); previously deduplicated under AD-2350 (`20203d4e5`). |
| 71 | `NATIVE-PY-UNPARSE-NO-SURVEY` | Native | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + python 6->1 collapse) | `native.archkeel_python_collector.unparse` -> `native.archkeel_python_collector.survey` (`include_type_checking: true`). Removed under AD-2350 (`20203d4e5`, proven by deleted `test_a_forbidden_survey_import_fails_complete_requires` in `7a29f9d21`) only while `native/python` had 6 sub-components; collapsing `native/python` into 1 crate node (`ea1bca38a`) left this edge completely unguarded while both modules still exist (0 live violations). Restore via MCP `add_rule`. |
| 72 | `NATIVE-PY-MODULE-NO-SURVEY` | Native | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + python 6->1 collapse) | `native.archkeel_python_collector.module` -> `native.archkeel_python_collector.survey` (`include_type_checking: true`). Removed under AD-2350 (`20203d4e5`, proven by deleted `test_a_forbidden_survey_import_fails_complete_requires` in `7a29f9d21`) only while `native/python` had 6 sub-components; collapsing `native/python` into 1 crate node (`ea1bca38a`) left this edge completely unguarded while both modules still exist (0 live violations). Restore via MCP `add_rule`. |
| 73 | `NATIVE-PY-MODULE-NO-UNPARSE` | Native | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + python 6->1 collapse) | `native.archkeel_python_collector.module` -> `native.archkeel_python_collector.unparse` (`include_type_checking: true`). Removed under AD-2350 (`20203d4e5`, proven by deleted `test_a_forbidden_survey_import_fails_complete_requires` in `7a29f9d21`) only while `native/python` had 6 sub-components; collapsing `native/python` into 1 crate node (`ea1bca38a`) left this edge completely unguarded while both modules still exist (0 live violations). Restore via MCP `add_rule`. |
| 74 | `NATIVE-PY-TREE-NO-SURVEY` | Native | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + python 6->1 collapse) | `native.archkeel_python_collector.pyast` -> `native.archkeel_python_collector.survey` (`include_type_checking: true`). Removed under AD-2350 (`20203d4e5`, proven by deleted `test_a_forbidden_survey_import_fails_complete_requires` in `7a29f9d21`) only while `native/python` had 6 sub-components; collapsing `native/python` into 1 crate node (`ea1bca38a`) left this edge completely unguarded while both modules still exist (0 live violations). Restore via MCP `add_rule`. |
| 75 | `NATIVE-PY-TREE-NO-UNPARSE` | Native | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + python 6->1 collapse) | `native.archkeel_python_collector.pyast` -> `native.archkeel_python_collector.unparse` (`include_type_checking: true`). Removed under AD-2350 (`20203d4e5`, proven by deleted `test_a_forbidden_survey_import_fails_complete_requires` in `7a29f9d21`) only while `native/python` had 6 sub-components; collapsing `native/python` into 1 crate node (`ea1bca38a`) left this edge completely unguarded while both modules still exist (0 live violations). Restore via MCP `add_rule`. |
| 76 | `NATIVE-PY-PARSE-NO-SURVEY` | Native | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + python 6->1 collapse) | `native.archkeel_python_collector.parse` -> `native.archkeel_python_collector.survey` (`include_type_checking: true`). Removed under AD-2350 (`20203d4e5`, proven by deleted `test_a_forbidden_survey_import_fails_complete_requires` in `7a29f9d21`) only while `native/python` had 6 sub-components; collapsing `native/python` into 1 crate node (`ea1bca38a`) left this edge completely unguarded while both modules still exist (0 live violations). Restore via MCP `add_rule`. |
| 77 | `NATIVE-PY-PARSE-NO-UNPARSE` | Native | `forbidden_dependency` | **Missing (restore)** | — (lost in 2-step regression: AD-2350 + python 6->1 collapse) | `native.archkeel_python_collector.parse` -> `native.archkeel_python_collector.unparse` (`include_type_checking: true`). Removed under AD-2350 (`20203d4e5`, proven by deleted `test_a_forbidden_survey_import_fails_complete_requires` in `7a29f9d21`) only while `native/python` had 6 sub-components; collapsing `native/python` into 1 crate node (`ea1bca38a`) left this edge completely unguarded while both modules still exist (0 live violations). Restore via MCP `add_rule`. |
| 78 | `NATIVE-NO-EVAL-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_eval` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 79 | `NATIVE-NO-MODEL-TO-EVAL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_model` -> `native.archkeel_eval`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 80 | `NATIVE-NO-MODEL-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_model` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 81 | `NATIVE-NO-CONTRACT-TO-MODEL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_contract` -> `native.archkeel_model`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 82 | `NATIVE-NO-CONTRACT-TO-EVAL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_contract` -> `native.archkeel_eval`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 83 | `NATIVE-NO-CONTRACT-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_contract` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 84 | `NATIVE-NO-CONTRACT-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_contract` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 85 | `NATIVE-NO-MODEL-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_model` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 86 | `NATIVE-NO-EVAL-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_eval` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 87 | `NATIVE-NO-REPORT-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_report` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 88 | `NATIVE-NO-CORE-TO-TYPESCRIPT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_core` -> `native.archkeel_typescript_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 89 | `NATIVE-NO-EVAL-TO-TYPESCRIPT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_eval` -> `native.archkeel_typescript_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 90 | `NATIVE-NO-MODEL-TO-TYPESCRIPT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_model` -> `native.archkeel_typescript_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 91 | `NATIVE-NO-REPORT-TO-TYPESCRIPT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_report` -> `native.archkeel_typescript_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 92 | `NATIVE-NO-CORE-TO-RUST` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_core` -> `native.archkeel_rust_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 93 | `NATIVE-NO-EVAL-TO-RUST` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_eval` -> `native.archkeel_rust_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 94 | `NATIVE-NO-MODEL-TO-RUST` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_model` -> `native.archkeel_rust_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 95 | `NATIVE-NO-REPORT-TO-RUST` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_report` -> `native.archkeel_rust_collector`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 96 | `NATIVE-NO-EVAL-TO-COLLECT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_eval` -> `native.archkeel_collect`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 97 | `NATIVE-NO-MODEL-TO-COLLECT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_model` -> `native.archkeel_collect`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 98 | `NATIVE-NO-REPORT-TO-COLLECT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_report` -> `native.archkeel_collect`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 99 | `NATIVE-NO-COLLECT-TO-CONTRACT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_collect` -> `native.archkeel_contract`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 100 | `NATIVE-NO-COLLECT-TO-MODEL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_collect` -> `native.archkeel_model`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 101 | `NATIVE-NO-COLLECT-TO-EVAL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_collect` -> `native.archkeel_eval`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 102 | `NATIVE-NO-COLLECT-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_collect` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 103 | `NATIVE-NO-COLLECT-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_collect` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 104 | `NATIVE-NO-TYPESCRIPT-TO-STORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_typescript_collector` -> `native.archkeel_store`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 105 | `NATIVE-NO-TYPESCRIPT-TO-MODEL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_typescript_collector` -> `native.archkeel_model`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 106 | `NATIVE-NO-TYPESCRIPT-TO-EVAL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_typescript_collector` -> `native.archkeel_eval`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 107 | `NATIVE-NO-TYPESCRIPT-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_typescript_collector` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 108 | `NATIVE-NO-TYPESCRIPT-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_typescript_collector` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 109 | `NATIVE-NO-TYPESCRIPT-TO-COLLECT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_typescript_collector` -> `native.archkeel_collect`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 110 | `NATIVE-NO-RUST-TO-STORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_rust_collector` -> `native.archkeel_store`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 111 | `NATIVE-NO-RUST-TO-MODEL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_rust_collector` -> `native.archkeel_model`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 112 | `NATIVE-NO-RUST-TO-EVAL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_rust_collector` -> `native.archkeel_eval`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 113 | `NATIVE-NO-RUST-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_rust_collector` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 114 | `NATIVE-NO-RUST-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_rust_collector` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 115 | `NATIVE-NO-RUST-TO-COLLECT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_rust_collector` -> `native.archkeel_collect`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 116 | `NATIVE-NO-PYTHON-TO-STORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_python_collector` -> `native.archkeel_store`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 117 | `NATIVE-NO-PYTHON-TO-MODEL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_python_collector` -> `native.archkeel_model`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 118 | `NATIVE-NO-PYTHON-TO-EVAL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_python_collector` -> `native.archkeel_eval`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 119 | `NATIVE-NO-PYTHON-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_python_collector` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 120 | `NATIVE-NO-PYTHON-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_python_collector` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 121 | `NATIVE-NO-PYTHON-TO-COLLECT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_python_collector` -> `native.archkeel_collect`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 122 | `NATIVE-NO-DART-TO-STORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_dart_collector` -> `native.archkeel_store`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 123 | `NATIVE-NO-DART-TO-MODEL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_dart_collector` -> `native.archkeel_model`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 124 | `NATIVE-NO-DART-TO-EVAL` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_dart_collector` -> `native.archkeel_eval`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 125 | `NATIVE-NO-DART-TO-REPORT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_dart_collector` -> `native.archkeel_report`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 126 | `NATIVE-NO-DART-TO-CORE` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_dart_collector` -> `native.archkeel_core`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |
| 127 | `NATIVE-NO-DART-TO-COLLECT` | Native | `forbidden_dependency` | **Replaced (equiv; AD-2350)** | `REQUIRES` (`decided_by: architect`) | `native.archkeel_dart_collector` -> `native.archkeel_collect`. Deduplicated under **AD-2350** (`20203d4e5`, accepted 2026-12-01). Both endpoints remain distinct crate components with **no** `requires` grant between them in `944b7c390`, and `REQUIRES` defaults to `include_type_checking: true` (`structure.rs:57`). Control: `scan_parts_mixed_tests.rs::default_deny_*` + `written_doors_soundness_tests.rs`. |

---

## Historical verified snapshot (2026-12-08, `222a9a35a` — preserved for traceability)

Evidence checked on the source branch heads and against `cutover/v6` at `222a9a35a`.

| Item | Current state |
|---|---|
| Integrated branches | `legacy-1` `d05f41bfd`, `e2e-1` `0c1af014d`, `compiler-fix-2` `65eef7fb8`, `ci-py-1` `04ef7afdb`, `ci-rust-1` `b38782209`, `studio-fix-1` `5aefd16b4`, and `compiler-fix-1` `0d5c65ee6` are ancestors of `cutover/v6`. Its head is `222a9a35a`. |
| Later open branches | `iface-1` `fffa5e790` and `model-sig-1` `ec1168093` await independent review of the exact schema diff; signature conformity is authorized by D2. `harness-rev-1` `6c493e0e1` awaits the `contract_revision` decision. `harness-fix-1` was dropped by D1; do not delete its branch without approval. |
| TypeScript function-write fix | `8d261bf03` is in `cutover/v6`. It reduced the measured windows from 446 to 91, but the self-check remains FAIL. The evidence groups 47 alias/rebind writes as open, not solved. |
| Measurement | Python has a written capability table. TypeScript, Rust, and Dart columns are also present. `symbol_facts()` is true for TypeScript and Dart, although the collectors do not return symbol records; this mismatch remains open. Declared operation signatures remain held under S8, not enforced. See `measurement-capabilities-2026-12-08.md` on `cutover/compiler-fix-2`. |
| Contract identity | `contract_digest` covers root-node bytes; `contract_revision` covers every node path and its content. The proposed one-field alternative changes existing consumers and remains an owner decision. See `contract-revision-field-2026-12-08.md` on `cutover/harness-rev-1`. |
| Hosted wheel E2E | The minimal CI change is authorized by D3; the patch is not yet applied. The first hosted run must verify Chrome and Python 3.12 availability. See `e2e-wheel-ci.md` on `cutover/v6`. |
| SND-02 | D1 selects Option 1: retain one namespace and use the real-Core duplicate-module refusal. The test is UNKNOWN pending independent verification; do not merge the part-qualified `target_part` branch. |
| SM6 fixtures | The compiler-fix-2 evidence replaces invalid fixture type names with builtin contract names (`bool`, `integer`, `number`, `text`, `bytes`, `unit`) or declared names. No builtin expansion is proposed. |

### Gate history

| Run | Head | Result |
|---|---|---|
| `48050518742` | `757f53b1f` | Failed collectors, reports, CLI/core, PR base checks, and PR gate. The reported local skip inventory is not a hosted-run skip count. |
| `48056392951` | `c8cafa3ae` | Failed collectors, CLI/core, PR base checks, and PR gate; reports passed. |
| `48061303050` | `222a9a35a` | In progress when checked; reports had failed, while other jobs remained unfinished. No final gate result was available. |

The rows below retain earlier planning and investigation history. D1 to D5 are recorded in the later section. Use this snapshot for current branch, owner-decision, and gate status.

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


## Window groups (Compiler second line; the collector fix `8d261bf03` is NOT merged, it waits for the adversarial review)

Source: a local `make self-check` on `cutover/v6` at `77c0384a7` (446 windows in `WINDOWS-ACCEPTED`), and a second run after the change `8d261bf03` (91 windows). The window rows, their evidence places and the source text at each place were read from `result.json`. The self-check verdict stays FAIL.

Classes: **a** wrong classification, **b** provable static binding exists, **c** missing evidence (a gap, not a window), **d** unnecessary dynamic operation in our code, **e** legitimate runtime operation: needs a named approval by a person other than the author.

| Group | Count before -> after | Example | Class | Owner | Fix size |
|---|---|---|---|---|---|
| G1 Generated AJV validators: `validateN.errors = [...]`, `validateN.evaluated = {...}` (a property write on a declared function) | 355 -> 0 | `studio/src/api/map-page-validate.ts:3` | a | TypeScript collector (`outside_names.rs`) | done: `8d261bf03`, 1 function, 3 tests |
| G2 Generated AJV validators: `evaluatedN.props/items = ...` (alias `const evaluatedN = validateN.evaluated`) | 35 -> 35 | `studio/src/design-interface/contract-validate.ts:3` | b | TypeScript collector | medium: needs the proof that every write of `validateN.evaluated` stores a fresh object literal (a set of property writes per function). Not built. |
| G3 Generated AJV validators: `vErrors.length = n` (`let vErrors`, rebound with `null` or `[err]`) | 12 -> 12 | `studio/src/api/map-page-validate.ts:3` | b | TypeScript collector | small to medium: the receiver is fresh if every assignment stores a literal or `null`. Not built: it needs a proof over all assignments. |
| G4 Generated AJV validators: `require("ajv/dist/runtime/...")` (Unproven or shadowed require call) | 2 -> 2 | `studio/src/api/map-page-validate.ts:3` | c | TypeScript collector (resolver) | the package is not resolved through a written path; evidence of `node_modules` is missing |
| G5 Studio code: `setTimeout(done, 100)` (the callback is a parameter) | 1 -> 1 | `studio/src/uml/layout-engine.ts:12` | d | Studio | rewrite so that the callback is written in place |
| G6 Studio code: `loaded.current = value` (a property write on the result of `useRef`) | 1 -> 1 | `studio/src/application/useContractDraft.ts:24` | e | Studio, named approval | no proof of the receiver |
| G7 Python own state: `self.x = v` in `__init__` and methods of classes that another module names or that have a base class of another module (KL-3) | 31 -> 31 | `src/archkeel/cli/core_contract.py:111`, `src/archkeel/explorer_map.py:56`, `tools/studio_ui.py:208` | e (known limit KL-3, accepted by the owner on 2026-12-08) | Compiler (own state, AD-2260 rules 6 and 10) | design: a class named in another module is not proven. The window text does not name this cause. |
| G8 Rust: an erased `&mut dyn Write` handed on | 6 -> 6 | `native/core/src/main.rs:99, 110, 140, 163, 164, 168` | d | Core (`main.rs`) | small: make `out` a generic `W: Write` |
| G9 Rust: `thread_local!` under a test feature | 3 -> 3 | `native/eval/src/lib.rs:262`, `native/contract/src/contract.rs:18`, `native/eval/src/construct_match.rs:28` | a (cause read from the code, not proven by an experiment) | Compiler (`tools/rustc-facts/src/written_handovers.rs`) | small: the macro expansion hands a function value to `LocalKey`; the probe does not read it as written. Needs the probe on the Compiler channel. |

Total before 446 = 355 + 35 + 12 + 2 + 1 + 1 + 31 + 6 + 3. After: 91.

## Top three shared causes by count (before the change)

1. A property write on a declared function object (G1): 355 of 446. Removed by the producer change.
2. Own-state writes of Python classes (G7): 31. Accepted limit KL-3. No change here.
3. A property write on an alias or a rebound local of generated AJV code (G2, G3): 47. Not built: it needs a proof over all writes of the receiver. Heuristics are refused.

## Generated provenance and completeness

The AJV validators stay standard generation: no exclusion, no heuristic, no blanket approval. The change in G1 does not read the provenance: a hand-written module with the same form gets the same result. What remains in G2 to G4 (49 windows) is open evidence, not an approval.

## Controls of the change `8d261bf03`

- Valid: a property write on a function declaration, a function value or a generator is no window (`outside_names_tests.rs`).
- Violation: a rebound name, two declarations of one name, a parameter, an alias read from a member, a call result, a computed key and a name inside an `eval` scope stay windows.
- Mutation: with `function_declaration` removed from the shown kinds, the valid test fails.

## SND-02 decision evidence (owner decision pending; status PARTIAL)

**(a) Where `join` is called.** `Topology::join` (`native/report/src/topology_join.rs:84`) is called only in
`native/report/src/system_topology_tests.rs`. No production code calls it. **(b) Real frame shape.** The Core
publishes the system topology as one namespace: module and edge rows carry no `part`. The test
`scan::parts_tests::the_topology_of_a_system_holds_the_edges_of_every_part` and the test
`an_external_end_in_a_system_frame_is_a_row_and_the_topology_stays` (both in `native/core/src/scan_parts_tests.rs`)
read such a frame. Only the join and the hand-built frames of `tests/test_cli_core_topology_identity.py` have
part-qualified rows. **(c) The witness.** `test_system_module_homonyms_keep_part_specific_relations` builds a frame
by hand with two parts that hold the same module name. A real system run cannot produce this frame: the Core refuses
a module name that two parts hold with `JoinRefusal::DuplicateModule`
(`native/model/src/graph_join.rs:26`, raised by `distinct_modules` at `:38-47`). **(d) Option 2** (the Core uses the
part-qualified join for system runs) would change: the system run in `native/core/src/dual_run.rs` and
`dual_run_join.rs` (call `Topology::join` per part), `native/report/src/topology_join.rs` (the new `target_part`
field, already built on `cutover/harness-fix-1`), `topology_edge_rows.rs`, `schema/archkeel-core-frame-2.schema.json`
(+7 lines), `src/archkeel/cli/core_topology.py` and `src/archkeel/explorer_queries.py` (already built), and the
Studio consumers of part-qualified rows. The branch `cutover/harness-fix-1` holds that variant (`87e3ae3ff`,
`31859a26c`, `634d0bbd3`). **Option 1** keeps the one-namespace frame: SND-02 then rests on `DuplicateModule` and a
real-Core test of that refusal (not yet written).

Still to write: a real-Core test of the `JoinRefusal::DuplicateModule` refusal (a homonym across parts is refused by name), assigned to the Compiler second line (`compiler-fix-2`). `harness-fix-1` (carries `target_part`) is parked, not merged.

## Python tests and the skip table (`ci-py-1`)

Branch `cutover/ci-py-1`. Base: `cutover/v6` at `77c0384a7` and later. Local run: macOS, one worker, release core built from the tree.

## Skipped tests: 450 in the local run

A skipped test is an unverified test. The column "Class" says if the candidate needs it.

| Skip reason | Count | Files | Class | Where it runs |
|---|---|---|---|---|
| Node.js 22 missing: `make studio-ui-generate` not run | 357 | 64 | MANDATORY (CI-03, STD-02) | Run here with Node 22.23.5 after `make studio-ui-generate`: 456 passed in 70 files (see below) |
| `studio/node_modules` not installed | 37 | 4 | MANDATORY | Same run |
| Node.js 22 missing: `make browser-runtime-install` not run | 26 | 2 | MANDATORY | Same run |
| `fixtures/archkeel-target` is still marker-5 (two spellings) | 9 | 3 | MANDATORY, blocked | Studio owner migrates the fixture. The tests stay skipped until then: unverified |
| Windows path prefixes, redirected output, long paths, path resolution, junction | 8 | 4 | PLATFORM | Windows CI jobs only |
| The coarse clock is Linux | 2 | 1 | PLATFORM | Linux CI only |
| The pinned source needs the network | 3 | 2 | OPTIONAL | Nightly run (AD-1062) |
| Fixture matrix rows without a CLI verdict expectation (by design) | 8 | 1 | OPTIONAL | Skipped by the matrix itself; another test compares the data |
| `fastmcp` not installed (mcp extra) | 5 | 3 | MANDATORY | Run here with `uv run --extra mcp`: passed |

Total 450 = 357 + 37 + 26 + 9 + 8 + 2 + 3 + 8. The `fastmcp` skips show only when Node 22 is present, so they are not in the 450.

After the Node 22 and mcp run of the 70 files that skipped for Node: 456 passed, 7 skipped (the marker-5 target fixture and one Windows test), 5 failed. The 5 failures are listed below.

## Failures fixed on this branch (test drift, no assertion relaxed)

| Test | First causal error | Fix | SHA |
|---|---|---|---|
| `test_cli_fetch_sources_gate.py::...writes_exactly_fetch_or_skip` | The test read a comment of the next workflow step as a script line | Keep only the lines that the `run:` block indents | `53010dcf7` |
| `test_cli_timings_protocol.py::...does_not_fit_the_run...` | One case needed a refused frame with a decided timings line | Case removed. Retired by `b165fa269` (the shell has no frame-level refusal). Covered by `test_a_line_that_disagrees_with_its_frame_is_an_error` with `(_line(), True)` | `53010dcf7` |
| `test_cli_frame_nullable.py` | The default fixture grants client to service and forbids the same edge; the core refuses | Rules without the contradicting FORBID | `53010dcf7` |
| `test_cli_native_windows.py::test_no_open_window_passes` | Same contradiction gives a hygiene gap, so the verdict stays UNKNOWN | Same fix | `33989f49f` |
| `test_cli_python_gap_effects.py::...local_variable_annotation...[PASS]` | Same contradiction | The probe drops the unused grant | `33989f49f` |
| `test_explorer_entry_points.py` (5), `test_cli_explorer_flat_python.py` (1) | `core_explorer._observed_scan` is gone (Discovery reads the project directly since `05554c859`) | One helper `tests/discovery_support.py` sends the Discovery request; each test names its scan | `017a3e2b8` |
| `test_explorer_target.py` (2) | The `Server` stub took a retired argument list | Stub takes the real `_ExplorerServer` arguments | `08527ef50` |
| `test_explorer_verdict_snapshot.py` (8) | The shop part config is `shop/archkeel.toml`; the honest project keeps its rules in `.archkeel.json` | Name the part config; edit the v6 root node | `f3ed271a4` |
| `test_explorer_topology_local.py` (2) | Flat `exact_modules` edit; the Rust evidence button names the old file path | See the retired guarantee below; the regex names `src/reservation/mod.rs` | `1bbe667d2` |

## Retired guarantees

| Guarantee | Retired by | Covered by |
|---|---|---|
| A real scan can hold an unowned module (`exact_modules`) | v6: the root node owns every file (the same rule is in `test_cli_native_type_publication.py`) | `test_cli_core_topology_identity.py::test_an_unowned_label_is_not_a_component_endpoint`; the negative `component:unowned` assertions stay |
| Observed scan of root scripts drafts a config in a copy | `05554c859` (Discovery needs a scan configuration) | `test_cli_explorer_flat_python.py` now asserts that Discovery writes nothing but the named config |
| Timings line of a decided frame for a refused scan | `b165fa269` | `test_cli_timings_protocol.py::test_a_line_that_disagrees_with_its_frame_is_an_error` |

## Still failing, with the owner (not changed here)

| Tests | First causal error | Owner |
|---|---|---|
| `test_explorer_verdict.py` (4), `test_cli_shop_system.py` (6), `test_cli_fixture_matrix.py` F-architecture rows | `self._root = root` at `fixtures/F-architecture/shop/store/repository.py:24` reads as `escaped_write: module namespace can change`: one extra unapproved window, so the counts are 4 and not 3 | Compiler (SND-01). The tests stay as they are |
| `test_explorer_design_shell.py::test_design_shell_uses_only_published_records` | The generated asset `assets/design-interface/contract-validate.js` holds `require("ajv/dist/runtime/equal")`; Node loads it as an ES module | Studio (asset build) |
| `test_cli_core_uml_needs.py` (12), `test_cli_python_symbols.py` (7), `test_cli_python_literal_call.py` (12), `test_cli_fixture_matrix.py` (rest), `test_cli_native_python_target_symbol.py` (4), `test_cli_native_prototype_patch.py` (4), `test_cli_core_interface_receipt.py` (6 plants) | Flat contract fixtures | `ci-rust-1` (his ledger) |
| `test_cli_timings.py::test_report_writes_the_page_and_the_phases`, `test_phase_timings.py::test_reference_report_writes_distinct_pages_and_measures_render` | The report page is the JSON frame, not HTML | Data (publication) |
| `test_cli_python_trojan_horse_name.py::test_a_statement_with_thousands_of_sites_is_hashed_once` | Fails when run alone: 9.4 s for 8000 sites against a bound of 6.9 s (control 0.38 s); the hosted run took 17.4 s. This is a measured slowdown of the core, not machine load | Compiler (core performance); AD-1480 review set the bound |

## Known caveat: the contract digest of two runs

The Studio owner reports that the frame's `revision.contract_digest` did not change when a dependency was removed. The Data owner investigates (urgent). Until it is explained, an E2E assertion that a FAIL frame and a PASS frame carry the same `contract_digest` is NOT evidence of the same revision; Studio uses `evaluated_revision` (the revision the Core read before and after the scan). The E2E must assert that field.

## Retired-format text: two owners disagree

`tests/test_e2e_v6_workflow.py::test_a_retired_contract_format_is_refused_by_its_name[source-flat]` expects the text 'flat contract format (`schema_version`) was removed in 5.0'; `legacy-1` writes 'not a marker-6 contract node (the flat contract file was removed in 5.0; write the contract as `.archkeel.json` nodes)'. Both are merged in `c8cafa3ae`, so the test is red until the E2E owner or the Legacy owner changes one text. No test was edited to hide it. Two more source-mode E2E tests fail locally with `KeyError: 'url'` (Studio start): E2E owner.


## Principal architect decisions D1 to D5 (2026-12-08, binding)

| # | Decision | Register effect |
|---|---|---|
| D1 | Option 1: SND-02 rests on the unique module identity (`JoinRefusal::DuplicateModule`, the existing Model join). No `target_part`, no second topology join. The real-Core test is `tests/test_cli_system_duplicate_module.py` (`compiler-fix-2`): UNKNOWN, exit 2, named `DuplicateModule` holds, never PASS | SND-02: REMOVED pending independent verification of that test. `cutover/harness-fix-1`: DROPPED BY OWNER DECISION D1 (the branch is not deleted; ask before deleting) |
| D2 | `signature_conformity` and its two codes are AUTHORIZED, narrow scope: Python written forms; Eval owns verdicts; no suffix matching of types; unsupported, ambiguous or incomplete is UNKNOWN; S8 retired only for covered operations; error types not compared. The grammar freeze amendment (AD-3405) is authorized by D2 | `model-sig-1` and `iface-1` merge only after the independent reviewer's note on the exact schema diff |
| D3 | The minimal additive wheel-E2E CI change is AUTHORIZED; required checks stay unchanged | merge the `e2e-1` workflow commit when it arrives |
| D4 | Continue integration; the 37 collector failures stay with the Compiler owner | - |
| D5 | Scope: one Python vertical slice | - |

Still PENDING with the owner: `contract_revision` (`harness-rev-1`, parked).

## Defect found and fixed on a parked branch (information integrity)

The frame's `contract_digest` covers only the root node file bytes. A change to a child node does not change it, so the frame does not identify the contract revision. Fix: `contract_revision`, the digest of the whole tree, test `tests/test_cli_contract_revision_covers_nodes.py` with a mutation. Status: PENDING AUTHORIZATION (a public frame field; branch `harness-rev-1`, not merged). Until then the E2E asserts `evaluated_revision`.

## Rows from `cutover/compiler-fix-2` (`docs/evidence/register-findings-compiler-fix-2-2026-12-08.md`, merged at `dca66d013`)

| ID | Criterion | Status | Evidence | Owner | Gate |
|---|---|---|---|---|---|
| MEA-01 | `Profile::symbol_facts()` is true for TypeScript and Dart, but their collectors state no symbol records. | NOT REMOVED. Finding, not for the Python slice. | Plant (real Core, TypeScript fixture with `import { a } from "./lib"`): the reply holds one record set `imports`; the import record has `symbol: "a"` and `symbols_known: false`; no symbols section. Code: `native/typescript/src/collect.rs:192`, `native/facts/src/profile_traits.rs:146`. Effect: the symbol table of such a run is empty, not a named gap. For a UML target the symbol part would read as an empty section instead of the gap "the typescript collector states no symbol facts" (`native/model/src/uml_facts.rs:45`). Setting it to false changes this to the named gap. | Compiler / Model | REL |
| MEA-02 | The contract signature of an operation (`signature`, `errors`, `async`) is held, not enforced. | By design (S8). Written in `measurement-capabilities-2026-12-08.md` section 3. | `tests/test_cli_v6_python_door_granularity.py::test_a_declared_signature_is_held_unknown_and_never_compared`. | Compiler (S8 slice) | REL |
| SM6-01 | Fixture contracts declared types that are no contract builtin (`int`, `str`, `float`, `object`, or a class name with no declaration). SM6 (`5cdf6d275`) refuses such a contract at load. | REMOVED for `K-python-realworld`, `N-fastapi-realworld`, `test_cli_python_trojan_horse_reach.py`. | The contracts name `integer`, `text`, `number` and declared opaque types without a binding for what the contract cannot name (`Object`, `APIRouter`, `CryptContext`, `Default`, `ParamSpec`, `TypeVar`). Builtins are not widened. The matrix rows `K-python-realworld`, `K-python-realworld-plant-models-db` and (with `ARCHKEEL_FETCH_SOURCES=1`) `N-fastapi-realworld` read their original expectations. A scan of all 246 `.archkeel.json` files of the repository finds no other undeclared type name. | Compiler | PR |
| FIX-01 | `F-architecture` and `F-architecture-tests` rows expect PASS (exit 0) and read FAIL (exit 1): 10 imports with the cause `other_symbol`, first `shop.app.orders imports Line, other_symbol`. | NOT ANALYSED. Not an SM6 refusal. | `tests/test_cli_fixture_matrix.py -k F-architecture` on `cutover/compiler-fix-2`. | open | PR |
| FIX-02 | `tests/studio_dataset.py:240,254` writes `"type": "int"` in a Studio dataset. | NOT CHECKED against the Core: the dataset is not loaded by the Core in any test that I ran. | `grep`. | Studio | REL |

The measurement capabilities of each profile are in `docs/evidence/measurement-capabilities-2026-12-08.md`.
After the merge of `compiler-fix-1` and `compiler-fix-2`, `tests/test_cli_fixture_matrix.py`, `test_cli_shop_system.py` and `test_cli_python_trojan_horse_reach.py` agree: 117 passed, 10 skipped on the merged head.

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
