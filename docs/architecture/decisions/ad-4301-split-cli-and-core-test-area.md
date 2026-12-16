# AD-4301 Split the CLI and core test area

**Status.** Accepted. The owner approved two areas for CLI and core.

**Decision.** `CLI Rust` owns `test_cli_native_rust*.py`, after earlier specific areas.
`CLI, core and explorer` owns the other files of the former `CLI and core` area.
Both areas observe the core. The PR timeout is 20 minutes for `CLI Rust` and 30 minutes for
`CLI, core and explorer`, because hosted runs of the former area varied by 3.5 minutes.
The Full timeout stays unchanged.

**Reason.** Hosted run 49850913132 took about 18 minutes for the former area.
On a local four-worker run with Studio assets and Chrome, the Rust CLI files used 25.46
summed minutes of 60.61 minutes, or 42%. The other files used 58%.
These sums include setup, calls and teardown. They are not job wall times.

**Rejected.** Splitting all CLI files from the rest put about 74% of the measured time in
one area. A filename hash hides ownership from a person naming a new test file.

**Limit.** Local timings do not prove hosted timings. The larger area took 11.5 minutes locally.
Hosted setup and a cold core build add about 5 minutes, leaving an estimated 3.5-minute margin.
Both jobs build or restore their own core. Review the timeout margin after hosted CI runs.

**Checks.** `tests/test_area_selection.py` and `tests/test_make_gate.py` check ownership
and workflow matrices. Compare collected node IDs before and after the split.
