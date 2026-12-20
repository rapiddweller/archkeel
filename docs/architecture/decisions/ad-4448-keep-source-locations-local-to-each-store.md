# AD-4448 Keep source locations local to each store

Changing a rule can add findings before the graph. This can change the
location numbers in Base while the same Code index remains valid.

Each store assigns and reads its own file and location numbers. Only a
stable source reference identifies a location across stores. Rebuilding
Code for every rule edit would repeat collection. Local rows cost space
but allow reuse. Format 33 requires a rebuild of older stores.

Snapshot checks the context before it opens a pair. Impact retains the
identity of each published pair separately from the live revision.
Report keeps the Code evidence when the caller is missing, the target
is a candidate or both targets are open.
An open target supplies no path. A collection limit retains its part.

The Code projection, call path and graph tests use overlapping numbers.
The store cutover test rejects a missing scan context.

Snapshot checks the same identity when it opens Base and when it reads
the scan context. Empty or non-text keys invalidate both. Missing scan
settings still permit historical reads with unknown freshness.
Publish rejects malformed Core replies before it caches an identity
or opens a store. A request for Code requires a Code receipt.

The publication test changes a file limit with the same scope. Base
records the new violation and Code stays valid. A source edit replaces
both stores.

Store resolves the cache root before it selects a lease. The repository
directory can still be absent. The existing dunce crate removes the
Windows extended path prefix when safe. This keeps ordinary paths in
the same lease slot as the Python reader, including through aliases.

One Base can serve more than one navigation profile. Publish checks
the Code receipt against the probe. Snapshot checks the stored keys
against the managed Code file name when it attaches the file.

A module anchor on line one cannot establish a changed definition.
Source uses the same definition IDs for search, impact and path ends.
A change outside recorded definitions keeps its coverage warning.

Publish returns the Base identity and the Code key in one CodeIdentity.
Code compares both before it reuses an active or staged index. A change
to an ignored Cargo.lock can invalidate Code while Base remains valid.
An empty commit can reuse the files. A change of HEAD during publication
still invalidates the operation.
Each code snapshot handle identifies both stores. A previous handle stays
bound to the original pair for comparisons while both files exist.
