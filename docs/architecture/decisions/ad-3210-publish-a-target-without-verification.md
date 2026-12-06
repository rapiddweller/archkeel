# AD-3210: Publish a target without verification

## Decision

Studio and MCP read the same indexed artifact. A target contains the declared contract tree.
It does not contain a verification frame, findings or coverage. The Core validates the tree.
The Publisher copies its rows and the contract revision into the artifact.
The existing Core requests component owns the contract operation and its result.
Each declared requirement keeps a content-based relation identity. Identical declarations use
an occurrence number. Reordering declarations preserves the set of identities. A field change
changes the identity; the contract does not assign an ID to a requirement.

The overview answer includes `artifact.kind`: `target`, `discovery`, or `verification`.
For a target, `artifact.contract_revision` is the contract tree digest.
For a target, `coverage` is null. A null measured count means not collected, not zero.
Component rows expose `is_planned`, planned selectors, and `decided_by` from the Core result.
Overview exposes `declared_rules` and `declarations` as read-only contract summaries.
Map layer groups use the root node's declared layer order. Conflicting orders get no rank.
The artifact also stores the digest of each contract file.
The snapshot `contract` field remains the cache-policy fingerprint. It is not the tree digest.

For a target, verdict, verification, findings, unknowns, windows, and rules return
`{"status": "not_available", "reason": "no verification"}`. They do not invent a verdict.
The target is a pinned declaration. It does not assert that the current files still match.
The running server does not show when a node changes. Slice 3 must make that limit visible.
One option is an on-request `revision_is_current` check through the Core contract operation.
The shell limits a Core contract response to 64 MiB and each string to 1 Mi characters.
A larger valid contract result is refused. This bounds the shell's memory use.

## Alternatives and limits

A synthetic verification frame would mix intent with observations. A second query store would
duplicate query semantics. This decision rejects both. Contract authorization remains a separate
human decision. A contract digest does not authorize the contract.

`tests/test_explorer_target.py` checks the artifact, refusal, and the Core request mode.
