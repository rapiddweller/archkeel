# AD-4001: Studio keeps the selected finding

Status: proposed with #2768.

## Decision

A group and its findings use separate cursors. Both show the number loaded and the
total. A cut with no continuation stays visible. An exact pair and cause request
matches a missing endpoint as null. A general search can still omit that filter.
Otherwise a group without a provider could return findings for every provider.

Keep the selected row on the relationship with its snapshot. A pair alone loses the
rule, identity and source when several findings share an edge. Show only published
source links. Never carry the row to another snapshot. A gap can affect a failed
rule, so the Gaps control opens the gap section without restricting the verdict.

## Checks and limits

The grouped findings browser test changes the snapshot on the second page and
retries. The drill-down tests distinguish missing endpoints from search wildcards.
Inspector tests use different findings on one edge and a row without an ID.
A missing source reference can still prevent opening the original file.
