# Studio S1-S6 on the real Rust core scan (read-only)

- Studio code: PR #2470 branch `studio/react-studio`, commit `2aa72e90f` plus the header block change after it (see the PR head).
- Data: the real scan of `native/` (`archkeel studio --config native/archkeel.toml`, contract `native/architecture-contract.json`), snapshot `1babe686`, scanned tree revision `f206cf497` (stored in the snapshot, table `snapshot.revision`).
- Data path: the snapshot file served by `_ExplorerServer` of the Studio branch. The HTTP replies are unmodified. The server had no freshness callable, so the Rules panel reads `unknown` for freshness; `archkeel studio` would pass one.

| File | Item | What it shows |
|---|---|---|
| 1-system-readable-header | S3, S6 | card names at about 10 px (zoom 0.8); the header shows `source commit not published · contract revision not published` in one row |
| 2-search-result | S2 | the result list for `decide_run` |
| 3-scope-follows-search-call-rows | S1, S2 | after the click the breadcrumb is `System/eval-decide/native.archkeel_eval.run/decide_run` and the function is selected; each outgoing call row shows its expression and site, for example `· Ok · native/eval/src/run.rs:213` |
| 4-rules-panel | S5 | the verdict reason (`The snapshot identity is not available for comparison`) and a Violations list per rule; this scan has no FAIL rule, so a violation site cannot be shown from it |
| 5-struct-fields-not-published | S4 | struct `SystemOutcome`: `Fields: not published`; scope follows the search result |

Known limits: when the map is larger than the view at the readable zoom, the fit centres it and the top is cut (screenshot 1). The fit test that needs `ARCHKEEL_STUDIO_REFERENCE_SNAPSHOT` expects the whole scope in view; with a minimum zoom that no longer holds for large scopes.
