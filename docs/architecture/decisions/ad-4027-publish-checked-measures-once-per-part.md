# AD-4027 Publish checked measures once per part

The owner approved physical lines in Discovery and checked file measurements
in Studio and MCP. AD-1870 defines the line endings and the separate rule scope.

Model checks the file inventory, call totals and known calls once. It returns
the total and the corresponding rows together. Core passes those rows to Report.
The total for one part cannot represent a system. A missing measurement is not zero.
Do not count call edges in Studio. One call can have more than one edge.

Atlas uses the same file values in Skyline, Fingerprint and Strata. The default
Skyline district shows one group. The overview remains available. A typing
position is a place for an annotation, not proof of type safety.

`test_explorer_map_metrics.py` checks the shared projection.
`test_studio_atlas_browser.py` checks selection and missing values.
