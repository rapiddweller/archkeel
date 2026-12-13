# AD-3928: Verify owner reviews on GitHub merge previews

## Reason

GitHub CI can scan a temporary merge instead of the reviewed head (#2580).
GitHub can return no associated PR for that SHA.

## Decision

In owner mode, use the second parent to find a candidate when the direct lookup returns an empty list.
Require one open PR in the same repository with the exact preview SHA.
For a discovered or explicit PR, verify GitHub's `potentialMergeCommit` against the scan.
Its two parents must match the current base and head, in order.
Apply the existing owner checks to the review on that head. Eval checks the current entry and operation.

## Limits and checks

Parentage alone cannot prove a preview. A preview cannot prove integration or authorize descendants.
Keep the existing merge and equal-tree squash checks. Do not copy decisions to another registry.
`github_window_reviews_lineage_tests` covers discovery, stale previews, unrelated commits and missing owner evidence.
`window_approval` checks that changed witnesses stay open.
