# SND-02: evidence for the decision on `target_part` (2026-12-08)

**(a) Where `join` is called.** `Topology::join` (`native/report/src/topology_join.rs:84`) is called only in
`native/report/src/system_topology_tests.rs`. No production code calls it. **(b) Real frame shape.** The Core
publishes the system topology as one namespace: module and edge rows carry no `part`. The test
`scan::parts_tests::the_topology_of_a_system_holds_the_edges_of_every_part` and the test
`an_external_end_in_a_system_frame_is_a_row_and_the_topology_stays` (both in `native/core/src/scan_parts_tests.rs`)
read such a frame. Only the join and the hand-built frames of `tests/test_cli_core_topology_identity.py` have
part-qualified rows. **(c) The witness.** `test_system_module_homonyms_keep_part_specific_relations` builds a frame
by hand with two parts that hold the same module name. A real system run cannot produce this frame: the Core refuses
a module name that two parts hold with `JoinRefusal::DuplicateModule`
(`native/model/src/graph_join.rs:26`, raised by `distinct_modules` at `:38-47`). **(d) Option 2** (the Core uses the
part-qualified join for system runs) would change: the system run in `native/core/src/dual_run.rs` and
`dual_run_join.rs` (call `Topology::join` per part), `native/report/src/topology_join.rs` (the new `target_part`
field, already built on `cutover/harness-fix-1`), `topology_edge_rows.rs`, `schema/archkeel-core-frame-2.schema.json`
(+7 lines), `src/archkeel/cli/core_topology.py` and `src/archkeel/explorer_queries.py` (already built), and the
Studio consumers of part-qualified rows. The branch `cutover/harness-fix-1` holds that variant (`87e3ae3ff`,
`31859a26c`, `634d0bbd3`). **Option 1** keeps the one-namespace frame: SND-02 then rests on `DuplicateModule` and a
real-Core test of that refusal (not yet written).
