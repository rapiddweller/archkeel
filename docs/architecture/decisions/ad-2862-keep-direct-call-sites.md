# AD-2862 Keep every direct site in a symbol query

Two calls in one function have the same endpoints. The traversal in
[AD-3626](ad-3626-trace-code-changes-through-published-calls.md)
used one entry per endpoint for both the answer and the next step.
It lost the second site. It also skipped calls to the seed itself.

For a symbol query, return each evidenced direct call with its own
resolution, references and available binding and reason. Expand each
definition once. Never expand a recursive call back to the seed.
Keep the path and edge limits. A limit still gives a gap.

Indirect paths and change impact still choose one shortest path per
definition. Prefer a resolved path on a tie. A candidate remains a
candidate. This change uses published edges only. It adds no binding
and cannot change a verdict.

`tests/test_explorer_call_paths.py` checks both directions, a recursive
call, two sites with different resolutions and the change impact tie.
