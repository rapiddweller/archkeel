# AD-3031 System module names belong to their part

**Decision.** A module name identifies a module within a system part. The system refuses a
repeated module name within a part. Component IDs and rule IDs remain unique across the system.
This changes the system-wide module name rule in [AD-1141](ad-1141-a-system-topology-holds-one-row-for-each-label-edge.md).

**Reason.** Two Python parts can each have an `app` package. The core refused that system before
it published either part. A joined display also needs the part on module endpoints and evidence.

**Rejected.** Renaming the module in the frame changes what the collector reports. Picking a module
by bare name can link unrelated parts. The report and Shared Query use the reported part and keep
the original fact, edge and evidence IDs. An explicit file reference must match the indexed file.

**Limit.** Standalone module keys keep their original form. The change does not add a dependency
between system parts or change any part verdict.

**Check.** `test_system_module_homonyms_keep_part_specific_relations` checks a joined frame with
two homonyms. An unqualified key must not select either one.
