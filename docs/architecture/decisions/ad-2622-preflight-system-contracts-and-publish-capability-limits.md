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
preflight refusal stops the run. A missing source path or TypeScript
configuration does not hide a contract that the core can read.
An invalid configuration is a request refusal
([AD-2647](ad-2647-refuse-invalid-configuration-before-system-collection.md)).

`scan_work_tests.rs` checks that an invalid later part starts no collector.

The rule catalog uses the admission conditions of the capability check.
Version 2 distinguishes a refused kind, a rule without a symbol target, and a
rule that needs compiler facts. It also states the profile limits on ports and
UML declarations. A second table in the catalog would let its conditions
drift from the loader.

The catalog describes admission. Runtime evidence and coverage still determine
what the evaluator can decide. `rule_catalog.rs` compares the catalog conditions
with admission of TypeScript, Dart and Rust rules.
