# Studio S1-S6 on the real Rust core scan (read-only)

- Studio code: PR #2470 branch `studio/react-studio`, head `3eb56b16f`.
- Data: the real scan of `native/` (`archkeel studio --config native/archkeel.toml`, contract `native/architecture-contract.json`), snapshot `1babe686`, scanned tree revision `f206cf497` (stored in the snapshot, table `snapshot.revision`).
- Data path: the snapshot file served by `_ExplorerServer` of the Studio branch. The HTTP replies are unmodified. The server had no freshness callable, so the Rules panel reads `unknown` for freshness; `archkeel studio` would pass one.

| File | Item | What it shows |
|---|---|---|
| 1-system-readable-header | S3, S6 | card names at about 10 px (zoom 0.8); the header shows `source commit not published · contract revision not published` in one row |
| 2-search-result | S2 | the result list for `decide_run` |
| 3-scope-follows-search-call-rows | S1, S2 | after the click the breadcrumb is `System/eval-decide/native.archkeel_eval.run/decide_run` and the function is selected; each outgoing call row shows its expression and site, for example `· Ok · native/eval/src/run.rs:213` |
| 4-rules-panel | S5 | the verdict reason (`The snapshot identity is not available for comparison`) and a Violations list per rule; this scan has no FAIL rule, so a violation site cannot be shown from it |
| 5-struct-fields-not-published | S4 | struct `SystemOutcome`: `Fields: not published`; scope follows the search result |

Correction (head `bf3ece46f`): screenshot 1 was taken before the fit was anchored; it shows the old centred fit that cut the top.
`6-system-top-anchored-readable` is the corrected view of the same snapshot: the first layer (`core`) is at the top, the readable zoom is **0.8**, the smallest card name is 10.4 px, and the content starts inside the view (top and left). The rest of the map is reached with the zoom and pan controls. Measured in the page: zoom 0.8, top inside, left inside, 10 nodes.
The header in this scan reads `source commit not published · contract digest not published`: the served snapshot comes from the Studio branch, which does not yet carry the Data owner's identity fields (#2485).
