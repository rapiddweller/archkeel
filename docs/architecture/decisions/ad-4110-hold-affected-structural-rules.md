# AD-4110: Hold affected structural rules

The global window inventory cannot explain whether a specific boundary holds.
For example, one unresolved execution from A to B cannot form a cycle by itself.
Add a possible return from B to A. The cycle rule now needs both targets.

In structural mode, Eval uses the existing rule read set and the `PairGaps` hold.
A proven violation still decides FAIL. Otherwise the hold prevents PASS.
The inventory retains all sites, including those outside the rule's scope.

Do not turn every window link into a hold. A link identifies a site for review.
For example, a receiver write does not prove that a written import can change.
The scope check owns this distinction. A second check in the verdict fold would
duplicate it and hold unrelated rules.

Keep the inventory check until every runtime source has a proven scope.
An absent link alone cannot prove that a runtime effect is irrelevant.
Do not add a second resolver or infer permission from a runtime observation.

`a_cycle_rule_reads_windows_on_a_possible_return_path` checks both directions.
`test_a_private_refactor_keeps_the_boundary_but_a_new_crossing_fails` checks
that changing a private implementation needs no new permission.

**Signature scope.** Correct SM10 to match the typed projection. A bound operation
can authorize a crossing without specifying its parameter list. A declared signature
remains binding. An explicit signature check without a measurable subject stays
UNKNOWN (`a_signature_conformity_rule_over_no_declared_signature_is_held_and_never_a_pass`).
