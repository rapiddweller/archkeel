# AD-4019: Rotate snapshot leases at publication

Status: proposed. Extends AD-4015.

The launch stack kept the first run for the whole session. History also
held two runs while the store tried to publish a third. A cache sized for
two full runs could refuse every subsequent rescan.

Give the first lease to history, like every later lease. Keep the current
run pinned. Build the replacement before releasing any lease. If normal
eviction cannot make room, only the previous run can yield its slot.
The store must first get its exclusive lock. An independent reader or a
lock slot collision can still prevent publication.

Use the private build slot for rollback until the publication callback
returns. Keep the writer locks during this handoff. On failure, restore
the previous file and lease. A process crash can lose the comparison,
but not the current run. Increasing the budget only postpones the problem.
Releasing history before collection risks losing it on a failed scan.

Interactive Studio prints the URL first. It prints each published path
for `archkeel-mcp --snapshot` after startup or rescan. JSON still emits
one result with the first path. A path identifies one generation only.

`tests/test_snapshot_rescan_port.py` checks three rescans in 16 KiB,
an active reader and callback failure. `tests/test_explorer_identity_freshness.py`
checks path output, readable snapshots and the JSON result.
