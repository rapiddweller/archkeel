# AD-3402: Fail the native report when Clippy fails

`make native-report` counts warnings only after Clippy succeeds. A Clippy failure prints its
output and fails the target. Warnings remain informational and do not fail the target.

The old pipeline hid a compiler error when no warning matched. A pipeline with `|| true`
cannot distinguish that error from a successful run with zero warnings. A separate gate is not
needed. `tests/test_make_gate.py` runs the target with failed, clean and warning-producing
Clippy commands.
