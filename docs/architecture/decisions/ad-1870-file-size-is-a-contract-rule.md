# AD-1870 File size is a contract rule

**Status.** Accepted by the owner (D4=A, M6.3, #2304). This decision amends
[AD-314](ad-314-source-files-have-at-most-500-lines-and-legacy-files-only-shrink.md) and
[AD-1088](ad-1088-make-self-check-prints-the-first-minute-of-a-change-in-40-lines.md).

**Reason.** The self-check prints the size of a file, but the measurement cannot fail the gate.
An architecture contract must state and enforce the limit. Duplicate logic remains a measurement.

**Decision.** Contract 3.26.0 adds `file_size`. Each contract sets its project budget with the
required `max_lines` field. There is no default. The rule reads the current work tree independently
of a language collector. `source.include` and `source.exclude` select repository-relative paths.
The scan uses Git glob pathspecs over tracked files and unignored untracked files. The contract
controls whether it selects test or generated files. The core has no built-in exemptions.
It counts physical lines in UTF-8 files with the existing Python `splitlines()` semantics.

- FAIL: at least one file exceeds `max_lines`. The violation gives the path and the line count.
  A missing file cannot hide a violation in a file that the scan reads.
- UNKNOWN: the scan cannot list or read the full selection, or the selection contains no files.
  The frame gives the missing input. An unreadable file does not count as zero lines.
- PASS: the scan reads every selected file and each file is at or below the limit.
  The rule reads no runtime windows.

**Rollout.** The native, shell and Studio self-contracts adopt the 500-line budget together when
M7.4 splits the last oversized file (owner decision D4). [PR #2340](https://github.com/rapiddweller/archkeel/pull/2340)
lists the 21 files. Until then, the existing self-check reports file size as a measurement.
At adoption, the three selectors preserve the `tools/file_size.py` scope, including its two
report asset exclusions. The self-check summary then reads the counts from the core frame.
Only contracts that declare `file_size` request the independent rule inventory.

**Owner amendment (2026-12-15).** Discovery also reports physical lines as an observation.
Snapshot counts the UTF-8 bytes that supply the digest with the same `line_count` function.
Collectors attach this optional value to each file fact. Report preserves it for Studio and MCP.
An empty file has zero lines. An unavailable or conflicting count stays unknown.
This observation never establishes rule coverage. Only Eval decides the rule.

[AD-4](ad-04-module-length-alone-does-not-justify-a-split.md) still governs the fix. Split source
only at a real responsibility seam. Never split by line number or publish an internal helper to
make a split work. Change the source or generator for emitted files. Never split the output by hand.

**Rejected.** Count the modules in the language reply. That omits files such as styles, fixture
helpers and tests. A complete language reply does not prove that the size rule read each file.
Add a baseline or exemptions for oversized self files. That hides the failures M7.4 must fix.

**Limit.** The rule needs a Git work tree and reads only files inside the scan root. A selected
file that exceeds the scan read budget or resolves outside the root is a missing input.
