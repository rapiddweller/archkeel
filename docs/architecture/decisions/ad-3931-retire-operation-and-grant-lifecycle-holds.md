# AD-3931 Retire operation and grant lifecycle holds

The owner retires the operation and grant lifecycle obligations in AD-3636. This decision
supersedes its open disposition for those fields. It also applies to methods.
The marker-6 projection now gives `Operation.lifecycle` and `Grant.lifecycle` the fate
`Projected`. No other path reports them, so no hold and no finding remains for these fields.

An operation or grant marked `planned` expresses declared intent. ArchKeel does not verify
its absence from code and does not report `lifecycle.planned_built` for it. A planned
operation that is already built can therefore go unreported.

The `complete_requires` rule still refuses imports covered by a planned operation or grant.
A built declaration that names a planned type still reports `lifecycle.planned_referenced`.
The lifecycle checks and incomplete-evidence holds for types and constants remain as in AD-3636.

Keeping the holds was rejected because the owner accepts the narrower guarantee. Retiring
the type and constant holds was rejected because their evidence is already checked.
To undo this decision, restore the operation and grant holds at their source, or implement
evidence-based checks before retiring them. The contract and native scan tests cover the
retired holds and the retained safeguards.
