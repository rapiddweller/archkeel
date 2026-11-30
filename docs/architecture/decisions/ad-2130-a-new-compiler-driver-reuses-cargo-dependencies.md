# AD-2130: A new compiler driver reuses Cargo dependencies

Status: accepted. Amends AD-1350.

PRs #2410, #2424 and #2425 timed out after missing their compiler-driver cache keys. The driver
crate uses rustc's installed libraries. The larger cost is recompiling the scanned workspace's
unchanged dependencies for each Cargo configuration.

CI restores compiler work by the Cargo locks and toolchain pins. Keep the existing fallback cache
keys for earlier runs. Build the core's exact embedded driver in a separate step before the scan.
Keep that Cargo target across driver versions. Stage the executable under its exact source digest.
Local scans can still build that driver on first use.

The producer can move a Cargo target from older driver work for the same workspace, scope, lock
and member inventory. Cargo first cleans workspace outputs from that target. It can reuse
dependencies, but must run the new driver again for workspace units. Raw receipts, the registry
and compact facts stay with their original driver. The existing receipt validation and scan limit
still apply.

Keep the work-directory bound. Do not copy a full target tree or reuse a receipt across driver
versions. Verify the change with a driver-source edit and the CI timing and receipt logs.
