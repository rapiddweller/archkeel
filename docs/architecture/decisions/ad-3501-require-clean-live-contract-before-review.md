# AD-3501: Require a clean live Contract read before review

**Status.** Proposed with the change.

**Decision.** Relationship review uses live Contract documents only when the
Core read is completed and contains an explicit empty `issues` list, valid
documents with unique IDs, and a complete SHA-256 architecture revision. The existing snapshot revision match still applies.
Missing `issues` or `documents` fields stay missing, not empty values. Stored snapshot
evidence and Core verdicts stay unchanged.

**Reason.** A partial or contradictory read with a matching revision could
otherwise supply live `uses` or planned operations as snapshot declarations.

**Alternative.** Trusting a revision alone accepts an incomplete read.
Dropping all live reads also removes valid declarations from older snapshots.

**Limit.** The current Core refuses the checked duplicate-ID Contract; the
contradictory Core replies are boundary counter-examples, not a claim that the
Core emitted them in a real scan. This check grants no Contract authorization.

**Checks.** `test_explorer_review_contract_integrity.py` exercises a real
snapshot with clean, missing, malformed and issue-bearing replies, matching and
nonmatching revisions, and unchanged stored verdicts. Real MCP reads cover a
valid Contract and a duplicate-ID refusal.
