# AD-2601: Lock Rust compiler work by key

Amends AD-1112. Independent workspaces can compile at the same time.

The producer locks one work key. The key binds the driver, toolchain,
scan root, manifest, and test scope. The lock protects Cargo targets,
raw check receipts, and the registry of compiler units. Eviction and
target reuse skip work that another producer locks.

The producer copies the expected check receipts and writes the linked
receipts into a directory that belongs to the scan. The producer
releases the work lock before either reader opens that directory.
The readers still verify the receipts against the source snapshot.
Scan completion removes the private directory.

An exclusive lock remains for a cold driver build because driver
revisions share a Cargo target. A published driver needs no lock.
Use `work-v2` so an older core cannot prune work that it does not lock.

A global scan lock blocks unrelated builds. Releasing it while readers
still use mutable work can lose or mix receipts. Neither is acceptable.

The work cache targets three directories. Active work can exceed the
limit until it becomes idle. A forced stop can leave a private directory;
later scans never read it.

The CLI test holds one build open while a distinct workspace completes.
A second scan of the first workspace waits. The cache tests check that
eviction skips active work and that changing or removing raw work does
not change published receipts.
