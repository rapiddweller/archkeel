# AD-3035: Cache production compiler receipts with their Cargo outputs

## Decision

Keep the Cargo target and compiler receipts for each production configuration together.
Run Cargo for every scan, including a cache hit.
Before reuse, check the receipt inventory, its contents, and the source digests.
Bind the inventory to the driver, toolchain, target, configuration, profile, and written scope.
Use the collector's existing header check for both reuse and receipt reading.
Rebuild workspace members when the inventory or a receipt is missing or does not match.
Do not publish old receipts when the rebuild fails.
Count producer preparation in the existing `prepare` phase.
Record the hash of the bytes that rustc reads through its existing binary source loader.

## Reason

Cleaning the workspace before every production build makes a warm scan compile it again.
Compiler receipts are evidence, so a Cargo cache hit alone does not prove that a receipt is current.
The rustc source map gives a placeholder hash for a non-UTF-8 binary input.
That placeholder cannot bind the receipt to the binary.

## Alternatives and limit

Keeping one target for all configurations can mix receipts from different configurations.
Keeping no cache avoids that risk but repeats every production build.
This cache does not remove a configuration or replace Cargo freshness checks.
An input that the cache cannot validate prevents reuse.

## Verification

The real compiler test `production_receipts_are_reused_only_when_their_inputs_match`
checks reuse, source and binary edits, damaged receipts, changed bindings, and a failed rebuild.
`preparation_timing_includes_the_producer` checks the phase boundary.
`test_warm_compiler_receipts_keep_the_cold_frame_coverage_and_verdict` compares both frames.
