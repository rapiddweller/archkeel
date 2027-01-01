# AD-4562 Show call sites with their evidence

Proposed.

In one project, the scan linked 179 calls to a declaration. The code index
linked 14 more. A flat first page hid most sites. Combining the counts as
resolved targets would overstate what the collector had established.

Explorer projects the recorded declaration and its origin on the existing
caller and relation replies. It checks the part and the fact identity.
An ambiguous outgoing link supplies no destination. No lookup by spelling
and no change to resolution, the collector or Eval is needed.

The Inspector shares the caller list and relation reader. It groups by
path for display and keeps site identity across pages. It reads up to 250
incoming sites automatically. People can request more. Gaps and unlinked
calls remain separate. The Workspace still owns navigation. The Whiteboard
groups the published module inventory without requiring a contract.

The list still requests 25 sites. The map can request up to 250 sites per
page. It reuses one checked source query for the page. Each reference keeps
its source digest check. A missing line leaves its site visible. The server
binds the next page to the same index and verifies freshness again.

The cost is an extra lookup for pages with candidate calls and a second
presentation to test. The browser tests cover paging, incomplete coverage,
selection between namesakes, pointer access and return to the folder view.
