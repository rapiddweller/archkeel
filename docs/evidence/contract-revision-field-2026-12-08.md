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

One property is added to the verification frame form: `contract_revision` (type `string`, required), and the
description of `contract_digest` is added. No other form, property or requirement changes.
