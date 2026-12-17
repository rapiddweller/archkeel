# AD-2807: Measure file lines without thresholds

Status: accepted

Runner measures selected files without receiving or storing a line limit. Eval reads the limit
from the current contract and decides each rule. Core adds the contract limit to the published
inventory for compatibility. The self-check summary reads over-limit findings from the frame.

This keeps measured evidence independent of the threshold. It also retains shared listings and
reads across overlapping selections. We reject putting the threshold in FACTS because that ties
evidence to a rule revision. We reject recomputing violations in the summary because Eval owns
that decision, including scoped limits.

The inventory remains keyed by rule selection. This change does not make collection independent
of selections. The core scan and Eval tests check changed limits, shared reads and unreadable files.
