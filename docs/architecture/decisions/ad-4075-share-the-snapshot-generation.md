# AD-4075 Share the snapshot generation

Studio and MCP each installed a publisher, replaced map pages and
compared the last two runs. Only MCP replaced both caches. Keep this
state in `SnapshotSession`. Use the same lock for a generation change
and for reading the path and both caches. Keep the HTTP write lock
and MCP response format at their respective boundaries.

The session does not own file leases. The existing publisher still
rotates them. `test_snapshot_map_state.py` checks concurrent reads,
failed publication and stale page requests through both session types.
