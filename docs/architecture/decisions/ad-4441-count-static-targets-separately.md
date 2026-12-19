# AD-4441 Count static targets separately from verification evidence

A navigation query asks which declaration a written call refers to.
Verification can require stronger evidence. A link to a method declaration
does not identify the implementation that runs.

Report counts a call once in `statically_resolved_calls` when it has a target
and the existing projection accepts it as `resolved` or `source_candidate`.
The latter includes a unique analyzer link or a TypeScript signature with one
indexed target. The `source_candidates` count is a subset of this total.
An ambiguous, missing or unverified link contributes no static target.
Count before grouping by file so an absent position cannot change the total.
Keep incomplete coverage visible. No link changes a verdict.

The Code store carries the count in format 29. MCP returns it in coverage.
Keep the existing resolution, binding and reason for each call. Normal scans
do not request compiler facts. Only the explicit operation can request them.
