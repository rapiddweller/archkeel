# AD-3625: Reuse validation of identical Rust receipt bodies

**Status.** Proposed.

A feature matrix can produce identical observations under different build
headers. During one verification pass, remember the SHA-256 of a body only
after the decoder accepts its string table, observations and end count.
Parse each header and check each binding independently. Recheck source
digests after Cargo runs. Keep the full receipt seal and the separate dev
and release inventories. Sharing a verdict or trusting a file time would
lose the evidence for a changed input.

Consume the bytes whose binding was checked. Reopening a dev file could
read different bytes. Borrow the verified release text and require exactly
the expected units. Invalid string tables, impossible counts or ambiguous
unit sets cannot supply complete evidence. A failed live self-check keeps
the refusal in the log and still fails.

This saves repeated decoding during validation. Consumers still read the
observations they need. The cache does not persist across scans.

See the [decoder tests](../../../src/native/collect/src/rustc_facts_records.rs),
[binding tests](../../../src/native/rust/src/type_reach_tests.rs) and
[live gate tests](../../../tests/test_make_self_check.py).
