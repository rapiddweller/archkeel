# AD-2622: Preflight system contracts and publish capability limits

A system scan validates the contract tree and capability of each part before
it starts any collector. It uses the standalone preflight and keeps each
validated tree for collection and evaluation. An unreadable root contract
uses the same refusal as an invalid tree: exit 2 with no frame.

Collecting a part as soon as its preflight succeeds can start work for a
system that the core must refuse. Loading each tree again before collection
would repeat work and could read different bytes.

If a part configuration is unavailable, the core has no contract to check for
that part. The system keeps the existing UNKNOWN frame for that part if no
contract refusal stops the run.

`scan_work_tests.rs` checks that an invalid later part starts no collector.
