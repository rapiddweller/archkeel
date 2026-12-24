# AD-4467 Show the store timings of each scan in the MCP session

**Status.** Accepted. Alexander Kell, 24 December 2026 (#3039, #3043). Amends [AD-4442](ad-4442-measure-the-store-publication-path.md).

## Context

The first definition answer of the MCP server takes 41 s cold on the ArchKeel repository (#2632).
`session_info` showed only whole seconds while a scan was pending. Nobody could tell which stage
used the time: the startup check, the Base scan or the Code scan. A benchmark (`make bench`) must
read these three times for one session, cold and warm.

## Decision

1. `check-identity` accepts `timings`. When it is set, Core writes one
   `archkeel-core-store-timings-1` line on standard error: layer `identity`, phase `check_identity`.
   The value comes from the same `PhaseClock` as the other store timings.
2. The shell sets `timings` on each `check-identity` and `scan --store` request of a store
   selection (`current_store`). This amends the AD-4442 rule "leave timing off for ordinary
   requests" for these two requests only. The lines change no receipt and no stored data.
   `exchange` keeps the store timing lines out of the error text, so a refusal on standard error
   stays a typed refusal. The reader gives an error of the timing observer to the observer as the
   timing `error` and reads on: a diagnostic never stops a core call.
3. The shell reads the lines while the core runs (`observe_store_timings`). It groups them by store
   selection (`store_selection`) and by root. It adds no clock of its own. A store selection is one
   `current_store` call, or the first code query of the code index: its identity check, the
   publication and the check after it. A nested selection of the same root joins the outer one.
   `last` keeps one selection. In a verification session the first code query replaces the
   start-up selection, and its `base_scan_seconds` is the Discovery Base of the code index.
4. `session_info` shows `scan_timings` with three selections of the same shape: `start` (the
   start-up scan of the session; a code query or a rescan never replaces it; `null` in a `--code`
   session), `running` and `last` (the last finished selection). A client reads the start-up scan
   without polling during the scans (#3042). Each selection has these totals:

   | Field | Sum of the interval samples with layer | `null` when |
   |---|---|---|
   | `startup_check_seconds` | `identity` | the 2 s check cache answered all checks |
   | `base_scan_seconds` | `base_verification` or `base_discovery` | no `scan --store` ran |
   | `code_scan_seconds` | `code` | the scan did not publish the Code layer |

   `samples` keeps each interval sample: `layer`, `phase` and `seconds`. The breakdown lines of
   AD-4442 lie inside the intervals. The shell does not add them to a total. `error` names the
   first unreadable timing line. Then all three totals are `null`, because the line can belong to
   any stage.

`null` means that the stage did not run. It never means 0 s.

## Rejected alternatives

- A shell timer around each core call. It is a second timing mechanism, and it adds the process
  start to the stage.
- Report the startup check from the `identity_and_probe` phase of `scan --store`. A warm start runs
  no `scan --store`, so it would report nothing.
- Timings on request only. The MCP server has no caller that asks, and the cost is a few lines on
  standard error for each request.

## Limit

- The values are core wall times. They do not include the start of the core process and the shell
  work between two core calls.
- The CLI `--timings` and the MCP session measure different runs. Two runs give different times.
  The tests compare the MCP values with the lines of the same core run.
- A peer root of `compare_graphs` is not shown. `session_info` shows the bound root only.

## Tests

- `phase_timings.rs`: `the_identity_check_is_one_named_interval`.
- `tests/test_mcp_scan_timings.py`: a cold start on a fixture shows the Base scan; a warm start shows
  the startup check only; with `--code`, the first code query shows all three stages; the values
  equal the lines of the same core run; a nested selection joins; an unreadable line hides the
  totals; a refusal after a timing line stays a typed refusal; the first code query of a default
  start shows the Code scan, and a second query does not replace it; an observer that raises
  neither blocks nor fails the core call; after the first code query `start` still shows the
  Verification Base of the start-up scan.
