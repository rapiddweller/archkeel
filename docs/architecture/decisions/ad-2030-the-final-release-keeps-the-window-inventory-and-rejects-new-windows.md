# AD-2030: The final release keeps the window inventory and rejects new windows

Status: accepted. This decision amends [AD-991](ad-991-final-5-0-requires-the-complete-system-frame.md)
and the condition in [AD-1980](ad-1980-the-final-gate-binds-two-release-frames.md).
It applies to the final 5.0.0 release on ArchKeel self and DATAMIMIC CE.

## Reason

The measured 5.0 roadmap reports 5,137 open self windows. Its operation probe found no complete
proof for 1,500 open pairs. The roadmap does not support a path to zero open windows for 5.0.
Projects can adopt ArchKeel by recording existing windows and rejecting each new one.
Written dependencies and other doors must still have complete decisions.
Reject a count budget because it lets a removed window hide a new one.

## Decision

- Require zero FAIL, zero refusals and a decision for every required door rule.
  Each premise still needs approval from a code owner who did not write the claim.
- Read `WINDOWS-ACCEPTED` as the window inventory. Require a complete inventory for each part.
  Check the number of rows against the core's coverage record. A missing or incomplete inventory blocks.
- Compare each window ID with the trusted base. A new ID blocks unless the existing move proof
  identifies the same window. A removed window does not pay for a new one.
- Keep the core verdict. An inventory with old open windows can remain UNKNOWN.
  Report the open count and each open window with its diagnosis and first action.

The gate uses the same wheel, contract and approval checks as AD-1980. It does not advance a base,
approve a claim, change a verdict or require the open count to reach zero.

`tests/test_cli_release_gate.py` checks the gate and its report. The release comparison tests
check the evidence required for a move.
