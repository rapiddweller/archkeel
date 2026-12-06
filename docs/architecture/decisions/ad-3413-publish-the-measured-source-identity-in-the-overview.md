# AD-3413: Publish the measured source identity in the Explorer overview

**Status.** Proposed by the Data owner.

**Problem.** A screenshot of Studio does not prove which source it shows. The snapshot stores the identity, but the
Shared Query answered only `snapshot: <cache file name>`, and Studio showed 8 characters of that name.

**Decision.** The `overview` reply carries `identity`, a restatement of values that already exist:
- `git_head` and `dirty`: the revision and the dirty state that the shell read and the core put in the frame
  (`coverage[].snapshot`). A value is null when the parts disagree or when the frame does not state it.
- `parts[]`: for each part, its `git_head`, `dirty` and `source_digest`. `source_digest` is the digest of the
  inputs that the core measured for that part.
- `contract_digest`: the digest of the contract that the verdict used (frame `contract_digest`).
- `contract_revision`: for a Target, the digest of the contract tree (`contract_revision` table).
There is no new fingerprint. The Python cache key (`SnapshotIdentity.source`) stays a cache key: it covers all
tracked files, not the measured inputs, and it is not published as an identity.

**Status line.** Studio shows `git_head` (8 characters) with a dirty mark, and the Contract revision. This change is
the Studio owner's.

**Not done.** A discovery frame without `coverage` states no identity; the reply then has an empty `parts` list and
null values. It invents none.

**Check.** `tests/test_explorer_identity.py`.
