# AD-4109: Show engineering observations in Studio

**Reason.** A binding rule decision, an observed site and an incomplete
measurement answer different questions. Studio must let a person read each one.

**Decision.** Add Observations to Engineering review. Read the selected snapshot
through `engineering_review`, with `view=contract` and `section=engineering`.
Reuse the published sites, coverage and holds. Open source through its
snapshot reference. Studio displays the results that Explorer publishes.
Only Eval decides rule verdicts.

Keep written grant `types` when an editor changes the reason or selectors.
Show these types as transport only, with no field rights. Show explicit
`uses` separately. The Contract Writer still owns validation and writes.

**Rejected alternatives.** Do not scan again from Studio or count observations
from partial pages. Do not model transport as an empty member grant.

**Limit.** Read one bounded page at a time. A page reports published rows for
its filters. Missing rows, locations or coverage do not establish absence.
The grant editors display transport types and preserve them as written.

**Evidence.** `test_explorer_contract_basis.py` checks pagination, coverage,
scope and source references. `engineering_review.test.ts` checks the reply
decoder. `test_studio_engineering_review_browser.py` checks the visible
distinctions and the source action. `contract_edit_model.test.ts` checks
the grant summary and preservation.
