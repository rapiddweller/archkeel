# Frame fields `contract_digest` and `contract_revision` (2026-12-08)

**What each covers.** `contract_digest` is the SHA-256 of the root node file bytes (`native/core/src/dual_run.rs`,
`input.bytes`). A change in a child node file does not change it. `contract_revision` is the digest of the existing
`ContractRevision` of the whole tree: every node file path and its content (`native/contract/src/policy/revision.rs`).
The verification names the contract by `contract_revision` (`revision.contract_digest` in the verification result).

**Why two fields exist.** The shell binds the frame to the file it sent by `contract_digest`
(`src/archkeel/cli/core_binding.py:236`). It also requires `self_test.collect.contract_files[reference]` to equal that
value (`:243`). In a system run the reference is the system document (AD-616), not a node file.

**The alternative.** Let `contract_digest` cover the tree and move the root-file check to
`self_test.collect.contract_files[reference]`, which the frame already carries. This removes one field and adds none.
It changes the meaning of an existing public field for every consumer (`core_explorer.py:111`, the story and verdict
snapshots), and it changes the system-document binding. Fixtures that read `contract_digest` as a file digest
(`tests/test_cli_release_system.py:51`) change too.

**Recommendation.**
1. Keep two fields for this candidate: the change is additive and no consumer changes its reading.
2. The cost is one required frame field (+8 schema lines) and a review of it.
3. The alternative is smaller in fields but larger in risk: two binding paths and every digest reader change together.
4. After the release, move to one field if the owner wants one name; it needs one coordinated shell and consumer change.
5. Either way, the Writer's revision has an extra `:layout` suffix that the frame does not carry (decision open).

## Approved design (principal architect) and the three identities

| Identity | Field | Covers |
|---|---|---|
| Input file | `contract_digest` | The SHA-256 of the root node file (or the system document) that the shell sent. The shell binds the frame to it. |
| Architecture | `contract_revision` | The `ContractRevision` digest of the complete contract tree that the run evaluated. The layout file is not in it. |
| Layout | none in the frame | The `.archkeel.layout.json` placement. The Writer joins it to the architecture revision as `tree:layout`. |

Contract owns the one calculation (`ContractRevision`). The Core copies the digest of the tree it read for the scan. No
other hashing of the contract exists in Python, TypeScript or the shell: `core_binding.py:236` hashes the root FILE
only (identity 1), and `core_explorer_identity.py:91` hashes the project configuration and the binary into the
snapshot cache key (it is not a contract revision). Studio shows prefixes of the revision in `App.tsx:110,114`,
`ChangesView.tsx:7`, `ContractEditor.tsx:70,74,98` and `VerificationPanel.tsx:120,126` (display only; the Studio owner
checks that no comparison uses them).

## Public schema diff for the independent reviewer (`schema/archkeel-core-frame-2.schema.json`)

Two changes in the frame schema, both in the verification frame form:

1. The frame gets the required string `contract_revision` (identity 2), and `contract_digest` (identity 1) gets a
   description.
2. The block `verification.revision` renames its field `contract_digest` to `contract_revision` (property and
   required entry). It carried the tree revision under a name that means the root file at the top level. One name now
   has one meaning. `verification.revision` carries no file digest.

This second change differs from the earlier reviewed diff (a56649911). No other form, property or requirement changes.
Consumers: Studio reads `frame.verification.revision.contract_revision` (the revision the verification evaluated).

## Kind of change

This is a **frame schema change**: one required field in the verification frame (`schema/archkeel-core-frame-2.schema.json`).
It is **not** a contract-grammar change. The AD-3405 freeze concerns the contract grammar
(`schema/archkeel-contract-6.schema.json`), which this change does not touch. No grammar amendment is involved.

There is no backward compatibility, by design. The shell checks every frame against the frame schema
(`src/archkeel/cli/core_schema.py`, `check_frame`). An old Core frame without `contract_revision` is refused by the new
shell. A saved frame reader tolerates the absent field (independent review).

## A change of the tree during a scan: NOT TESTED

I did not write a test. A deterministic test needs a hook between the tree read and the end of the scan, in the Core or a
collector. None exists, and a sleeping fixture is not deterministic. The argument rests on the code:

1. The scan reads the tree once. `native/core/src/scan_contracts.rs:114` calls `contract::directory_tree`, which
   assembles the tree and takes its `ContractRevision` from the bytes read in that assembly
   (`native/contract/src/policy/directory_tree.rs:89`). The Writer path does the same under one lock
   (`native/core/src/contract_operation.rs:54-59`).
2. The Core installs that tree (`Usable.revision`) and publishes its digest. It does not read the node files again for
   the frame.
3. A node file that changes after the request started is refused by the shell: `_bind_inside` in
   `src/archkeel/cli/core_binding.py` re-reads each nested node file and rejects a write after the request start.
   This second guard is also not tested here.

A following scan reads the new tree and shows the new revision. This follows from points 1 and 2 and the three tests of
this note (child edit, layout edit, Writer equality).

## Follow-up delta `a56649911..0b898d93e`

- **CONFIRMED:** `schema/archkeel-core-frame-2.schema.json` (`$defs.Revision`) carries `contract_revision` in both `properties` and `required` (lines 16500-16511), and does not contain `contract_digest`.
- **CONFIRMED:** `git grep -n -E 'revision\.contract_digest|revision\[.contract_digest' -- src studio tests` finds no old-name consumer on `cutover/harness-rev-1` at `0b898d93e`.
- **CONFIRMED:** committed schema byte-equality tests in `native`:
  - `cd native && cargo test --locked -p archkeel-core the_committed_` — 4 passed, 0 failed (194 filtered out).
  - `cd native && cargo test --locked -p archkeel-facts the_committed_` — 2 passed, 0 failed (57 filtered out).
- **CONFIRMED (with expected branch-lag failures):** after `make core` (`Finished release profile [optimized]`):
  - `uv run --locked pytest -q tests/test_cli_contract_revision_covers_nodes.py tests/test_cli_verdict_preserves_identity.py tests/test_cli_verdict_view.py tests/test_cli_core_uml_needs.py` — 27 passed, 2 failed (`91.71s`).
  - Both failures are `K-python-realworld` in `tests/test_cli_core_uml_needs.py` (`test_a_uml_target_changes_only_its_rows_and_the_identity_of_its_node[K-python-realworld]` and `test_an_edit_of_a_node_without_a_target_leaves_the_uml_row_and_the_other_nodes_alone[K-python-realworld]`, both `KeyError: 'frame'` at `tests/test_cli_core_uml_needs.py:109`) because `cutover/harness-rev-1` is behind `origin/cutover/v6`'s SM6 fixture update (`7b24e42c5`). All 27 other cases passed (including `test_each_name_has_one_meaning_in_a_real_frame` against the real Core frame).
- **NOTE ON STUDIO SNAPSHOT IDENTITY AND `cutover/v6` MERGE:** Studio snapshot identity enforcement lives on `cutover/studio-fix-1` (already merged into `origin/cutover/v6` at `b3b132d9e`), not on `cutover/harness-rev-1`. On `cutover/harness-rev-1`, `explorer_verification.py` sets `kind="current"` from snapshot freshness alone without checking the revision field name. Additionally, `origin/cutover/v6` currently reads `revision.contract_digest` in `studio/src/application/VerificationPanel.tsx` (lines 111, 125, 126) and mentions it in `src/archkeel/cli/core_explorer_runs.py` (line 27), so merging `cutover/harness-rev-1` into `cutover/v6` must update those `cutover/v6` references to `revision.contract_revision` (or `evaluated_revision`).
