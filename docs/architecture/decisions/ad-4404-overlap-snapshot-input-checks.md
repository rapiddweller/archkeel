# AD-4404 Run the two snapshot input checks together

Every fresh code query needs the commit, dirty state and source digests.
The profile for [#2652](https://github.com/rapiddweller/archkeel/issues/2652)
shows that these checks take most of the time on a warm index.

Run the existing file checks on one worker while Git reads the commit
and dirty state. Both Git commands disable optional locks. Join the worker
before using its result. Publish the digest table only after both checks
and the core digest succeed. Keep the same identity fields and path checks.

A time-based cache can miss an edit. A persistent pool adds a lifetime
to the session. Use neither. The check still observes a working tree,
not an atomic filesystem snapshot. `test_fingerprint_hot_cache.py` covers
replacement, linked parents, recent writes and unchanged timestamps.
