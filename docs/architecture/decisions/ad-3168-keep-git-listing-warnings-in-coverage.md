# AD-3168 Keep Git listing warnings in coverage

Status: Proposal.

Git can exit with status 0 after it fails to read an ignore file. An exception in that file can
make an untracked source visible. If Git misses the exception, ArchKeel can miss a violation.

The runner keeps the diagnostic from the Git listing. A collector that uses this listing receives
partial coverage and a gap that includes Git's diagnostic. A known violation still gives FAIL.
The inventory digest includes the diagnostic so a stored verdict cannot survive a change in coverage.
Without a diagnostic the inventory digest uses the same inputs as before.

Git does not give a typed error code or path for this warning. The runner uses the presence of
stderr and does not parse the warning. `git status` also exits with 0 and omits the same path.
Trace2 gives the message and its format, but no typed cause or path. A separate tree walk would
have to repeat Git's ignore decisions to find the directories where Git reads ignore files.

The gap covers the full Git inventory. A warning about a global excludes file or a directory
outside the scan roots can therefore hold an absence rule. A directory that Git ignores and does
not visit gives no warning. Existing refusals of incomplete Java listings stay in effect.

Tests: `tests/test_ignored_sources.py` checks unreadable ignore files, a tracked violation and
the identity of the stored result.
