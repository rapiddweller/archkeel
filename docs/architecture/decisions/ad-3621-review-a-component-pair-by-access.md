# AD-3621: Review a component pair by access

**Status.** Proposed.

A misspelled provider returned the same empty list as a valid provider
without an incoming access. A component element ID selected the right
modules but lost the grants and findings. An agent could mistake either
answer for evidence that a problem was fixed.

The shared relationship review accepts component names and their
`component:` element IDs. It checks each selector against the snapshot.
A document from the same contract revision can identify a component
missing from the topology. The reply lists those components separately.
An unknown selector gives an error. Two known components can have no
relationship in the selected direction.

Keep the snapshot coverage flags separate from page truncation. An empty
page cannot prove absence when the scan is incomplete. A target snapshot
has no source coverage. Checking names in MCP alone would leave Studio
with different answers. Reading a newer contract would mix revisions.

[Selection tests](../../../tests/test_explorer_review_scope.py) exercise
both ends of a pair and an incomplete snapshot.
[Interface tests](../../../tests/test_explorer_interface_evidence.py)
remove one component from the topology.

## Keep one entry for each observed access

The optional `compact` view uses the same site classification as the full
review. Each site keeps its identity, evidence, source locations and
applicable grant or findings. Each finding retains its own rule, cause
and declaration. Two imported names can share one source line. Grouping
by that line would attach findings to the wrong import. An operation
filter still selects declaration evidence only. A cursor belongs to one
snapshot, set of selectors, operation and view.

The count of all findings can exceed the count of distinct finding IDs
matched to sites. The reply points to the findings query in this case.
Read all relevant gaps before classifying sites. The old 100-row cut
could hide a gap on a granted site. Limit the response after this step.
Discovery and target views have no verified finding or gap counts.

When a provider is selected, compare its literal public module entries
with the target modules and available paths. A path comes from the
snapshot endpoint. Do not repair a name or infer a missing publication
from an incomplete scan. Only Eval decides compliance.

The verdict queries prepare each candidate row once. Count its JSON
size, the distinct rationales and the cursor to find the longest page
that fits 16 KiB. Rebuilding every shorter prefix repeated the same
source lookups. Read the scan premise from SQLite without loading the
entire verification frame into Python. The selection tests also check
shared evidence, missing facts, late gaps and the page boundary.
