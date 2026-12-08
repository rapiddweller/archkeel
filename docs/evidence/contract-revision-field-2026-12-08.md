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
