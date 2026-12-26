# AD-3168 Keep Git listing warnings in coverage

Status: Accepted.

Git can exit with status 0 after it fails to read an ignore file. An exception in that file can
make an untracked source visible. If Git misses the exception, ArchKeel can miss a violation.

The runner keeps the diagnostic from the Git listing. The collection has partial coverage and a
gap that includes Git's diagnostic. A known violation still gives FAIL.
The runner turns off Git tracing, including the Trace2 targets that Git can read from its global
configuration. Trace output contains times and process IDs.
The runner sorts the diagnostic lines and reports up to five lines and the total when it truncates
the list. The inventory digest binds whether Git warned. Without a warning it uses the same inputs as before.

Git does not give a typed error code or path for this warning. The runner uses the presence of
stderr and does not parse the warning. `git status` also exits with 0 and omits the same path.
Trace2 gives the message and its format, but no typed cause or path. A separate tree walk would
have to repeat Git's ignore decisions to find the directories where Git reads ignore files.

The gap covers the full Git inventory. A warning about a global excludes file or a directory
outside the scan roots can therefore hold an absence rule. A directory that Git ignores and does
not visit gives no warning. Existing refusals of incomplete Java listings stay in effect.
TypeScript reports the gap. This change does not bind TypeScript reads of Git-ignored files to the
store key. That defect belongs to #3013.

On macOS, the Git launcher can warn with a temporary `xcrun_db-…` path when its cache is not
writable. The result is UNKNOWN when the rule needs complete coverage. The gap shows the reason.
Allow the sandbox to read and write the system temporary directory named in the diagnostic.
Then scan again. A reused store can show the diagnostic of the scan that built it while Git
continues to warn.

Tests: `tests/test_ignored_sources.py` checks unreadable ignore files, a tracked violation, store
identity and tracing. `git_tests.rs` checks the summary limit.
