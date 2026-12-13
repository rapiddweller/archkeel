# AD-3035: Independent Eval holds survive together

Status: accepted. Implements D2 and [AD-2260](ad-2260-doors-and-windows-the-one-model.md).

## Decision

Keep the crossing assessment and the scope receipt for a non-written `complete_requires` rule.
Keep each receipt check that has its own evidence. Read component coverage only when the scan supplies bound roots.
Keep coverage, profile limits, missing inputs, and unsupported premises alongside proven violations.

The first hold can name the primary reason. It cannot stop other applicable checks.
Do not treat a missing prerequisite as evidence of a second failure. For example, missing roots do not prove that a component lies outside those roots.

## Audit

| Area | Check | Classification | Reason |
|---|---|---|---|
| `scope_order`, `receipts` | Crossing assessment, scan inputs, file inventory, planning, and ownership | Independent | Each check has its own evidence. The crossing assessment cannot replace the scan receipt. |
| `scope_receipt`, `receipts` | Domain coverage and empty selections | Dependent | Domain coverage needs bound roots and a supported layout. An incomplete listing cannot prove the selection empty. |
| `scope_receipt`, `direction` | Subject checks, publication, and proven violations | Independent | A separate hold cannot erase an observed finding or a subject check. |
| `direction`, `requires*` | Missing target names, publisher lookup, and grant alternatives | Dependent | An unresolved binding cannot prove absence. A publisher lookup needs a bound route. A matching grant settles the grant alternatives for that crossing. |
| `written_coverage`, `gap_effects` | Available written sites, owners, and rule effects | Independent | Keep available evidence. A failed inventory already explains its generic absence. A rule reads only evidence within its scope. |
| `proof`, `limits` | Coverage causes and affected symbol subjects | Independent | One capability can hold several components. Keep every affected subject. |
| Construct and publication receipts | Observed findings, inventory gaps, and absence checks | Independent findings; dependent absence | Keep findings and gaps together. An incomplete inventory or unresolved identity cannot establish absence. |
| `uml`, `uml_scope` | Import coverage and closed-scope findings | Independent | An extra observed module or relationship can fail the target beside an import hold. Comparing items inside a scope still needs a bound scope owner. |
| `run`, `decide` | Proven findings, test scope, and unapproved premises | Independent | Precedence and the primary reason summarize the evidence. A pass proof requires a model. |

## Check

Combine unresolved crossings, missing roots, and a proven violation.
Combine missing roots with a planned component and ambiguous ownership.
Check that work-tree and producer holds, separate premise kinds, and a test-scope hold beside a missing model all survive.
Check a closed UML scope with missing Rust import coverage and an unlisted module.
Reverse two components with symbolic ports and public entries. Both orders must keep the same affected subjects.
