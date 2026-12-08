# Soundness plants of the compiler and collector work (2026-12-08)

For the independent reviewer. Every row names a real-Core test (marker-6 tree, the release core).
`valid` = a control that must stay as it is. `violation` = a targeted violation. `missing` = relevant
evidence is missing. `proven+incomplete` = a PROVEN violation with INCOMPLETE evidence stays FAIL.
`—` = no plant in this path: that is a gap of this list, not a pass. Run one family with
`uv run --locked pytest -q <file>` through the build slot.

## Rust: compiler facts and the doors

| Path (what was corrected) | valid | violation | missing | proven+incomplete | mutation |
|---|---|---|---|---|---|
| A workspace member that is a symlink stays in the scan (found 2026-12-08, predates the cutover): `tools/rustc-facts/src/items.rs` (`relative`), `native/collect/src/rustc_facts_members.rs` (`members`) | `test_cli_native_rust_symlink_member.py::test_a_member_that_is_no_symlink_reads_the_same_edge`, `::test_a_symlink_member_without_the_edge_is_decided_not_held` | `::test_a_symlink_member_of_an_excluded_crate_reads_the_forbidden_edge`, `::..._of_a_directory_that_is_not_excluded_reads_the_edge`; `test_cli_native_rust_non_member_crate.py::test_a_member_that_is_a_symlink_to_an_excluded_directory_stays_in_the_scan` | the member of an excluded crate with an unreadable manifest: `test_cli_native_rust_non_member_crate.py` (UNKNOWN with the named gap) | the edge reads FAIL while the excluded sibling `x` holds the rule UNKNOWN: `non_member_crate` | driver reverted: 3 tests fail; collector reverted: 4 fail |
| A facade never lends a grant (Eval): `native/eval/src/requires_written.rs` (`operation`) | `test_cli_native_rust_rebuild_doors.py::test_written_doors_use_the_compiler_owner[True-opaque().run()]` (a granted `impl Trait` call PASS) | `test_cli_native_rust_facade_grants.py::test_a_facade_that_a_has_no_grant_for_is_judged_and_never_passes`, `::test_a_grant_for_another_trait_of_the_facade_does_not_cover_the_owner`, `::test_a_grant_for_one_of_two_modules_that_bind_a_trait_run_does_not_cover_the_other` | — | — | Eval reverted: 2 tests fail |
| The left operand of an operator, a unit struct value, names its facade (driver `written_ops.rs`, `operation_facade`) | `test_cli_native_rust_facade_grants.py::test_the_operator_of_a_type_written_through_its_facade_is_decided_by_the_port_of_the_type[impl in the module of the type]` (PASS with the port) | `::[no port for the type]` (FAIL) | `test_cli_native_rust_type_port.py` rows with an operand that comes through a parameter or a field (`read(Alias)`, `copy(Alias)`, `holder.value == Alias`): UNKNOWN, never PASS (precision limit, no value flow) | — | driver reverted: 2 tests fail |
| A written path is a door of the item its last segment binds, also through an alias (AD-2260 rule 1; driver `written_bindings.rs`, `written_visit.rs`) | `test_cli_native_rust_written_path_last_segment.py::test_a_path_is_a_door_of_the_item_that_its_last_segment_binds[the alias name in a type position]`, `[a function that returns the type]`, `[no path into the type]` (PASS) | `[variant through the alias]`, `[associated function through the alias]`, `[associated constant through the alias]`, `[variant through a renamed alias]`, `[variant through the name]` (FAIL) | — | — | variant arm removed: 2 fail; associated arm removed: 2 fail |
| A single-name unit struct operand has its facade in its `use` (driver `written_bindings.rs`, `record_enum_route`) | `::test_a_unit_struct_operand_written_through_its_facade_is_decided_by_the_port[...PASS]` for `full path`, `renamed use`, `plain use` | the same test, no port: FAIL | — | — | — |
| Generic callable invocation holds the rules of its module (AD-2616; `implemented and merged; no recorded owner acceptance`) | `test_cli_native_rust_closure_doors.py::test_a_statically_bound_callable_leaves_no_gap_and_no_window` | `::test_the_invocation_of_a_generic_callable_holds_the_rules_that_read_its_module` (UNKNOWN, reason `generic_or_virtual`), `::test_an_erased_receiver_handed_to_downcast_ref_is_a_window` | `::test_a_release_window_keeps_the_check_profile_gap` | `::test_a_window_in_one_feature_configuration_keeps_another_gap` (the window FAIL stays when another configuration is unknown) | — |
| A failing analysis configuration keeps the windows of the built one (AD-3415) | `test_cli_native_rust_type_reach.py::test_an_attested_empty_build_has_complete_indirect_coverage` (complete, no window) | the same test (the call through a `fn` pointer is a FAIL window) | the same test: every configuration fails → incomplete, no window, UNKNOWN | the same test: one feature configuration fails, the other builds: the window stays, `WINDOWS-ACCEPTED` FAIL | — |
| Known limit (AD-2403): caller reach into a third-module impl is judged (a false FAIL, never a false PASS) | — | pinned: `test_cli_native_rust_inherent_owner.py` (FAIL), `test_cli_native_rust_facade_grants.py::...[impl in a third module]` (FAIL), `test_cli_native_rust_selected_eq_edge.py::test_a_module_port_covers_the_selected_impl` (FAIL) | — | — | the narrow drop rule was tried and reverted: it broke 48 tests (`orphan_impl` forbidden-rule plants) |

## Python: own state and approvals

| Path | valid | violation | missing | proven+incomplete | mutation |
|---|---|---|---|---|---|
| Own state needs a proof (`native/python/src/survey/uses_proof.rs`, AD-2260 rules 6 and 10) | `test_cli_v6_python_own_state_writes.py` (bounded classes, no window); `test_cli_v6_python_own_state_exposure.py::test_a_class_that_only_constructs_keeps_its_own_state`; `test_cli_v6_python_own_state_adversarial.py::test_the_ordinary_instance_control_is_no_window` | `..._adversarial.py::test_a_form_that_changes_a_foreign_class_stays_a_window` (16 forms, CPython changes `Store` first), `..._super.py::test_a_method_reached_through_super_with_a_foreign_receiver_is_a_window`, `..._exposure.py::test_a_class_that_a_method_can_reach_without_an_instance_stays_a_window` | a class that another module names, a subclass, a star import: window (`not proven`) | — | the proof removed: 33 plants fail |
| An approval names ONE write (anchor = item name + item digest + statement; `native/python/src/survey/statement.rs`) | `test_cli_v6_python_writer_approval_identity.py::test_revision_c_a_restored_item_revalidates_the_approval`, `::test_an_edit_in_another_file_keeps_the_approval`, `::test_an_edit_outside_the_item_keeps_the_approval_of_a_write_in_a_function`; `test_cli_python_writer_sites.py::test_one_unique_write_is_approvable` | `::test_revision_b_two_identical_writes_are_reported_ambiguous_and_take_no_approval`, `::test_an_approval_of_one_of_two_identical_writes_is_refused_for_both` (`ambiguous_operation`), `test_cli_python_writer_sites.py::test_two_identical_writes_are_ambiguous_and_neither_is_approvable`, `::test_an_edit_inside_the_item_ends_the_approval`, `::test_the_same_write_in_another_item_is_no_match`, `::test_reordering_does_not_move_the_approval_to_another_write` | an untrusted approval stays visible: core test `published_windows_keep_the_model_assignment_and_rejected_approval` (`human_authorization_missing`, `digest_changed`) | — | item digest removed: 5 of 10 fail |
| A store through `vars(module)` is a window | `test_collector_false_pass_python_module_attribute.py` (CONTROLS) | `::test_a_store_through_vars_of_a_project_module_is_a_window_not_a_clean_control` | — | — | — |

## Core test harness (the SND-01 witnesses)

| Path | valid | violation | note |
|---|---|---|---|
| A proven edge reads FAIL, a gap does not erase it | `native/core/src/scan_tests.rs`: `unproved_derive_targets_hold_every_otherwise_pass_row_of_a_fixture` (PASS control), `a_glob_can_replace_a_prelude_attribute_macro` | `an_attribute_expansion_with_an_unseen_edge_cannot_pass` (UNKNOWN for the unseen edge, FAIL for the written edge), `a_proven_registry_derive_exposes_its_forbidden_helper_edge` (FAIL) | Root cause of the red runs: a contaminated fixture (the TypeScript tree) and a `PATH` race between tests. NOT RUN: the registry derive test needs the cargo registry cache; the serde Python tests skip with the missing crates named. |

## Collector scan of its own tree

`test_collector_native_rust_impl_oracle.py` (nightly): a file that WRITES a path into the module `m`
must reach `m` over a held pair (violation search); a file that only needs the impl is no caller
door (AD-2403, AD-2594). Unit test: `::test_a_written_path_into_a_module_is_a_held_reference_and_a_comment_is_none`.

## Not covered by a plant (stated, not hidden)

- SND-02 identity of a module edge end across parts (the shell `core_topology.py`): the Data owner fixes the producer.
- A proven violation with incomplete evidence is tested only for the Rust windows (rows above); for the
  symlink member, the operator and the own-state rule no such plant exists.
