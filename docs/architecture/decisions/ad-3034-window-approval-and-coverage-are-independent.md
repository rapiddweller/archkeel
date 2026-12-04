# AD-3034: Window approval and coverage are independent

Status: accepted. Implements the owner's confirmation of AD-2260 and supersedes AD-1860.

## Decision

Keep each measured runtime window in the inventory. `WINDOWS-ACCEPTED` fails each unapproved
window. Only the contract can approve it.

An execution pair records a missing effect. Keep it as a coverage gap, even if a published module
and a `through` port name its target. A rule reads the gap only within its scope.

## Why

The former no-effect check removed execution pairs from whole-run coverage. A grant names an
allowed written dependency. It supplies neither runtime evidence nor approval.

## Limits and checks

Keep the existing rule read scopes and the legacy treatment of pairs that do not describe
execution. Do not infer a runtime effect or add a new approval path.

The Eval fixture compares a published provider with an empty public list. Both keep the same
execution gap, hold the requires rule, and leave the layout rule clear. The unapproved window
stays in the inventory and fails `WINDOWS-ACCEPTED`.
