# AD-3025 Explorer serves the report from its Verification

**Decision.** Request HTML with the Explorer frame in one Verification. Publish the
HTML with that frame in the same SQLite snapshot. Serve `/report` and its gap download
from that snapshot. Check the source and contract fingerprint before serving either.
Discovery has no report.

**Reason.** The whiteboard, report and gap download must show the same verdict and
evidence. A scan on the first fetch makes a second verdict and repeats collection.

**Alternatives.** A separate command to render a saved frame adds a new interface.
Keeping the report in memory for the entire session increases memory use for large reports.

**Limit.** HTML rendering now takes place at startup. The HTML counts against the
snapshot disk budget. The server caches up to 64 MiB of prepared report and gap data.
For larger reports, it reads the same snapshot again.

**Checks.** `test_explorer_serves_only_the_published_report` covers first and repeat
fetches, the gap download, both cache paths, and changed source or contract files.
