# AD-4082 Pin the previous verification

Studio can read B from A/B and then request the previous run after C
replaces A. Without an ID, that request returns B instead of A.

The current HTTP page names its previous snapshot. Studio requests
that exact ID on each page. The shared query rejects a different ID.
The session takes a read lease under the rescan lock before the query
opens the previous file. The lock does not cover the query.

The HTTP test pauses before opening A and checks that eviction fails.
It then publishes C and checks that the original request cannot read B.
