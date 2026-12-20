# AD-4444 Preserve target hold evidence in Base

A target hold explains why an import target remains unknown. Report keeps
the total and truncation flag of the hold list in the verification view.
The overall topology has separate limits. Its counts cannot tell the reader
how many holds were omitted. An empty page can still have a positive total.

Report registers a source location only when the hold and evidence identify
the same known part and no reference to that ID conflicts or lacks a part.
A bare evidence ID cannot identify a source across parts. An ambiguous hold
remains visible without a link. The verdict stays unchanged.

Store format 31 requires these bounds. Rebuild older snapshots because
the reader cannot recover omitted counts from their rows.

The Report tests for target holds check missing items, conflicting IDs and
qualified locations. `tests/test_explorer_target_hold_query.py` checks the
reader, paging and Studio links.
