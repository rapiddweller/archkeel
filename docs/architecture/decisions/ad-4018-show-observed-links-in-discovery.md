# AD-4018 Show observed links in Discovery

This refines [AD-4017](ad-4017-start-discovery-from-observed-structure.md).
The system diagram must show real links before the user selects a file.
Use the existing map layout and selection. Show a bounded sample per part
and report its scope. Keep the searchable inventory in Cards.

Without components, Atlas reads local import sites with two published module
endpoints. Count sites by directed pair. Keep same-module pairs. Do not join
names or infer links across parts. A resolved site is evidence of an import,
not a contract grant. Inferred receivers do not count as written imports.
MCP exposes the same evidence through the paged map and relation queries.

Use one height scale per snapshot. Prefer physical lines. If no line count
exists, use the square root of the distinct import target count so large
outliers do not hide smaller differences. Keep missing values, measured zero
and lower bounds distinct. Part decks do not imply an architectural order.
The measurement rules and Eval verdicts do not change.
