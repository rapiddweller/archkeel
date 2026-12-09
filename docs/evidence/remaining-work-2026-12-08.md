# Remaining work register (2026-12-08; updated 2026-12-09 after 8-agent independent review)

## Current verified snapshot (2026-12-09, `release/5.0` at `5721f2518` — 8-Agent Independent Review A1–A8 Complete)

Authoritative release branch: `origin/release/5.0` at `5721f2518f84d628d5c8a52f2cfabc0d5936ede8` (`#2527` merged at `8b209adc8`, Batch 1 at `e562e4484`, P0 soundness closure at `a5196090e` with hosted run `48263874539` **12/12 green**, Batch 2 at `5721f2518`; PR `#2458` -> `main` is the **sole active release PR**).
Prebuilt core binary audited: `archkeel-core` SHA-256 `d871fba4258b2013af0a49c0ccf5db508cf6b9c25b67ab0bd5451ec93d67f610`.
Contract revision: `61dceb0285db438a15c13d30466902465337fe3299bc012068db5b42a9e3ef9e` (`contract_digest`: `ae1c1eb3b09c952dd24a919c9d3b3d1c62b618796aa45056685348c98c811f30`).

### Readiness Decisions (8-Agent Independent Review A1–A8 on `5721f2518`)

- **Overall architecture acceptance:** **NOT ACCEPTED (HOLD / CHANGES REQUIRED)** — 3 newly reproduced P0 false-PASS soundness defects (`P0-1`, `P0-2`, `P0-3`), 1 surviving TS false-PASS defect (`REV-TS-REFL`), 1 live hosted CI regression (`NEW-5721-01`), honest red Self-Check (`109` violations, `37` UNKNOWN rules), and Batch 2 architectural drift (`ThreadCounter` in production, 4 manifest detectors / 4 `pubspec.yaml` parsers, `cfg(test)`-only `prepare_breakdown`).
- **Decision A — Ready for a diagnostic installed-product E2E test?** **YES, WITH EXPLICIT DIAGNOSTIC CAVEATS** (macOS-arm64 wheel passed hosted `wheel-e2e` on `48270861426`; single-part `validate`/`report`, single-language Discovery, `studio --target`, and unified Contract Writer work; diagnostic run must exclude or explicitly expect known failures on `P0-1`/`P0-2`/`P0-3`, `_explore` `--system`/no-TOML routing, Studio `Diff` 404 `/report`, `report --output report.html` writing JSON, `current` vs `historical` contradiction, and `init` DX-01).
- **Decision B — Ready for final 5.0 release acceptance?** **NO (BLOCKED)** — blocked by the P0 soundness defects, live CI regression, honest Self-Check (`AD-2260`), Batch 2 architecture corrections, Studio/CLI UX defects, incomplete Pkg 4/5/6 deliverables, and pending formal owner authorizations.

| Item | Current state |
|---|---|
| Integrated cutover (`#2527`) | Merged into `release/5.0` at `8b209adc8` under formally authorized bounded decision `AD-3433` (`IC_kwDOUaHgO88AAAABwaRsWg`). Marker-5 contract formats, M0 `node6_bridge.rs`, `flat_contract()`, and legacy HTML report are removed. (`AD-3433` doc header still says `Proposed` — needs `Accepted / Expired` text update.) |
| Hosted CI (`48270861426` on `5721f2518`) | **COMPLETED — FAIL**: **11/12** functional/native/Windows/macOS-arm64 wheel jobs **PASSED** (including `wheel-e2e / Native wheel: macOS arm64`: `success`). **1 functional regression**: `area-checks / Tests: CLI and core` **FAILED** (`3,836 passed, 1 failed, 25 skipped`: `tests/test_cli_system_run.py::test_a_tree_without_a_part_is_a_named_refusal_with_exit_2`, caused by Batch 2 `native/core/src/part.rs:124`). **`PR base checks` FAILED** on honest `make self-check` (exact bit-for-bit parity with local). |
| Hosted & Local Self-Check (`5721f2518`, frame artifact `16267469244`) | `system FAIL (exit 1)` — **`4 PASS`** (`LAYERS`, `NATIVE-FILE-SIZE`, `SHELL-FILE-SIZE`, `SHELL-ASSIGNMENT-COMPLETE`), **`0 CONDITIONAL_PASS`**, **`2 FAIL`** (`109` violations: `78` `WINDOWS-ACCEPTED` + `31` `SHELL-PUBLIC-HAS-A-USER`), **`37 UNKNOWN`** (`194` collection gaps + `2` contract gaps, `3,236` distinct unresolved written sites). **`0` cycles found, `0` cycle rules decide, `2` cycle rules WAIT (`UNKNOWN`, NOT `PASS`)**. `0` `REQUIRES` violations (rule is `UNKNOWN`), `0` files > 500 lines (`studio/src/api/studio-api.ts` is 518 lines — unguarded because root `.archkeel.json` has no Studio `file_size` rule). |
| System-run timings (`5721f2518`) | Local (`timings-batch2-clean.json`): `prepare=133.36s` (89.1%), `collect=6.18s`, `validate=0.37s`, `evaluate=8.96s`, `render=0.24s`, `join=0.28s`, `core_seconds=149.63s`. Hosted (`48270861426`): `prepare=647.22s` (94.6%), `collect=14.46s`, `validate=1.11s`, `evaluate=19.20s`, `render=0.72s`, `join=0.69s`, `core_seconds=684.50s`. **Root cause of `prepare` (A1):** `RustPlan::prepare()` executes **22 sequential `cargo check` runs** (11 feature configs × 2 passes, 8 of which are test-only workspace features) + 4–5× `.jsonl`/source SHA-256 re-reads. Production repo-vs-producer breakdown is still `#[cfg(test)]`-only (`phase_timings.rs:44-55`). |
| Public interfaces & encapsulation (A4) | Corrected verified counts: `native-model` declares **16** ops (15 typed, 151 types incl. 67 `*_archkeel_model` dupes, ~243 inherent `pub fn`s ungoverned by `through`); `native-eval` declares **8** ops (not 5; all 8 typed; `evaluate` has 0 prod cross-crate callers; `RunRows<'m>` exposes 4 `pub` fields); `native-report` duplicates all 5 ops into 10 and lists private `Decided`/`BuildError`. `shell` declares 1 op (`studio-http.map`, falsely marked `async: true`); all 12 Studio components declare `0` ops. `node6_projection.rs:331-337` auto-grants all provider `types` to every consumer. Rust signature conformity is NOT enforced (`Profile::Rust.symbol_facts() == false`; root `.archkeel.json` has 0 `signature_conformity` rules). |
| Soundness & P0 False PASSes (A6, A7, A3) | **3 NEW P0 FALSE-PASS DEFECTS REPRODUCED EXECUTABLY on `archkeel-core` (`d871fba4...610`)**: (1) **`P0-1`** `part.rs:133` silently drops root component declaring `scan`/`archkeel.toml` when any child part exists -> false `PASS` on root Python cycle & `eval()` window; (2) **`P0-2`** `config.rs:168-186` lets `archkeel.toml` silently override/narrow `.archkeel.json` `scan.roots` -> false `PASS` on hidden Python cycle; (3) **`P0-3`** `scope_order.rs:99-103` + `limits.rs:94-104` bypasses `Source::Receipt`/`State`/`ScopedGaps` for `written_doors` -> rule-level false `PASS` on `INTERFACE`/`REQUIRES` for unscanned, planned, `outside_namespace`, and mixed-profile gap cases. Plus surviving **`REV-TS-REFL`** (`outside_forms.rs:397-400`). |
| Historical reconciliation totals (A8) | **53 historical findings audited on `5721f2518`**: **`27 REMOVED`**, **`11 PARTIAL`**, **`10 NOT REMOVED`**, **`2 UNKNOWN`**, **`3 SUPERSEDED`**. Plus **newly discovered implementation & verification findings** from A1–A8 consolidated below. |
| 19 Root rules (`AUTH-01`) | Intent accepted by owner on 2026-12-09; rationales updated in `.archkeel.json`. All `19` still carry `decided_by: "agent"` pending formal human authorization via protected Git review. Four merged ADs (`AD-2616`, `AD-2617`, `AD-2190`, `AD-2594`) also still lack `Status:` / owner acceptance (`REG-AD-GOV`). |

### Reconciled Historical Findings Summary (A8 on `5721f2518` — 53 Total)

| Status | Count | Finding IDs |
|---|---:|---|
| **`REMOVED`** | **27** | `MIG-01`, `SND-02`, `CI-01`, `CI-02`, `CI-03`, `SM6-01`, `FIX-01`, `FIX-02`, `CDX-2498-P1`, `CDX-2498-P2`, `CDX-2502-P1`, `CDX-2502-P2a`, `CDX-2502-P2b`, `CDX-2502-P2c`, `CDX-2495-P1`, `CDX-2496-P2`, `CDX-2504-P1a`, `CDX-2504-P1b`, `CDX-2504-P1c`, `CDX-2491-P1`, `CDX-2491-P2`, `CDX-2490-P2`, `AD3207-AC1`, `AD3207-AC2`, `AD3207-AC3`, `REG-DERIVE-DYN`, `REG-SYMLINK-EXCL` |
| **`PARTIAL`** | **11** | `ARC-01`, `ARC-02`, `CON-01`, `CON-02`, `SND-01`, `STD-01`, `STD-02`, `SIM-01`, `SIM-02`, `MEA-02`, `REG-STUDIO-SELF` |
| **`NOT REMOVED`** | **10** | `AUTH-01`, `CI-04`, `SIM-03` (POST), `DX-01`, `MEA-01`, `REV-TS-REFL`, `REV-FRAME-D4`, `REG-AD-GOV`, `REG-DROP-RULES`, `REG-STUDIO-SEL` (POST) |
| **`UNKNOWN`** | **2** | `AD3207-B5`, `AD3207-MANUAL` |
| **`SUPERSEDED`** | **3** | `REV-FRAME-PART-RENDER` (D1), `REG-BUDGETS` (AD-3431), `REG-RELEASE-GATE-LEGACY` (AD-2260/AD-3433) |

### Newly Discovered Findings from 8-Agent Independent Review (A1–A8 on `5721f2518`)

**A. Implementation Findings (Code / Contract / Schema / Docs):**
- **`P0-1` / `NEW-5721-01` (CRITICAL — False PASS + Live CI Red):** `native/core/src/part.rs:103-149` silently drops root component declaring `scan`/root `archkeel.toml` when child parts exist (reproduced FALSE PASS on Python cycle & `eval()` window), AND `has_standalone_manifest` at `:124` broke hosted `tests/test_cli_system_run.py::test_a_tree_without_a_part_is_a_named_refusal_with_exit_2`.
- **`P0-2` (CRITICAL — False PASS):** `native/collect/src/config.rs:168-186` & `native/core/src/scan_contracts.rs:238-263` let technical `archkeel.toml` silently override/narrow `.archkeel.json` `scan.roots`/`namespace`/`language` (reproduced FALSE PASS on hidden Python cycle). Also `ChildNode` (`node6.rs:427-437`) forbids `scan` while `part.rs:87,113`, `scan_parts.rs:56`, and `config_resolve.rs:245` read/recommend it.
- **`P0-3` (CRITICAL — Rule-level False PASS):** `native/eval/src/scope_order.rs:99-103`, `limits.rs:94-104`, `proof.rs:88`, `gap_effects.rs:130` bypass `Source::Receipt`/`State`/`ScopedGaps` for `written_doors` (reproduced rule-level FALSE PASS on `INTERFACE`/`REQUIRES` for unscanned, planned, `outside_namespace`, and mixed-profile gap fixtures).
- **`NEW-5721-02` / `F-A2-01` (HIGH — Prod Test Leak):** `native/collect/src/identity.rs:24-51` (`ThreadCounter` global `Mutex<Vec<(ThreadId, usize)>>` leaking exited `ThreadId`s, locking on every file read) + 6 un-gated `pub fn *_count()` methods on `LanguagePrepared`/`Scanned` shipped in release builds.
- **`NEW-5721-03` / `B2` (HIGH — Optional-TOML / CLI):** `src/archkeel/cli/core_only.py:296-322` (`_explore`) silently drops `--system` into Target mode when root `archkeel.toml` is absent, makes Studio Verification unreachable without TOML, and emits misleading `"Discovery needs a scan configuration"` on `archkeel studio .` in contractless repos.
- **`NEW-5721-04` / `F-A2-02` (HIGH — Manifest & Parser Duplication):** 4 competing manifest detectors (`core_binding.py`, `part.rs`, `config_resolve.rs`, `init_*.py`) + 4 Dart `pubspec.yaml` parsers (only `native/dart/.../pubspec_keys.rs` uses `saphyr`; `config_resolve.rs:321-325` corrupts inline `#` comments; `init_areas.py:415` breaks on quoted names) + regex `Cargo.toml` beside `tomllib` + Shell TS compiler walk (`core_explorer_identity.py:87-107`).
- **`NEW-5721-05` / `DEFECT-A1-1` (HIGH — Production Timings):** `native/core/src/phase_timings.rs:44-55` discards repo-vs-producer `prepare` breakdown under `#[cfg(not(test))]`, leaving 89–95% of wall time opaque; `RustPlan::prepare()` runs 22 sequential `cargo check` passes (16 for test-only workspace features) + 4–5× `.jsonl`/source SHA-256 re-reads.
- **`NEW-A1-PERF` (HIGH — Explorer/CI Redundancy):** Per-query full-repo SHA-256 `_fingerprint()` on every fingerprinted HTTP/MCP query incl. pagination; 73 MB `frame.document` re-parsed on `overview`/`unknowns`/`windows`/`map`; dead `ARCHKEEL_SELFSCAN_CACHE` in `pr-gate.yml:148-171` + 4–5× full-repo hashing & 3× 73 MB parse in `self_check_gate.py`; Studio Target N+1 HTTP storm (~33 `overview?parent=<C>` + duplicate `contract_v2`).
- **`NEW-A3-SPOT` (HIGH — Verification, Freshness & Resolver SPOT):**
  - Dual Rust dependency resolver (`native/rust/src/{resolve,routes,edges,symbols}.rs` vs `tools/rustc-facts`, AD-2260 rule 5) producing 64/67 Rust syntax gaps and `2,834` `missing_compiler_binding` rows.
  - `explorer_verdict.py:245,254` omits `revision` (`git_head`) from `_freshness`; `core_explorer_identity.py:88-92` omits `ARCHKEEL_ALLOW_BUILD`; `explorer_records.py:95-96` hardcodes `contract_revision: None`.
  - Dual verification stacks (`frame["verification"]` vs 8 Python SQLite tables still powering `RulesPanel.tsx` & 5 MCP tools); `explorer_verification.py:63` breaks `source_module_element` on ALL multi-part system snapshots (`module:<name>` vs `module@["<part>","<name>"]`); `App.tsx:106,258` computes `violatingPairs` & `signatureEnforcement` from page 1 (50 rows) only.
  - `limits.rs:388-409` (`symbol_readers`) attaches TS's `dependency_symbols: Unsupported` to all 12 Rust `native-*` components on `REQUIRES`.
- **`NEW-A4-ENCAP` (MEDIUM-HIGH — Contracts & Endpoints):** `native-report` duplicates 5 ops -> 10 & declares private `Decided`/`BuildError`; 127 `*_archkeel_*` duplicate opaque types; `RunRows<'m>` exposes 4 `pub` fields; `StudioEdge` flat endpoint overwrite bug (`explorer_map.py:100-103,181-196` overwrites raw `source_name`/`target_name` with `readable(...)`); `shell` flat 1-node contract causes 24+1 intra-shell `SHELL-PUBLIC-HAS-A-USER` failures & declares wrong `async: true`; Studio lacks root `file_size`/`layer_order`/`complete_assignment` (`studio-api.ts` = 518 lines).
- **`NEW-A7-UX` (HIGH — Product UX/AX):** Studio `Diff` facet navigates to HTTP 404 `/report` (`App.tsx:281`); `README.md:106` / `core_help.py:181` / `SKILL.md:31` promise HTML for `report --output report.html` which writes raw JSON; contradictory `current` vs `historical` labels on the exact same fresh snapshot across `VerificationPanel` vs `RulesPanel`/`verdict`/`verify`; `--summary` ignores 15-line cap; stale `docs/rules.md`, `schema/archkeel.schema.json`, dead `schema/contract-amendment.schema.json`, dead `archkeel-facts-{11,13}.schema.json`, dead `declared-interface.ts` (180 lines), dead `native/dart/src/dump.rs` (165 lines), `docs/evidence/` (18 files violating AD-282), SCC-shuffling cleanups (`scan_decision.rs`, `writer_types.rs`, `node6_parts.rs`, `uses_state.rs`).

**B. Verification-Only & Governance Findings (Separate from Product Code):**
- `tools/self_scan_cache.py:57-70,113-116` aborts local `make self-check` after `make studio-ui-generate` due to `src/archkeel/cli/assets/api/` not recognized in `OUTPUT_DIRS`.
- Missing negative-control regression tests for `P0-1`, `P0-2`, and `P0-3`.
- `AUTH-01` (19 root rules formal human authorization via protected Git review), `REG-AD-GOV` (`AD-2616`, `AD-2617`, `AD-2190`, `AD-2594` acceptance + `AD-3433`/`AD-3405` doc updates `NEW-5721-06`), `AD3207-B5` (`FAILED_AFTER_WRITE` E2E), `AD3207-MANUAL` (10-step human walkthrough on final 5.0 wheel), and AJV scope owner decision.

### Residual Self-Check Findings on `5721f2518` (for `#2458` release acceptance)

1. **`WINDOWS-ACCEPTED: FAIL` (`78` unapproved windows — down from `93 -> 78`):**
   - **49 AJV-generated TypeScript validators:** `studio/src/design-interface/contract-validate.ts:3` (`39`: 38 `typescript_runtime` + 1 `dynamic_import`), `studio/src/api/map-page-validate.ts:3` (`10`: 9 `typescript_runtime` + 1 `dynamic_import`). **Owner decision needed:** Explicit owner-authorized verification scope under standing AJV policy vs. retiring redundant client-side AJV re-validation (`contract-validate.ts` re-validates Rust-validated nodes; `map-page-validate.ts` validates ArchKeel's own local Python server).
   - **25 refactorable Python & Studio state writes:** `core_explorer_http.py` (11), `core_explorer_runs.py` (5), `explorer_map.py` (4), 4 exception subclasses (`core_arguments.py:81`, `core_contract.py:111`, `core_json.py:47`, `core_target.py:149`), `useContractDraft.ts:33` (1) — A6 showed all 25 can be cleanly refactored to verifiable static/immutable code rather than seeking 25 blanket approvals!
   - **1 legitimate stdlib API write:** `src/archkeel/explorer_store.py:90` (`connection.row_factory = sqlite3.Row`) — either named human approval or positional tuple unpacking.
   - **3 Rust test-feature `thread_local!` sites:** `native/contract/src/contract.rs:17`, `native/eval/src/construct_match.rs:28`, `native/eval/src/lib.rs:254` — replace with `AtomicUsize` or isolate test features from production workspace scan.

2. **`SHELL-PUBLIC-HAS-A-USER: FAIL` (`31` violations):**
   - Root cause (A5): `src/archkeel/.archkeel.json:27-49` collapses all of `src/archkeel/` into 1 component `shell` while listing 21 internal `explorer_*` modules in `"modules"`. Breakdown: 1 dead (`CACHE_BYTES`), 5 test-only types (`explorer_proposals.py`), 24+1 intra-shell exports. Split `shell` into real sub-components (`cli`, `shared-query`, `mcp`) with narrow doors and privatize dead/test-only symbols.

3. **`37 UNKNOWN` rules (`194` collection gaps + `2` contract gaps; `3,236` distinct unresolved written sites; BOTH `CYCLES` & `NATIVE-NO-MODULE-CYCLES` are `UNKNOWN`, NOT `PASS`):**
   - 4-way root-cause split (A6): (a) Genuine missing evidence (`155` `generic_or_virtual`, `3` `outside_configuration`, `3` `outside_module_tree`, `3` `useContractDraft.ts` globals); (b) Over-broad Eval scoping (`limits.rs:388-409` attaching TS `dependency_symbols` to 12 Rust crates on `REQUIRES`; `external_dependency_scope` & `NATIVE-NO-MODULE-CYCLES` lacking rule-level `source`/`components` scope); (c) Producer defects (duplicate Rust syntax resolver emitting 64/67 Rust gaps; `2,834` `missing_compiler_binding` + `219` `unresolved_binding` + `22` `missing_module_binding`; `repository.rs` `#[cfg_attr(unix, path=...)]`; Shell scanning excluded `fixtures/.../env.py:8` + `tools/select_areas.py:21`); (d) Generated AJV code (47/50 Studio `global access not decided` gaps).

### Consolidated release packages (`#2458 -> main`, updated post-A1–A8 review)

Active 5.0 release condition on `main`: **[AD-2260]** (`0 FAIL`, `0 UNKNOWN`, every window approved, no trusted-base comparison) + non-superseded complete-system-frame integrity checks of **[AD-991]** + passing `PR gate`. Superseded decisions **AD-1980** and **AD-2030** remain superseded.

| # / Package | Finding IDs / Scope | Owner | Affected code | Dependencies | Gate | Acceptance evidence |
|---|---|---|---|---|---|---|
| **Cutover gate** | `CI-04`, `AUTH-01`, `AD-3433` | OWNER | `PR #2527 -> release/5.0` | Hosted `48249026612` | **DONE (`8b209adc8`)** | Merged; `#2458` sole active release PR (update `AD-3433` doc status to `Accepted / Expired`). |
| **Pkg R0 — P0 Soundness & CI Regression Closure (IMMEDIATE)** | `P0-1`/`NEW-5721-01`, `P0-2`, `P0-3`, `REV-TS-REFL`, `SND-01` | Core / Collect / Eval / TS Compiler | `native/core/src/{part,scan_contracts}.rs`, `native/collect/src/config.rs`, `native/eval/src/{scope_order,limits,proof,gap_effects}.rs`, `native/typescript/src/outside_forms.rs`, `native/contract/src/node6.rs` | None (blocks all further work) | **REL (P0)** | All 4 false-PASS probes (`Probe 1`, `Probe 2`, `Probe 3A-2/3C/3B-2`, TS reflective parameter) fail closed (`FAIL`/`UNKNOWN`); `test_a_tree_without_a_part_is_a_named_refusal_with_exit_2` green in hosted CI. |
| **Pkg R1 — Batch 2 Architecture Drift & Production Timings** | `NEW-5721-02`, `NEW-5721-03`, `NEW-5721-04`, `NEW-5721-05`, `F-A2-01..03`, `DEFECT-A1-1,4,5` | Collect / Core / Dart / Shell | `native/collect/src/{identity,lib,scanned,config_resolve}.rs`, `native/core/src/{part,phase_timings,scan_decision}.rs`, `native/dart/src/{pubspec,import_survey/pubspec_keys}.rs`, `src/archkeel/cli/{core_only,core_binding,core_output,init_*}.py`, `tools/{self_scan_cache,self_check_gate,phase_timings}.py`, `pr-gate.yml` | Pkg R0 | **REL (P1)** | Zero production `ThreadCounter`/public `*_count()` APIs; single manifest detector in Collect + `saphyr` YAML via Dart; `_explore` honors `--system` & optional-TOML end-to-end; prod timings expose `prepare_repo` vs `prepare_producer`; dead `ARCHKEEL_SELFSCAN_CACHE` resolved; `self_scan_cache.py` tolerates `studio-ui-generate` outputs. |
| **Pkg R2 — Self-Check Closure (Dual Rust Resolver, Evidence Scoping, 78 Windows, 31 Shell Public)** | `CI-04`, `SIM-01`, `MEA-01`, `ARC-01`, `ARC-02`, `REG-DROP-RULES`, `CON-01`, `CON-02` | Compiler / Eval / Shell / Studio / Contract | `native/rust`, `tools/rustc-facts`, `native/eval/src/{limits,requires_written}.rs`, `native/facts/src/profile_traits.rs`, `native/model`, `native/report`, `native/contract/src/node6_projection.rs`, `src/archkeel/.archkeel.json`, `studio/src/*/.archkeel.json`, `.archkeel.json` | Pkg R0 + Owner AJV & Rule Decisions | **REL (P1)** | Single Rust resolver (`rustc-facts` + explicit `is_reexport`); `symbol_readers` scoped per profile; `Profile::{TypeScript,Dart}.symbol_facts() == false`; `native-report` deduped & `native-model` drops prod `serde_json`; `shell` split into bounded sub-components; Studio `file_size`/`layer_order` added & `studio-api.ts` < 500 lines; `make self-check` passes `AD-2260` (`0 FAIL`, `0 UNKNOWN`, every window approved). |
| **Pkg R3 — Shared Query, Freshness, Performance & Studio/CLI UX Closure** | `DEFECT-A1-2,3,6`, `NEW-A3-SPOT`, `NEW-A7-UX`, `STD-01`, `STD-02`, `REV-FRAME-D4`, `DX-01` | Shell / Report / Studio | `src/archkeel/{cli/core_explorer*,cli/core_delivery,cli/core_text,cli/core_help,cli/init_discovery,explorer_verdict,explorer_verification,explorer_queries,explorer_map,explorer_records,explorer_mcp}.py`, `native/report/src/verification.rs`, `studio/src/{application,workspace,model,design-interface,inspector}/*`, `README.md`, `SKILL.md` | Pkg R1 | **REL (P1)** | `Diff` 404 removed; `report --output` & README/help/SKILL reconciled; single `frame["verification"]` authority (`RulesPanel` retired, `current` vs `historical` consistent, full `SnapshotIdentity` incl. `git_head` & `ARCHKEEL_ALLOW_BUILD`, system `source_module_element` fixed, `App.tsx` aggregates beyond page 1); no per-page full-repo `_fingerprint()` or 73 MB `json.loads` on hot paths; `init` rollback/resume (`DX-01`); dead legacy schemas/code/`docs/evidence/` pruned. |
| **Pkg R4 — Architecture Complexity Budgets & `Endpoint` Value Objects** | Product 5.0 (`Pkg 5`, `Pkg 6`), `NEW-A4-ENCAP` | Contract / Eval / Report / Shell / Studio | `native/contract`, `native/eval`, `native/report`, `src/archkeel/explorer_{queries,map}.py`, `studio/src/{model,inspector}` | Pkg R2 (deduped ops/types + owner budget thresholds) | **REL (P2)** | Calibrated contract-only complexity budgets (`ops/interface`, `ops/component`, `effective ops/edge`, `required components/component`) with boundary/multi-interface/broad-grant tests; Option A typed `Endpoint` value objects fixing `explorer_map.py` overwrite bug. |
| **Pkg R5 — Governance & Final Product Acceptance** | `AUTH-01`, `REG-AD-GOV`, `NEW-5721-06`, `AD3207-B5`, `AD3207-MANUAL` | OWNER / Studio / Integrator | `.archkeel.json`, `docs/architecture/decisions/ad-{2190,2594,2616,2617,3405,3433}-*.md`, installed 5.0 wheel | Pkg R0–R4 green | **REL (Final)** | Owner formal authorization of 19 root rules (`0` `decided_by: "agent"`) & 4 ADs; `AD3207-B5` `FAILED_AFTER_WRITE` E2E verified; human 10-step `AD-3207` walkthrough on final 5.0 wheel; full hosted `PR gate` GREEN on `#2458 -> main`. |

### Gate history

| Run | Head | Result |
|---|---|---|
| `48050518742` | `757f53b1f` | Failed collectors, reports, CLI/core, PR base checks, and PR gate. |
| `48056392951` | `c8cafa3ae` | Failed collectors, CLI/core, PR base checks, and PR gate; reports passed. |
| `48061303050` | `222a9a35a` | Historical snapshot (superseded). |
| `48101692604` | `2e3debb53` | 7 passed, 5 failed, 1 cancelled (historical). |
| `48237197475` | `444fdfe15` | **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; only `PR base checks` failed (Self-Check FAIL 100 violations / 273 gaps + `docs/rules.md` stale). |
| `48244462173` | `dcf77e3d9` | **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; static checks and `tools/rule_catalog.py` PASSED; ONLY `PR base checks` failed on honest `make self-check` (`84` violations, `194` gaps, `37` waiting rules). |
| `48249026612` | `1ed585ae9` | **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; `PR base checks` failed on identical honest `make self-check`. Authorized under `AD-3433` and merged to `release/5.0` (`8b209adc8`). |
| `48257769197` | `e562e4484` | Batch 1 on `release/5.0`: 7 CLI/core failures + stale `docs/rules.md` (fixed in `a5196090e`). |
| `48263874539` | `a5196090e` | Batch 1 + P0 soundness closure on `release/5.0`: **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; only `PR base checks` failed on honest `make self-check`. |
| `48270861426` | `5721f2518` | Batch 2 on `release/5.0`: **11/12 functional/native/Windows/macOS-arm64 wheel jobs PASSED** (`wheel-e2e` PASSED); `Tests: CLI and core` **FAILED** (1 failure: `test_a_tree_without_a_part_is_a_named_refusal_with_exit_2` from `part.rs:124`); `PR base checks` **FAILED** on honest `make self-check` (`109` violations [`78` windows, `31` shell unused-public], `37` UNKNOWN rules [`194` collection gaps + `2` contract gaps, `3,236` unresolved written sites], `0` cycles found with both cycle rules `UNKNOWN`, hosted `prepare=647.22s / core_seconds=684.50s`). |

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
