# AD-4053 Query published contract links

**Reason.** A rule summary does not identify all the declarations and
premises that an owner must inspect (#2322).

**Decision.** Add a contract view to the shared engineering review.
Use the snapshot's rule links and matching contract documents. Use module
ownership and component descendants for site scope. Bind each cursor to the
snapshot, filters and freshness. Mark all returned content as untrusted.

**Limit.** A pattern comparison, access and applied premise are different
links. A comparison does not imply acceptance. Do not predict a verdict
after an edit. Eval must check the new revision. Unlocated windows do not
acquire an owner from spelling. A refused scan supplies no verification frame.

**Checks.** `tests/test_explorer_contract_basis.py` checks the two directions,
mounted scope, unlocated windows, gap IDs and cursor rejection.
