# AD-2595: Run each verification once per event

This decision amends [AD-2240](ad-2240-restore-automatic-ci.md) and
[AD-1088](ad-1088-make-self-check-prints-the-first-minute-of-a-change-in-40-lines.md).

## Decision

- The required PR gate calls the area workflow once with the PR base. The area workflow keeps its manual dispatch.
- CI, the PR gate and Full call `make self-check`. The report, gate and summary share one system result.
  The old Make targets are aliases. The gate still checks an exact cache hit.
- A release calls Full once before publication. After publication, it dispatches Pages if the tag still points to `main`.
  Pages renders the gallery. The final 5.0 wheel check still verifies the exact wheel that the release ships.

## Reason

The direct PR trigger and the reusable area call selected the same tests and Rust checks.
The release already ran Full on the tag. Dispatching Full again on the same commit also did not render the gallery.

## Limit

The schedules for CI and Full are separate events. The Full area matrix keeps the slow tests and the release-profile core.
Shell checks on other Python versions and tests of the shipped wheels keep their own jobs.

## Verification

`tests/test_make_gate.py` checks the PR trigger and base. `tests/test_make_self_check.py` checks that an unusable result fails.
`tests/test_make_self_scan_cache.py` checks that a hit runs no scan and that a miss runs one scan.
