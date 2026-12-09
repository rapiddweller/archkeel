# AD-3433: Controlled internal cutover integration of PR #2527 into release/5.0

**Status.** Proposed for explicit owner authorization via Git review (not yet authorized). Applies only to the one
internal cutover merge of pull request `#2527` (`cutover/v6`) into `release/5.0`. Does not change
[AD-2260](ad-2260-doors-and-windows-the-one-model.md) verdict semantics,
[AD-1270](ad-1270-the-merge-tools-are-deleted-and-github-enforces-the-pr-gate.md) or
[AD-2240](ad-2240-restore-automatic-ci.md) branch protection on `main`, or
[AD-991](ad-991-final-5-0-requires-the-complete-system-frame.md) release acceptance for `main` and 5.0.0.

## Context

Pull request `#2527` completes the hard cutover from marker-5 contracts, the M0 bridge, and the legacy HTML report to
one v6 `.archkeel.json` contract tree, one Contract Writer, one ownership authority, one evaluation authority, and the
Studio UI backed by Shared Query.

All 12 functional, native Rust, Windows type-check, and macOS-arm64 installed-wheel E2E jobs pass on the cutover
candidate, and the core structural rules (`LAYERS`, `NATIVE-FILE-SIZE`, `SHELL-FILE-SIZE`, `SHELL-ASSIGNMENT-COMPLETE`)
pass with `0` files over 500 lines and `0` `REQUIRES` violations.

The full-system `make self-check` gate remains strictly `FAIL` (`exit 1`) because ArchKeel refuses to hide unresolved
measurement limits or unapproved operations:

- **6 Rust parent-child facade/re-export cycles** (`NATIVE-NO-MODULE-CYCLES`, after removing all peer-module cycles and
  the FACTS 4-step cycle): `archkeel_collect` (9), `archkeel_model.graph` (3), `archkeel_contract` (43),
  `archkeel_core.scan` (2), `archkeel_python_collector.survey.uses` (5), `archkeel_model` (6).
- **78 unapproved runtime windows** (`WINDOWS-ACCEPTED`, down from 446 -> 93 -> 78 after removing 15 mutable Python
  DTO windows):
  - `49` in reproducibly generated AJV TypeScript validators (`studio/src/design-interface/contract-validate.ts:3`,
    `studio/src/api/map-page-validate.ts:3`),
  - `25` legitimate stateful Python own-state writes under accepted limit KL-3 (`core_explorer_http.py`,
    `core_explorer_runs.py`, `explorer_map.py`, `core_arguments.py:81`, `core_contract.py:111`, `core_json.py:47`,
    `core_target.py:149`, `explorer_store.py:90`),
  - `1` legitimate React `useRef` write (`studio/src/application/useContractDraft.ts:31`),
  - `3` Rust test-feature `thread_local!` sites (`native/contract/src/contract.rs:17`,
    `native/eval/src/construct_match.rs:28`, `native/eval/src/lib.rs:254`).
- **37 rules at `UNKNOWN`** (`194` gaps, `3,151` unresolved written compiler-binding sites across the native workspace,
  including `2,768` `missing_compiler_binding` and `139` `generic_or_virtual`).

Requiring arbitrary software patterns to become fully analyzable before consolidating `cutover/v6` into `release/5.0`
would either stall branch consolidation indefinitely or create pressure to weaken the analyzer with speculative heuristics
or blanket approvals—which AD-2260 explicitly forbids.

## Decision

1. **Bounded scope.** Upon explicit owner authorization in Git review of pull request `#2527`, `#2527` (`cutover/v6`)
   may be merged into `release/5.0` even though `PR base checks` reports the honest `FAIL` verdict of `make self-check`,
   provided every condition below holds on the exact merged commit SHA:
   - All 12 functional, native Rust, Windows type-check, and macOS-arm64 installed-wheel E2E jobs in the hosted PR gate
     pass.
   - Static checks (`make lint typecheck`), Rust formatting/clippy/dependency policy (`make native-check`), and the rule
     catalog check (`tools/rule_catalog.py`) pass.
   - `PR base checks` fails **only** on the documented `make self-check` verdict (`FAIL`, exit 1) with no unexpected
     regression in violations, cycles, file sizes, or `REQUIRES` crossings.
   - All residual violations (`6` cycles, `78` windows), evidence gaps (`194`), `37` `UNKNOWN` rules, and `19` root-rule
     authorization items are recorded with exact identity, cause, owner, and release acceptance criterion in the single
     remaining-work register (`evidence/register-5-0:docs/evidence/remaining-work-2026-12-08.md`).
2. **No weakening of ArchKeel or `main`.**
   - `make self-check` and `tools/self_check_gate.py` stay strict: `FAIL` stays `FAIL`, `UNKNOWN` stays `UNKNOWN`, and
     the gate exit code stays `1`.
   - No required check on `main` is disabled, no branch protection is bypassed, and no blanket approval or
     generator-specific collector heuristic is introduced.
   - After `#2527` merges, `#2458` (`release/5.0` -> `main`) becomes the sole active release pull request.
3. **Mandatory release acceptance on `#2458` before `main` and 5.0.0.**
   Merging `release/5.0` into `main` (and tagging 5.0.0) retains the full [AD-2260](ad-2260-doors-and-windows-the-one-model.md)
   and [AD-991](ad-991-final-5-0-requires-the-complete-system-frame.md) gate (`0 FAIL`, `0 UNKNOWN`, passing `PR gate`),
   and carries the bounded release-closure packages:
   - Formal owner authorization of the 19 root rules (already intent-reviewed; `decided_by` updated only through owner
     authorization).
   - Deterministic Rust re-export facade cycle semantics (distinguishing containment and re-exports from genuine mutual
     semantic dependencies, without globally ignoring `lib.rs` or `mod.rs`).
   - Explicit owner-authorized verification scope for reproducibly generated AJV validators (pinned generator,
     authoritative input schemas, reproducible output, no manual edits, full import/boundary checking preserved, and
     visible limitation in verification output—no collector heuristics or blanket approvals), plus individual named
     approvals for the uniquely identified legitimate Python/React stateful operations and separation of Rust
     test-feature instrumentation from production measurement.
   - Rule-specific minimal evidence scoping for the remaining `UNKNOWN` holds without speculative analysis.
   - Architecture Complexity Budgets, optional `archkeel.toml`, `Endpoint` value-object refactoring (Option A),
     `native-model` `serde_json` cleanup in `symbols::parse`, and remaining Studio acceptance items.

## Consequences

- `cutover/v6` consolidates cleanly into `release/5.0`, leaving `#2458` as the single release pull request.
- Every residual architectural finding stays honest, visible, and tracked under strict `main` enforcement.
- This decision expires automatically once `#2527` is merged into `release/5.0`; it grants no exception for any other
  pull request or for `main`.
