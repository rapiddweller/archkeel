# AD-3210: Publish a target without verification

## Decision

Studio and MCP read the same indexed artifact. A target contains the declared contract tree.
It does not contain a verification frame, findings or coverage. The Core validates the tree.
The Publisher copies its rows and the contract revision into the artifact.

The overview answer includes `artifact.kind`: `target`, `discovery`, or `verification`.
For a target, `artifact.contract_revision` is the contract tree digest.
The artifact also stores the digest of each contract file.
The snapshot `contract` field remains the cache-policy fingerprint. It is not the tree digest.

For a target, verdict, verification, findings, unknowns, windows, and rules return
`{"status": "not_available", "reason": "no verification"}`. They do not invent a verdict.
The target is a pinned declaration. It does not assert that the current files still match.

## Alternatives and limits

A synthetic verification frame would mix intent with observations. A second query store would
duplicate query semantics. This decision rejects both. Contract authorization remains a separate
human decision. A contract digest does not authorize the contract.

`tests/test_explorer_target.py` checks the artifact, refusal, and the Core request mode.
