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
