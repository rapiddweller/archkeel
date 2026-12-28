# AD-4558 Use the Facts name for indirect calls

**Status.** Draft for #3242, point 9. The owner selected the names on 27 December 2026.

**Reason.** Facts already calls the inventory `indirect_calls`. Model added the name of
the first producer to the field. The frame, Store and Explorer repeated that name.

**Decision.** Use `indirect_calls` in Model, the frame and the Explorer windows result.
Store writes `indirect_call` rows. Format 36 makes a format 35 snapshot incompatible.
Rebuild the snapshot with the matching core and shell. A second key or table can disagree
with the first. The unreleased 5.0 format has no alias.

**Limit.** Only a trusted producer can supply the inventory. A join still clears it
(AD-3432). The frame keeps completeness, provenance and window decisions. The table
stores individual windows. An empty table cannot prove complete coverage.

**Checks.** `test_cli_native_rust_type_reach_indirect.py` distinguishes missing, partial
and complete inventories. `verdict_rows_tests.rs` checks the stored window.
`test_rust_store_cutover.py` checks the read order.
