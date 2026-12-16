# AD-4079 Bind snapshot reads to one generation

The HTTP findings query accepted a snapshot ID from an earlier scan.
Verification read the run history and cache separately during publication.
Checking only the browser reply leaves other clients without that check.

The shared query rejects a different snapshot ID before it opens the database.
Studio sends the same selection for finding groups, details and copied MCP calls.
The session returns one immutable selection of path, run history and caches.
Readers keep that selection across publication. The lease owner still rotates
files and the query still checks source digests.

The binding group test rejects a stale request. The session tests retain
the previous selection while both transports publish the new one.
