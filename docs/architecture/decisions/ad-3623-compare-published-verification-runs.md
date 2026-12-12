# AD-3623: Compare the two saved verification runs

**Status.** Proposed.

A new verdict alone cannot show which findings changed. Studio pages can
omit findings. The SQLite violation row number changes when Core changes
the order of findings. Neither is a reliable way to match findings.

Use the same comparison for Studio and MCP. Read the two saved verification
frames through the existing snapshot leases and projection cache. Compare
the full sets of Core finding IDs. Return counts for newly reported, still
reported and no longer reported IDs. Keep the two snapshot IDs, evaluated
revisions, verdicts, rule counts, scope and gap counts. Compare the published
stream states by part. Missing or ambiguous stream evidence cannot establish
equal coverage.

A missing ID does not prove a fix. A change to a rule, an evidence site or
coverage can change the set of IDs. The comparison does not verify the live
tree, decide a verdict or change the gate. A missing run, missing revision,
incomplete list or ambiguous finding ID prevents comparison.

Keep up to five examples per group and five coverage rows per run. Mark
omissions. Keep whole examples within the 16 KiB answer limit. Studio checks
both snapshot IDs before it shows changes in the verification drawer.

[The comparison tests](../../../tests/test_explorer_comparison.py) exercise
a real rescan, the Studio drawer, reordered findings, coverage loss,
unavailable identities and the answer limit.
