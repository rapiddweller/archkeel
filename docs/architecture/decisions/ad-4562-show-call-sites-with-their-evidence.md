# AD-4562 Show call sites with their evidence

Proposed.

In one project, the scan linked 179 calls to a declaration. The code index
linked 14 more. Combining those counts with confirmed resolved calls would
overstate what the collector proved.

Explorer projects each unique published declaration link and its origin on the
existing caller and relation replies. It checks the part, the call identity,
the definition identity and the trust state. An ambiguous, duplicate,
unverified or superseded link supplies no declaration target. No lookup by name
alone and no change to stored resolution, the collector or Eval is made.

The Inspector uses one evidence classifier for incoming and outgoing calls.
It distinguishes six states: Resolved, Partially resolved, Scan declaration,
Index declaration, Candidate and Unresolved. Partially resolved calls keep
their known target visible with their remaining uncertainty. Declarations and
candidates are never promoted to Resolved.

The caller reader reuses one checked store per page to read each call line.
Each reference keeps its digest check. A missing or changed line leaves the
site visible without source text. Duplicate identities, wrong targets, stale
indexes and incomplete pages are rejected, and retry clears stale state.

The cost is one extra lookup for pages with open calls. Tests cover all six
evidence states, negative controls, pagination checks and the zero-result case.
