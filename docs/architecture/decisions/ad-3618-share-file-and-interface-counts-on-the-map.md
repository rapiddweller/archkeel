# AD-3618: Share file and interface counts on the map

**Status.** Proposed.

A visible connection can stand for several sites. A page may omit other
connections. Counting visible arrows would give different results for the
same file as the user changes focus. Calculating thresholds again in Studio
would let the browser and the agent disagree.

The snapshot publisher uses the existing Core file size inventory, the
resolved endpoints of written imports and the provider documents of the
matching contract revision. It records counts and review levels before
pagination. Studio and MCP read the same map fields. Eval keeps sole
authority for verdicts. The contract still sets its own file size limits.

A physical line includes comments and blank lines. An unreadable or
unmeasured file has no line count. Partial source coverage or an unresolved
import gives a lower bound. It can prove that a threshold was reached.
It cannot prove that the file stayed below it. A provider count says
nothing about how many operations have implementations.

Format 23 refreshes the projection. Earlier readable snapshots keep their
original evidence. See [the thresholds](../../explorer.md#review-size-and-coupling)
and [the map tests](../../../tests/test_explorer_map_metrics.py).

Explore uses the provider counts to defer the contract request until a
provider exists. Edit and Design still request the contract on entry.
The diagram allocates space for counts. Short cards without descriptions
need less height. Reduce the outer margin before clipping a layer, and
keep the minimum readable zoom. The five-layer case in
`test_explorer_generic_browser.py` checks the viewport and label bounds.
