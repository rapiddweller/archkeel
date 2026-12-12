# AD-3433: Controlled internal cutover integration of PR #2527 into release/5.0

**Status.** Proposed for explicit owner authorization via Git review (not yet authorized). Applies only to the one
internal cutover merge of pull request `#2527` (`cutover/v6`) into `release/5.0`. Does not change
[AD-2260](ad-2260-doors-and-windows-the-one-model.md) verdict semantics,
[AD-1270](ad-1270-the-merge-tools-are-deleted-and-github-enforces-the-pr-gate.md) or
[AD-2240](ad-2240-restore-automatic-ci.md) branch protection on `main`, or the active 5.0 release condition on `main`.

## Context

Pull request `#2527` completes the hard cutover from marker-5 contracts, the M0 bridge, and the legacy HTML report to
one v6 `.archkeel.json` contract tree, one Contract Writer, one ownership authority, one evaluation authority, and the
Studio UI backed by Shared Query.

### Reviewed candidate and verification baseline

- **Candidate code SHA:** `dcf77e3d959d0d89b842bcd2500ab17c16848e83` (followed only by this governance record
  reconciliation; zero source, contract, or workflow edits).
- **Contract revision:** `61dceb0285db438a15c13d30466902465337fe3299bc012068db5b42a9e3ef9e` (`contract_digest`:
  `ae1c1eb3b09c952dd24a919c9d3b3d1c62b618796aa45056685348c98c811f30`).
- **Hosted PR gate (`48244462173` on `dcf77e3d9`):** all 12 functional, native Rust, Windows type-check, and
  macOS-arm64 installed-wheel E2E jobs **PASSED**; static checks (`make ci-pr-static pr-native-lint`) and the rule
  catalog check (`tools/rule_catalog.py`) **PASSED**.
- **Merge-tree check (`git merge-tree --write-tree origin/release/5.0 HEAD`):** clean (zero conflicts against
  `origin/release/5.0` at `a81e14601`).
- **Core structural rules (`PASS`):** `LAYERS`, `NATIVE-FILE-SIZE` (`0` files over 500 lines), `SHELL-FILE-SIZE` (`0`
  files over 500 lines), `SHELL-ASSIGNMENT-COMPLETE`, and `0` `REQUIRES` crossings.

### Bound residual findings and limitations on `dcf77e3d9`

Both local and hosted `make self-check` agree bit-for-bit (`system FAIL`, exit `1`; `84` violations, `194` gaps across
`39` causes, `3,151` unresolved written compiler sites, `37` rules waiting at `UNKNOWN`):

| Finding group | Count | Exact identity / locations | Owner | Release acceptance criterion (`#2458` -> `main`) |
|---|---|---|---|---|
| Rust parent-child facade/re-export cycles (`NATIVE-NO-MODULE-CYCLES`) | 6 | `archkeel_collect` (9, `native/collect/src/lib.rs:290`), `archkeel_model.graph` (3, `native/model/src/graph/profiles.rs:190`), `archkeel_contract` (43, `native/contract/src/graph_check.rs:249`), `archkeel_core.scan` (2, `native/core/src/scan_parts.rs:14`), `archkeel_python_collector.survey.uses` (5, `native/python/src/survey/uses_own_state.rs:39`), `archkeel_model` (6, `native/model/src/component_cycles.rs:87`) | Compiler / Model | Deterministic re-export resolution distinguishing containment and facades from genuine mutual semantic cycles (no global `lib.rs`/`mod.rs` ignore), with positive/negative controls; rule `PASS`. |
| Generated AJV validator windows (`WINDOWS-ACCEPTED`) | 49 | `studio/src/design-interface/contract-validate.ts:3` (39), `studio/src/api/map-page-validate.ts:3` (10) | OWNER / Studio / Contract | Explicit owner-authorized verification scope for reproducibly generated validators (pinned generator, authoritative schemas, reproducible output, no manual edits, full import/boundary checks preserved, visible limitation — no AJV heuristics or blanket approvals). |
| Stateful Python own-state windows (`WINDOWS-ACCEPTED`, accepted limit KL-3) | 25 | `core_explorer_http.py` (11), `core_explorer_runs.py` (5), `explorer_map.py` (4), `core_arguments.py:81` (1), `core_contract.py:111` (1), `core_json.py:47` (1), `core_target.py:149` (1), `explorer_store.py:90` (1) | Shell / OWNER | Individual named owner approvals for uniquely identified legitimate stateful operations under AD-2260. |
| Studio React `useRef` window (`WINDOWS-ACCEPTED`) | 1 | `studio/src/application/useContractDraft.ts:31` | Studio / OWNER | Individual named owner approval for the uniquely identified React ref operation. |
| Rust test-feature `thread_local!` windows (`WINDOWS-ACCEPTED`) | 3 | `native/contract/src/contract.rs:17`, `native/eval/src/construct_match.rs:28`, `native/eval/src/lib.rs:254` | Compiler / Core | Separate test-feature instrumentation from production self-check measurement without hiding production windows. |
| Waiting `UNKNOWN` rules (evidence holds) | 37 rules / 194 gaps / 3,151 written sites | Native whole-scan gaps (`cfg_attr`, internal `macro_rules!`, `thread_local!`, `#[schemars(!default)]`), 2 `sys.path` gaps (`fixtures/K-python-realworld/app/db/migrations/env.py:8`, `tools/select_areas.py:21`), `3,151` unresolved written compiler sites, `unused_public` undecided | Eval / Compiler | Rule-specific minimal evidence scoping in Eval (`native/eval/src/limits.rs`) and deterministic producer fixes only where required evidence is genuinely defective, verified with multi-language controls; `0 UNKNOWN` on self-check without speculative analysis. |
| Root-rule authorization (`decided_by: "agent"`) | 19 rules | `.archkeel.json` (`LAYERS`, `EXTERNAL-COMPLETE`, 13 parser/collector rules, `EXTERNAL-SHA2`, `SERDE`, `SCHEMARS`, `SERDE-JSON`; intent rationales reviewed 2026-12-09) | OWNER | Formal owner authorization via protected Git review updating `decided_by` (never simulated by an agent). |

Requiring arbitrary software patterns to become fully analyzable before consolidating `cutover/v6` into `release/5.0`
would either stall branch consolidation indefinitely or create pressure to weaken the analyzer with speculative
heuristics or blanket approvals—which AD-2260 explicitly forbids.

## Decision

1. **Bounded scope (internal cutover only).** Upon explicit owner authorization in Git review of pull request `#2527`,
   `#2527` (`cutover/v6`) may be merged into `release/5.0` while `PR base checks` reports the honest `FAIL` verdict of
   `make self-check`, provided every condition below holds on the exact merged commit SHA:
   - All 12 functional, native Rust, Windows type-check, and macOS-arm64 installed-wheel E2E jobs pass.
   - Static checks (`make lint typecheck`), Rust checks and dependency policy (`make native-check`), and the rule
     catalog check (`tools/rule_catalog.py`) pass.
   - `PR base checks` fails **only** on the documented `make self-check` verdict (`FAIL`, exit `1`) matching the bound
     residual counts above, with zero unexpected regressions.
   - The merge tree against `origin/release/5.0` is verified clean.
   - All bound residual findings, owners, and release acceptance criteria remain recorded in this decision and in the
     single remaining-work register (`evidence/register-5-0:docs/evidence/remaining-work-2026-12-08.md`).
2. **No weakening of ArchKeel or `main` branch protection.**
   - `make self-check` and `tools/self_check_gate.py` remain strict: `FAIL` stays `FAIL`, `UNKNOWN` stays `UNKNOWN`,
     and the gate exit code stays `1`.
   - No branch protection on `main` is bypassed, no required check on `main` is disabled, and no blanket approval or
     generator-specific collector heuristic is introduced.
   - After `#2527` merges into `release/5.0`, `#2458` (`release/5.0` -> `main`) becomes the sole active release pull
     request.
3. **Reconciled release acceptance for `#2458` -> `main` and 5.0.0.**
   - The binding release condition for merging `release/5.0` into `main` and publishing 5.0.0 is
     **[AD-2260](ad-2260-doors-and-windows-the-one-model.md)**: `0 FAIL`, `0 UNKNOWN`, every window approved, and no
     comparison against a trusted base, together with the non-superseded complete-system-frame integrity checks of
     [AD-991](ad-991-final-5-0-requires-the-complete-system-frame.md) (candidate wheel bound to commit, contract
     revision, core binary, complete rule set, and visible premises) and a passing required `PR gate` on `main`.
   - Superseded release decisions **[AD-1980](ad-1980-the-final-gate-binds-two-release-frames.md)** (the old two-frame
     approval gate with DATAMIMIC CE) and
     **[AD-2030](ad-2030-the-final-release-keeps-the-window-inventory-and-rejects-new-windows.md)** (release condition A
     and trusted-base window-inventory ratchet) remain **superseded and deleted** under AD-2260 and are **not** restored
     by this decision.
   - The remaining release work executes on `release/5.0` (`#2458`) in six bounded packages (no new long-lived
     integration branch):
     1. Soundness and identity integrity (incl. remaining 6 Rust facade cycles, 78 runtime windows, 19 root-rule
        authorizations, and MCP/Studio identity parity).
     2. Minimal evidence requirements per rule (closing the 37 `UNKNOWN` rules without speculative analysis).
     3. Single-run preparation and removal of repeated processing (system-run timing evidence, one contract tree per
        system run, measure repository facts once, simplified Explorer snapshot/freshness, single Studio verification
        fetch).
     4. Optional `archkeel.toml` (decoupled system parts and single effective configuration resolver).
     5. Architecture Complexity Budgets (contract-only rules in `.archkeel.json`).
     6. `Endpoint` value-object refactoring (Option A) and remaining Studio/DX acceptance (`MEA-01`, `DX-01`,
        `native-model` `serde_json` cleanup).

## Consequences

- `cutover/v6` consolidates cleanly into `release/5.0`, leaving `#2458` as the single release pull request.
- Every residual finding stays honest, bound to its exact candidate and owner, and enforced on `main`.
- This decision expires automatically once `#2527` is merged into `release/5.0`; it grants no exception for any other
  pull request or for `main`.
