# AD-3615: Publish stream coverage beside rule verdicts

**Status.** Proposed for #2615. This changes the Studio gap order in AD-3507.

**Problem.** A run can have a failed rule, no UNKNOWN rules and many undecided
accesses. A client cannot derive coverage from the rule counts or one page.

**Decision.** Report copies each part's measured source, window and source-call
states into verification. Missing states give no measurement. Report counts
undecided access rows, distinct cited evidence IDs and applied premise rows
before pagination. Eval retains sole authority over every verdict.

Each rule and access cause has one example. The example keeps the evidence
and available locations. The full access list stays in access_conformance.
A collection gap links to a rule only through its published hold or window
ID. A window and a collection gap with the same ID describe one observation.

Studio and MCP read the same verification query. Studio uses native order to
show contract holds before long lists of collection gaps. An indexed location
can open the corresponding source in the selected snapshot.

**Limits.** An example cannot describe all receivers in a group. A source
call stream can be unrequested in validation and partial in Explorer.
No coverage claim extends to deferred boundary checks.

**Rejected.** Adding windows and gaps counts the same evidence twice.
Counting in each client loses rows outside the current page.

**Checks.** Run the report verification tests, the core scan tests for an
authorized repository and a published window, the Explorer verification
query tests and the Studio verification model tests.

Prefer the first example with a measured source location for each access cause.
Keep the first example if no site has a location. Count every undecided row.
