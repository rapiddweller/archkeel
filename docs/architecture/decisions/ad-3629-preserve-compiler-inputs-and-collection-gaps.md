# AD-3629: Preserve compiler inputs and collection gaps

**Status.** Proposed for 5.0.

A default scan root of `src` hid files that the TypeScript compiler selected.
Use the detected project directory as the boundary. Keep explicit roots.
The compiler also checks which Git test files it supports. Refuse an invalid
option before publication. Keep the collector's reason when a partial index
can still answer a query.

Use one evidence index for Python call counts and navigation. Store query
counts when the snapshot is complete. Reuse its identity after the publication
check. Keep both checks around a Git comparison. Only omit the compiler digest
for an explicit single Python or Rust scan. An unknown scope still needs it.

Check [selection, gaps and reuse](../../../tests/test_mcp_code_analysis.py)
and [paths with missing evidence](../../../tests/test_explorer_call_paths.py).
