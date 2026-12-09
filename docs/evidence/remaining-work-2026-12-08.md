# Remaining work register (2026-12-08; updated 2026-12-09 through `release/5.0` @ `117b331ad`)

## Current verified snapshot (2026-12-09, `release/5.0` at `117b331ad` — P0 Soundness Restored, D4 Canonical Conformance Verified, D3 Re-Verified on Sound Wheel)

Authoritative release branch: `origin/release/5.0` at `117b331ada79e36182374809af3792fa68a91daf` (PR `#2458` -> `main` is the **sole active release PR**). Architecture acceptance is NOT yet granted.

### Candidate Progression (`424400b6c` -> `117b331ad` + held D3 branch `feat/dogfood-reverify` @ `91db66c79`)

5. **Studio Verification Summary Bar + D1 Thin MCP Adapter + W1/W3 (`e317fea7b` -> `944b7c390` -> `410f7dc6a`):**
   - Prominent Verification Summary Bar visible across Explore & Design (`declared_rules_count`, `builtin_checks_count`, `evaluated_rules_count`, `RuleRow.origin`, auto-draining paginated rules).
   - Thin MCP adapter + Contract Writer (`set_type`, `add_rule`, `set_rule`, `remove_rule`, `contract_read`, `rescan` atomic hot-swap + `--system`, bounded `windows` payload `30.9 MB -> 3,463 B`, 24 MCP tools); **Hosted CI Run `48327786762` (`944b7c390`)**: **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASS**.
   - W1 127-rule historical reconciliation completed (see W1 section below); W3 closed Shell `SHELL-PUBLIC-HAS-A-USER` `35 -> 7` (remaining 7 are OD-5 `studio-http` endpoints), `WINDOWS-ACCEPTED` `86 -> 67`, and split `studio/src/application/app.css` into `app.css` + `panels.css` (`<= 500` lines).
   - **W2 regression caught in Hosted CI Run `48370800957` (`410f7dc6a`)**: 66 functional test failures (false-PASS regressions on unread macros / outside-crate routes) caused by overbroad `written_doors_supersede_syntax()` in `native/eval`.
6. **P0 Soundness Recovery & D4 Queryable Architecture Conformance Closure (`d24d4491d` -> `117b331ad`):**
   - `d24d4491d`: Reverted all 8 overbroad `native/eval/src/*.rs` files while preserving the independently valid `rustc-facts` enum type-alias fix (`tools/rustc-facts/src/{written,written_bindings}.rs`). **Hosted CI Run `48376574810` (`d24d4491d`)**: **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASS** (all 66 regressions removed).
   - `8c14786b0` + `c8c9ea280` + `117b331ad`:
     - Closed `CE2`/`CE3` (`DataType::Opaque` + consumer grant emits `S8 member conformity` hold -> `UNKNOWN`, never `PASS`).
     - Closed `CE1` (Rust library crate-root `lib.rs` undeclared `pub` items fail `interface_boundary`, closing AD-608 line 70) and `CE4B` (Python explicit `__all__` on component root package / declared public module fails `interface_boundary`, exempting same-component aliases of already-declared items; fixed `SymbolFact::Alias => EntityKind::Binding` so `__all__` no longer breaks `SIGS`). Honest language boundary: Python modules without `__all__` (`CE4A`) remain governed by cross-component `PrivateImport` checks (AD-504).
     - Published canonical `observed_binding` and `contract_declaration` (`null` when absent — never fabricated) in Core `Finding` (`schema/archkeel-core-frame-2.schema.json`), fixed `SIGS` Rust unmeasured wording + owning `source_component`/`target_component`, unified SQLite finding indexing (`src/archkeel/explorer_finding.py`, `core_explorer_verdict.py`) on canonical `frame.verification.findings` (eliminating competing legacy projection), exposed all undecided rules from `frame.verification.unknown` in `unknowns()`, and surfaced exact `1..100` limit bounds.
   - **HOSTED CI (`48390478696` on `117b331ad`)**: **11/11 completed** functional, native, and Windows jobs **PASS** (`CLI and core`, `Collectors`, `Native collector evidence`, `Native: Rust tests with compiler facts`, `Tests: core scans`, `Tests: native collectors`, `Tests: native impl oracle`, `Tests: reports`, `Tests: self-check and CI`, `Native: Rust checks and dependency policy`, `Windows native type check`; `Native wheel: macOS arm64` cancelled only because `PR base checks` failed fast on honest Self-Check). Self-Check on `117b331ad`: `76` violations (`67` `WINDOWS-ACCEPTED`, `7` `SHELL-PUBLIC-HAS-A-USER`, plus `1` `NATIVE-NEUTRAL-EVAL-NO-PROFILE` and `1` `NATIVE-NO-MODULE-CYCLES` introduced by `8c14786b0`, both already fixed in `91db66c79`), `167` gaps, `36` UNKNOWN rules, `0` files over 500 lines.
   - **LOCAL VERIFIED — Independent D4 Re-Verification on Installed Wheel `117b331ad`** (`archkeel-4.0.2.dev3154+g117b331ad-py3-none-macosx_11_0_arm64.whl`): **ZERO false `PASS`** across all 6 conformance classes in Python & Rust + `CE1`, `CE2`, `CE3`, `CE4A`, `CE4B`; **7/7 scans** showed **100% verbatim equality** across all 22 canonical fields between MCP `findings()`, MCP `verification()`, Studio HTTP `/api/v1/findings`, Studio HTTP `/api/v1/verification`, and `unknowns()`. **1 newly uncovered edge case**: Rust inline private `mod internal_inline { pub fn helper_inline() }` in `lib.rs` (`02b_ce1_inline_private_mod`) falsely triggers `BOUNDARY` because `native/model/src/published_items.rs:fields()` checks only `parent.is_none()` without excluding inline-module segments in `qualified_name` (5-line fix ready).
7. **Held D3 Full-System Dogfooding Re-Verification on Sound `117b331ad` Wheel (`feat/dogfood-reverify` in `/private/tmp/ak-dogfood-reverify`, NOT merged to `release/5.0`):**
   - `COMMIT_1` (`055371bbd`, frozen target contract, cherry-pick of `f1064df7e`): `REV_FROZEN = 3e5e913391618fac4e5324100fbf90cd8e1bc705e17cae4b1f461d4fc68c64f9`.
   - `COMMIT_2` (`91db66c79`, Rust refactor of `native-model`/`native-eval` + consumers + fixes for the 3 dogfooding catches exposed by `117b331ad`): `git diff 055371bbd..91db66c79 -- '*.archkeel.json' '**/.archkeel.json'` is **EMPTY**; all `.rs` files `<= 500` lines; `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and 731 Rust tests across `facts`/`contract`/`model`/`eval`/`report`/`core` **PASS (0 failed)**.
   - **BEFORE (`055371bbd`) -> AFTER (`91db66c79`)** via identical installed `117b331ad` wheel (`ARCHKEEL_ALLOW_BUILD=1`, `--system`):
     - Total findings: **`243 -> 70`** (`-173`, `-71.2%`); `FAIL` rules **`5 -> 2`** (`PASS=3`, `CONDITIONAL_PASS=0`, `FAIL=2`, `UNKNOWN=62`).
     - `REQUIRES`: **`80 -> 0`**; `INTERFACE-BOUNDARY` cross-component: **`80 -> 0`**; `INTERFACE-BOUNDARY` crate-root (`CE1`): **`14 -> 3`** (`native-model`/`native-eval`/`native-collect`/`native-contract`/`native-report`/`native-core` all `0`; 3 genuine crate-root `pub` leaks remain outside `native-model`/`native-eval`: `native/python/src/lib.rs:69 compressed_reply`, `native/rust/src/lib.rs:73 encoded_reply`, `native/store/src/lib.rs:92 Sealed`); `NATIVE-NEUTRAL-EVAL-NO-PROFILE`: **`1 -> 0`** (fixed by moving `display_name` onto `AnalysisCapabilities`); `NATIVE-NO-MODULE-CYCLES`: **`1 -> 0`** (fixed `violation_refs.rs` cycle); `NATIVE/SHELL/STUDIO-FILE-SIZE`: all **`PASS` (0)**; `WINDOWS-ACCEPTED`: `67` unchanged (49 generated AJV + 18 Python shell).
     - **Root cause of `STUDIO-LAYER-ORDER` tree-wide `UNKNOWN` blocker diagnosed**: All 12 Studio child components declare `layer`, but `studio/src/api/.archkeel.json` declares cross-part `requires: [{ component: "shell" }]`; `native/eval/src/selection.rs:layer_components` expands selected components to `requires` targets, pulling `shell` (`layer: None`) into `STUDIO-LAYER-ORDER` and emitting a tree-wide `Cause::LayerMetadata("STUDIO-LAYER-ORDER")` hold across all 62 `UNKNOWN` rules.

### Earlier Candidate Progression (`5721f2518` -> `424400b6c`)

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
   - Fixed and pushed all 3 CI issues from Run `48308007835` plus 2 wheel-acceptance UX fixes (`liveRevision` regex + `Changes` Save button). **HOSTED CI confirmation on `424400b6c` is pending.**

### Verification Ledger (LOCAL VERIFIED vs HOSTED CI vs PENDING OWNER AUTHORIZATION)

| Scope | Status | Verified evidence |
|---|---|---|
| **LOCAL VERIFIED** | **PASS (for R0/R1/R2-Native/R3/P1/P2)** | `cc5a0fd1e` diagnostic wheel E2E (Discover->Enforce; 4 bugs found and closed in `2a3e18861`/`358b25b2c`); `69acf84dc` native self-check closure (`REQUIRES=0`, `EXTERNAL-COMPLETE=0`, `NATIVE-NO-MODULE-CYCLES=0`, `NATIVE-FILE-SIZE=PASS`, `LAYERS=PASS`, Rust `WINDOWS-ACCEPTED 4 -> 0`, `duplicate-module 16 -> 0`, `closure_call 1 -> 0`); semantic differential (`111 -> 106` findings, `196 -> 171` gaps, `43 -> 44` rules: `4 PASS / 2 FAIL / 38 UNKNOWN`); shared Cargo target speedup (`~201s` cold / `73s` warm); semantic projection (`native-core->native-facts 3/192`, `shell->native-core 4/5`, `api->shell 7/0`); installed-wheel Studio+MCP acceptance **9/9 PASS** on `69acf84dc` wheel (`8a36765d...fca30`). |
| **HOSTED CI** | **PARTIAL / PENDING `424400b6c` RUN** | `48289177298` (`cc5a0fd1e`): **12/12** functional/native/Windows/macOS-arm64 wheel jobs **PASS**; Self-Check red (`111` violations, `36` UNKNOWN, `196` gaps, `prepare=714.60s / core=754.04s`). `48308007835` (`69acf84dc`): `wheel-e2e / Native wheel: macOS arm64` + all 7 native/collector jobs **PASS**; 3 small CI issues surfaced and fixed in `424400b6c` (hosted CI result for `424400b6c` not yet recorded). `PR base checks` remains honestly red on remaining `106` Python/TS Self-Check findings (`AD-2260`). |
| **PENDING OWNER AUTHORIZATION** | **BLOCKING RELEASE (`#2458`)** | Formal human Git review required for: **19 root rules** (`AUTH-01`), **4 merged ADs** (`AD-2190`, `AD-2594`, `AD-2616`, `AD-2617`, `REG-AD-GOV`, plus `AD-3433`/`AD-3405` doc status updates), new **`EXTERNAL-RUSTIX`** (`allowed_sources: ["native.archkeel_collect"]`, Unix `O_NOFOLLOW` traversal in `repository_directory_unix.rs`, `decided_by: "agent"`), and new **OD-5 cross-process `requires`** (`shell -> native-core`, `api -> shell`, `decided_by: "agent"`). |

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
  - Run `48308007835` CI issues fixed in `424400b6c` (Windows `repository_tests.rs`/`repository_root.rs`, `VerificationPanel.tsx` single-file `changed:` text, AD-3429 `archkeel-facts-11/13.schema.json` + `test_shipped_skills.py` `contract` parser; awaiting hosted CI run confirmation).

### Remaining Open Release Items (for `#2458 -> main`)

1. **PENDING OWNER AUTHORIZATION (Formal Human Git Review):**
   - **19 root rules** (`AUTH-01`, `decided_by: "agent"`).
   - **4 merged ADs** (`AD-2190`, `AD-2594`, `AD-2616`, `AD-2617`, `REG-AD-GOV`; plus `AD-3433`/`AD-3405` status text updates).
   - **New `EXTERNAL-RUSTIX`** (`allowed_sources: ["native.archkeel_collect"]`, Unix `O_NOFOLLOW` traversal in `repository_directory_unix.rs`, `decided_by: "agent"`).
   - **New OD-5 cross-process `requires`** (`shell -> native-core`, `api -> shell`, `decided_by: "agent"`).
2. **Remaining `106` Self-Check Violations (`0` Native violations; Python / TypeScript only; `AD-2260`):**
   - **`WINDOWS-ACCEPTED: FAIL` (`71` unapproved windows, Python/TS only — down from `79 -> 71`; Rust `4 -> 0`):** AJV-generated TypeScript validators + refactorable Python/Studio state writes / `sqlite3.Row`.
   - **`SHELL-PUBLIC-HAS-A-USER: FAIL` (`35` Python violations — up from `31 -> 35`):** `src/archkeel/` flat 1-node `shell` contract vs bounded sub-components (`cli`, `shared-query`, `mcp`).
   - **`38 UNKNOWN` rules (`171` `collection_gaps`, down from `196 -> 171`):** includes `NATIVE-NO-MODULE-CYCLES` (`FAIL -> UNKNOWN`, `0` cycles found) + new `EXTERNAL-RUSTIX` (`decided_by: "agent"`).
3. **Dogfooding Interface-First Refactoring (`ARC-01`, `ARC-02`):**
   - Complete interface-first cleanup on `native-model`, `native-eval`, and any verified MCP transport gaps.
4. **Hosted CI & Final Product Acceptance Gates:**
   - Hosted CI verification of `424400b6c882217077d6b2f1a8a6f24a837bc513`.
   - `AD3207-B5` (`FAILED_AFTER_WRITE` E2E), `AD3207-MANUAL` (10-step human walkthrough on final 5.0 wheel), and green hosted `PR gate` on `#2458 -> main`.
5. **Deferred Post-Interface-Closure Packages:**
   - **Endpoint value objects (Option A)** (fixes flat endpoint overwrite cleanly after interface inventory closure).
   - **Architecture Complexity Budgets (`OD-6`)** (hypotheses calibrated only after the semantic interface inventory is complete).

### Consolidated release packages (`#2458 -> main`, updated at `424400b6c`)

Active 5.0 release condition on `main`: **[AD-2260]** (`0 FAIL`, `0 UNKNOWN`, every window approved, no trusted-base comparison) + non-superseded complete-system-frame integrity checks of **[AD-991]** + passing `PR gate`. Superseded decisions **AD-1980** and **AD-2030** remain superseded.

| # / Package | Finding IDs / Scope | Owner | Status | Gate | Acceptance evidence |
|---|---|---|---|---|---|
| **Cutover gate** | `CI-04`, `AUTH-01`, `AD-3433` | OWNER | **DONE (`8b209adc8`)** | Merged | `#2458` sole active release PR (`AD-3433` doc status update remains in R5). |
| **Pkg R0 — P0 Soundness & CI Regression Closure** | `P0-1`/`NEW-5721-01`, `P0-2`, `P0-3`, `REV-TS-REFL` | Core / Collect / Eval / TS | **DONE (`cc5a0fd1e`)** | **HOSTED CI PASS** | Hosted `48289177298` **12/12 PASS**; all 4 false-PASS probes closed; `test_a_tree_without_a_part_is_a_named_refusal_with_exit_2` green. |
| **Pkg R1 — Batch 2 Architecture Drift & Production Timings** | `NEW-5721-02..05`, `F-A2-01..03`, shared Cargo target | Collect / Core / Dart / Shell | **DONE (`cc5a0fd1e` + `2a3e18861`)** | **LOCAL VERIFIED / HOSTED `48289177298`** | `ThreadCounter` removed; manifest detection unified; optional-TOML routing & prod `prepare` breakdown landed; cold `~201s` / warm `73s`. |
| **Pkg R2-Native & P1/P2 Studio Workflow** | Native Self-Check (`REQUIRES=0`, `EXTERNAL-COMPLETE=0`, `0` cycles, Rust windows `4 -> 0`, `outside_module_tree`, `missing_module_binding`), `MEA-01`, `DX-01`, `STD-01`, `STD-02`, 4 diagnostic E2E bugs, Run `48308007835` CI fixes | Core / Collect / Eval / Shell / Studio | **DONE (`69acf84dc` + `424400b6c`)** | **LOCAL VERIFIED (9/9 wheel PASS); HOSTED CI PENDING `424400b6c`** | All native violations closed; semantic projection (`through`/`granted_operations`/`type_bindings`) live; 9/9 installed-wheel Studio+MCP acceptance PASS; 3 CI issues + 2 UX fixes pushed in `424400b6c`. |
| **Pkg R2-Remaining — Python/TS Self-Check & Dogfooding Interface-First** | `CI-04` (`71` Python/TS `WINDOWS-ACCEPTED`, `35` `SHELL-PUBLIC-HAS-A-USER`, `38` UNKNOWN / `171` gaps), `ARC-01`, `ARC-02` (`native-model`, `native-eval`, verified MCP transport gaps), `SIM-01`, `REG-STUDIO-SELF` | Shell / Studio / Model / Eval | **OPEN** | **REL (P1)** | Close remaining `106` Python/TS violations & `38` UNKNOWN rules under `AD-2260`; complete interface-first refactoring on `native-model`, `native-eval`, and verified MCP transport gaps. |
| **Pkg R4 — Deferred Post-Interface-Closure** | Endpoint value objects (Option A), Architecture Complexity Budgets (`OD-6`) | Contract / Eval / Report / Shell / Studio | **DEFERRED (Post-Interface-Closure)** | **REL (P2 / Post-Inventory)** | Calibrate `OD-6` budget hypotheses only after semantic interface inventory is complete; land Option A typed `Endpoint` value objects. |
| **Pkg R5 — Governance & Final Product Acceptance** | `AUTH-01` (19 root rules + `EXTERNAL-RUSTIX` + OD-5 `requires`), `REG-AD-GOV` (`AD-2190`, `AD-2594`, `AD-2616`, `AD-2617`, `AD-3433`/`AD-3405`), `AD3207-B5`, `AD3207-MANUAL` | OWNER / Studio / Integrator | **PENDING OWNER AUTHORIZATION** | **REL (Final)** | Formal human Git review authorization (`0` `decided_by: "agent"`); `AD3207-B5` `FAILED_AFTER_WRITE` E2E; human 10-step `AD-3207` walkthrough on final 5.0 wheel; green hosted `PR gate` on `#2458 -> main`. |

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
| `48270861426` | `5721f2518` | Batch 2 on `release/5.0` (8-agent review baseline): **11/12 functional/native/Windows/macOS-arm64 wheel jobs PASSED** (`wheel-e2e` PASSED); `Tests: CLI and core` **FAILED** (1 failure: `test_a_tree_without_a_part_is_a_named_refusal_with_exit_2` from `part.rs:124`); `PR base checks` **FAILED** on honest `make self-check` (`109` violations [`78` windows, `31` shell unused-public], `37` UNKNOWN rules [`194` collection gaps + `2` contract gaps], hosted `prepare=647.22s / core_seconds=684.50s`). |
| `48289177298` | `cc5a0fd1e` | R0 + R1 milestone on `release/5.0`: **12/12 functional, native Rust, Windows, and macOS-arm64 wheel E2E jobs PASSED**; `PR base checks` failed on honest Self-Check (`111` violations, `36` UNKNOWN, `196` gaps, `prepare=714.60s / core=754.04s`). Diagnostic installed-wheel E2E passed locally (4 product bugs surfaced and closed in `2a3e18861`/`358b25b2c`). |
| `48308007835` | `69acf84dc` | R2 + R3 + P1/P2 Studio Workflow on `release/5.0`: **`wheel-e2e / Native wheel: macOS arm64` + all 7 native/collector jobs PASSED**; surfaced 3 small CI issues (Windows `repository_tests.rs`/`repository_root.rs`, `VerificationPanel.tsx` single-file `changed:` text, AD-3429 `archkeel-facts-11/13.schema.json` + `test_shipped_skills.py` `contract` parser). Locally verified 0 Native Self-Check violations (`106` Python/TS findings, `38` UNKNOWN, `171` gaps) and **9/9 PASS** installed-wheel Studio+MCP acceptance. |
| *pending* | `424400b6c` | Pushed fixes for all 3 Run `48308007835` CI issues + 2 wheel-acceptance UX fixes (`liveRevision` regex + `Changes` Save button). Hosted CI verification pending. |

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
