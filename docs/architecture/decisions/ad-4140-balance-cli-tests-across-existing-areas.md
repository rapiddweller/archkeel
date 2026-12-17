# AD-4140: Balance CLI tests across existing areas

In PR run 49850913132, `CLI and core` took 18:27. The core build took 2:14.
Pytest took 14:52. The test times totalled 3,450 seconds, or 14:23 on four workers with perfect balance.
The largest shared fixture group took 40 seconds. Splitting groups cannot recover minutes.
Four workers already match the four CPUs. We have no evidence of spare CPU time.

Run `test_cli_native_rust*.py` in `core scans`. Run Explorer and Studio tests in `reports`.
Both jobs already run in parallel. Select all three areas for each path that selected the CLI tests.
The report job needs the MCP extra, compiler components and Studio assets in both tiers.
`tools/areas.py` owns the selection. `tests/test_area_selection.py` and `tests/test_make_gate.py` check it.

Run 49882847649 moved only the Rust tests to a new job. The larger job still took 17:06.
A shared build saves runner minutes, but the longest job still waits for one build and the transfer.
Do not exclude native tests or documents from the cache key. The build digest includes them.

Replaying the four-worker schedule with JUnit times from runs 49830137609, 49850913132 and 49882411358
projects a median longest area of 12:22 instead of 18:27. This assumes similar test and setup times.
The wheel or its queue can still determine the PR time.
The replay projects 826 s for `core scans`, so its PR timeout rises from 15 to 20 minutes.

On the PR, compare the combined test IDs and skips of the three areas with the base.
Compare the longest area and the whole gate separately. Record cache hits and queue time.
Verify at least 10% less time for the longest area across three interleaved pairs of comparable hosted runs.
