# AD-4446 Refresh verification after a commit with the same files

A commit can change HEAD without changing any source or decision input.
A content hit still identifies the original evaluation. A verification
rescan must answer for the current revision. An earlier reader can hold
a lease on the original snapshot throughout the rescan.

Core selects the paths for both the probe and publication. Verification
uses the content slot first. If another revision occupies it, Core uses
the existing generation suffix for the new evaluation. The suffix selects
a location. The stored full revision and content keys establish identity.
A revision change during the scan stops publication. The usual cache
budget and leases apply.

Publish uses the paths from Core. Code queries can reuse the content.
Neither an empty commit nor a rescan requests compiler facts.

For a supplied snapshot, Publish compares its stored identity with the
live revision and both keys. A copy can still be current when the default
cache has no entry. An unreadable snapshot has no usable identity.

The MCP test in test_fingerprint_freshness_ttl.py checks the stale
verdict, rescan, fresh verdict and unchanged Code index. The test in
test_rust_store_cutover.py keeps the earlier lease and reopens both
snapshots with their original identities.
