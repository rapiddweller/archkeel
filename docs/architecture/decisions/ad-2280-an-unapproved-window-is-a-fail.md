# AD-2280: An unapproved window is a FAIL

Status: accepted. Decided by the owner, 2026-12-01.

This decision makes AD-2260 rules 3 and 9 exact in the report.

1. Each observed window has an approval in the contract or it is a FAIL.
2. A FAIL detail names the window id, its site and its diagnosis kind.
3. An incomplete inventory with no known FAIL stays UNKNOWN.
4. A PASS that rests on approvals names each approval premise id in `premise_ids`.
   A PASS with no windows is a proven PASS and names no id.

Reason. An unapproved window is a known open risk. A known risk is not a measurement gap.
A no-effect reading is a camera. AD-2260 rule 6 rejects a camera as proof.

Rejected alternatives.

- Keep UNKNOWN for an unapproved window. This hides a known defect.
- Let no-effect analysis grant a PASS. This uses a camera that the rule rejects.
- Add a new report field for approved window ids. The frame already has `premise_ids`.

Limit. The collector still emits the same window inventory. A new typed site kind enters through
`Window`, so the decision needs no kind-specific branch.

Tests. `test_cli_native_windows.py` checks unapproved FAIL, complete PASS with no ids, and an
unread source UNKNOWN. `test_cli_typescript_window_patterns.py` checks approved PASS with its
premise id and FAIL after the reviewed site changes.
