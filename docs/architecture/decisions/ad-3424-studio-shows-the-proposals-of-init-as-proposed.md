# AD-3424: Studio shows the proposals of init as PROPOSED, never as declared

**Status.** Proposed by the Discovery Init owner. Builds on AD-3422 and AD-3419.

**Problem.** `archkeel init --from-snapshot` writes proposals (grants, operations, gaps) into the sidecar
`.archkeel.draft.json`. The Core never reads it (AD-3422). Studio must show them, and must never show one as declared or
authorized, or show a proposal of an older measurement as current.

**Decision.**
1. One Shared Query operation, `proposals` (`GET /api/v1/proposals`), in `explorer_proposals.py`. It reads the sidecar
   from the project root and answers from it. It writes nothing, and no proposal enters a `declared_*` table or the
   declared overview.
2. The reply has one authority: `schema/studio-proposals.schema.json` (draft-07, closed objects). The Python
   `TypedDict`s (one for each row kind: grant, operation, gap) and the reply type are tested against it. Studio
   generates its types and validator from the schema with `studio/generate-schema.mjs`, which now takes the type name
   from the schema title. The generated files are not versioned (AD-3244). Studio wiring is the Studio owner's change.
3. Every entry carries `status: "proposed"`, and the reply carries `authority: "proposed"`. The schema refuses any other
   word.
4. The identity is `SnapshotIdentity`, the one identity type (`explorer_store.py`). The sidecar records it. The operation
   serves the sidecar only when it equals the identity of the answering snapshot, and of the tree when the caller knows
   it. Else the reply is `refused` with the reason `identity_mismatch` or `tree_changed`. An unreadable or invalid
   sidecar is `refused` with `unreadable` or `invalid`. No sidecar is `none`: an empty answer, no error.
5. The sidecar is no input of the snapshot identity: `_fingerprint` excludes `.archkeel.draft.json`, as it excludes the
   story files, because the sidecar names the identity of the measurement and cannot be part of it.

6. The same operation is an MCP tool, `proposals`, in the fingerprinted tools of `explorer_mcp.py`. It calls the same
   `query`, is read-only and returns the same reply. Its description and the schema say: proposals are suggestions; a
   matching identity only means that the proposal belongs to this snapshot, and proves no authorization and no
   authentic measurement.

**Not done.** The Studio panel (the Studio owner). Fields `git_head`, `dirty` and the
measured digest in `SnapshotIdentity` (the Data owner is unifying them); the sidecar already stores them under
`snapshot.measured`, and the comparison moves to them when the type has them.

**Check.** `tests/test_proposals_operation.py`: valid case, mismatched identity, changed tree, missing, invalid and
unreadable sidecar, no `declared_*` change, schema against the types, and a mutation for each guard.
