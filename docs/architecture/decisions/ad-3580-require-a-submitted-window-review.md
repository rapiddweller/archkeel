# AD-3580: Require a submitted window review

**Status.** Proposed with the change for #2580.

**Reason.** The GitHub adapter checked the submission time for a squash merge.
An exact head or a two-parent merge could use a review with no submission time.

**Decision.** Require the GitHub UTC submission time for all review scopes.
Use the same check for owner comments and independent approvals.
Require an explicit null `lastEditedAt` from GitHub.
An edited body cannot establish which digests the reviewer submitted.
Reject the edited decision after selecting the latest review so an earlier grant cannot return.
For a squash, keep the equal-tree check and the strict time order.
The adapter supplies authenticated entry digests to Eval.
Eval checks the operation, digest and reviewer against each window.

**Rejected.** Trusting the review state alone gives incomplete records more authority on some routes.
A local approval list cannot establish GitHub authorship.

**Limit.** GitHub supplies the calendar date. The adapter checks its fixed-width UTC format.
An open PR's synthetic merge does not attest integration.

**Checks.** Run the Core tests for `github_window_reviews` and the Eval tests for `window_approval`.
They cover missing submissions, absent edit status, edited approvals, wrong revisions, changed witnesses and stale entries.
They use fixtures. A live acceptance run needs an actual review on the scanned project.
