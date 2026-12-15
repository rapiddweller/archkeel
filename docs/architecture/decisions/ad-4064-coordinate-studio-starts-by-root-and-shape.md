# AD-4064 Coordinate Studio starts by root and shape

The owner amends AD-3925 for #2664. Two starts can both see no record and
start two servers. Atomic replacement of the record cannot prevent this race.

The shell reserves the record key with an exclusive SQLite transaction before
preparation. Keep it until the server closes. Snapshot rotation must not release
it. SQLite releases the lock after a process exit. The file holds no identity.
Only the HTTP identity check proves that a running Studio can be reused.

Wait up to five seconds for a competing start, plus the last identity request.
If the owner does not answer, refuse the second start. Explicit ports bypass
coordination. Older versions do not take the lock and can still race.

`test_cli_explorer_instance.py` checks contention before publication, reuse
after publication, release after a failed start and independent configurations.
