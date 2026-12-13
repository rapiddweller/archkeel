# AD-2644: Budget shared review context with accesses

Relationship review fits replies into 16 KiB. The old budget protected shared declarations
until it reduced the access page to one item. It also repeated those declarations on each page.

The budget now considers all collections by size. Continuation pages omit shared declarations
and report their counts and drilldown routes. The access cursor still advances by the number
of accesses delivered. A page is truncated when it omits declarations, even on the last page.

Keeping all declarations on every page wastes space. Raising the byte limit weakens the
response bound. A single oversized item can still prevent a bounded answer.

`tests/test_explorer_review_budget.py` checks 255 accesses, large provider metadata, page
counts, byte limits, drilldown totals and cursor continuity. Contract reads do not reproduce
the observed status of a public module; the first review page retains the available status.
The first page can also omit status under the size limit. Continuation drilldowns state this limit.
When a continuation omits interface evidence, its operation status is `omitted`.
