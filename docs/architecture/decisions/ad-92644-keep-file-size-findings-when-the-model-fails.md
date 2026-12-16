# AD-92644: Keep file size findings when the model fails

Status: Approved by the architect, December 2026.

## Reason

Two parts declare the same module. The join fails with `DuplicateModule`.
The scan measured two lines in a file with a limit of one. Skipping all rules
lost the violation and changed FAIL to UNKNOWN.

## Decision

Keep the checked contract and its measurements together when the model fails.
Core lends Eval the existing map of rule IDs to `FileSizes`. The `structural-evidence`
interface already grants Eval access to these records. The request shape changes.
The architect must confirm the draft. It adds no permission.

Eval uses one file size check for both cases. It keeps the model failure and
each missing measurement as holds. A measured violation gives FAIL. All other
rules remain open. A PASS still requires the model's proof.

## Alternatives and limit

A second check in Core or Report would duplicate the decision. A substitute
model would invent evidence. Only the independent selection in AD-1870 can
prove a file size violation here. It cannot prove module ownership.

`tests/test_cli_system_duplicate_module.py` checks two measured lines against
limits of one and two. It checks the refusal, the findings and the exit codes.
