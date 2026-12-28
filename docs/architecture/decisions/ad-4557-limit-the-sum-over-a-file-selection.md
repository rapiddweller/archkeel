# AD-4557 Limit the sum over a file selection

**Status.** Accepted by the owner on 27 December 2026.

**Reason.** A limit per file does not prevent total code growth when a change adds files.

**Decision.** `limit` with `unit: selection` sums the metric once per selected repository
path. It uses the file inventory of [AD-1870](ad-1870-file-size-is-a-contract-rule.md).
The maximum is inclusive. A violation names the total, the maximum and up to five largest files.
If the inventory is incomplete or empty, or the sum cannot be represented, Eval gives UNKNOWN
with the cause. The loader refuses `applications` because the rule has one total.

For the ArchKeel contract, round the measured line count up to the next 100 to set the maximum.
Use the same rule to lower it. Never delete a useful comment or a check to get below a maximum.

**Rejected.** A second rule kind or a CI script would duplicate the file selector and metric.
Owner and module lookups cannot add evidence to a total over paths.

**Limit.** The Git inventory defines file identity by path. Two selected paths to the same
readable file each count. A link that the inventory cannot resolve keeps the result UNKNOWN.
The [Git pathspec limit](../../rules.md) applies to both units.

**Checks.** `tests/test_scoped_file_limits.py` checks the maximum, a violation, a missing read,
an empty selection, overlapping globs, test exclusions, an unlisted link and `applications`.
