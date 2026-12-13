# AD-3431: Name budgets are not carried into 5.0

**Status.** Accepted by the owner. It supersedes the budget parts of
[AD-99](ad-99-facade-and-coupling-budgets-are-contract-ceilings.md) and the budget lines of
[AD-644](ad-644-a-profile-limit-holds-only-what-reads-it.md). It also records the removal of the measurement
budgets with the baseline. Nothing else of AD-99 or AD-644 changes.

**Evidence.** In release 4.0.1 a facade or coupling budget decided against `max_names`
(`ir/interfaces.py:468-500`, `check/validation/public_api.py:766-790`), and a baseline held accepted name sets.
In the 5.0 core nothing decides the budgets: `eval/src/limits.rs` only holds the run UNKNOWN for a declared budget.
No contract, fixture or Studio file of this repository declares one. A declaration that can never give PASS or
FAIL is a trap. An evaluator would be a new capability.

**Decision.**
1. The declarations `facade_budgets`, `coupling_budgets` and `measurement_budgets` are removed. A contract that
   holds one is refused by name (`... was removed in 5.0`, AD-3426 list in `native/contract/src/removed.rs`).
2. The hold of the budgets in `eval/src/limits.rs`, the budget check of the contract crate and the budget
   counters of the contract result are deleted.

**Guarantee that is gone.** A ceiling on the number of facade or coupling names is not enforced in 5.0. The
replacement is the interface: an `interface_boundary` rule and the `through` list of a `requires` entry name what
may cross. A numeric ratchet is not carried into 5.0.

**Frozen grammar.** The entries `NodeDocumentFacadeBudget`, `NodeDocumentCouplingBudget`,
`NodeDocumentMeasurementBudget` and `NodeDocumentBudgetName` of `schema/archkeel-contract-6.schema.json`, and the
properties `facade_budgets`, `coupling_budgets` and `measurement_budgets` of the declarations object, go in the
one regeneration of the frozen file.
