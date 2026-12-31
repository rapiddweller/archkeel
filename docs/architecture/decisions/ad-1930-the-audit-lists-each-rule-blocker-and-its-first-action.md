# AD-1930: The audit lists each rule blocker and its first action

**Status.** Superseded by #3254 (`explain.blockers` and direct `verification.*.guidance`).

## Decision

When a report has blockers, its JSON frame adds `explain.audit`. On a system, request
`report --topology --json` to include the joined audit. The `pages` contain up to 100 rows each. Their lengths
sum to `total`. The audit lists each window under its inventory rule and under each rule
that has a link to it. A window that affects two rules has a row for each rule.

Each row names the rule, the blocker and the first action. A row cites the referring site
by `evidence` IDs in `locations` or by a `site` with a file and an optional line. A row can
also name a `route`, including the module where an import route stopped. The row has a
blocker `id` when the core has one. If the core has no site or route, the audit does not
guess one.

The audit copies the action of each window. The window keeps its AD-1900 diagnosis and action.

The audit uses the scope causes of each rule, including the ones after the displayed cause.
It lists each held import and each named missing input. A report refusal shows the reason
from the core when it gives one. The report still keeps the compact `explain.holds` summary.
An unrelated coverage gap does not hide unresolved imports from rules that read them.
The audit gives each absent UML symbol its own typed row. It keeps the route and evidence
when an unproved publication route holds a target-symbol rule.

## Scope

The audit does not change verdicts, window IDs, or the rules that read a window. Issue #2284
is separate. An empty rule target currently holds the shared scope proof. A change to that
proof can change the verdicts of other rules.
