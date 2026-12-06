# AD-3030 Publish the canonical system map

**Decision.** Write the edges of the canonical system map in the snapshot transaction.
The Store owns the write and the lifetime. Shared Query supplies the rows through the
same projection that serves the live map. It keeps both import origins separate.

Snapshot format 19 gives new builds a new cache key. The reader also supports
format 18. When the table is absent, Shared Query computes the same edges.
The read path does not change coverage. The reader ignores unrelated tables in supported
formats and refuses unknown versions. It does not change Frame 2 or the
collector schema in [AD-345](ad-345-collector-facts-have-one-typed-definition-in-archkeel-facts.md).

**Reason.** The system edge projection must read many relation sites. A snapshot
can pay this cost once and reuse the exact rows until the snapshot expires.

**Alternative.** Repeating the projection each time preserves the same results
but misses the system scope latency target. Storing other scopes adds publish cost
without a measured need.

**Checks.** Compare live and stored pages from the same fixture and a real snapshot.
Follow both import origins to evidence through Shared Query.
