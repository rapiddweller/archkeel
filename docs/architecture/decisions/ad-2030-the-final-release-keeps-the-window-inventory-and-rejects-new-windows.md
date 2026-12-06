# AD-2030: The final release keeps the window inventory and rejects new windows

Superseded in part by AD-2260 (window semantics).

Status: superseded by [AD-2260](ad-2260-doors-and-windows-the-one-model.md): release condition A, the trusted-base comparison and the two-frame approval gate are deleted. Earlier status: accepted. This decision amends [AD-991](ad-991-final-5-0-requires-the-complete-system-frame.md)
and the condition in [AD-1980](ad-1980-the-final-gate-binds-two-release-frames.md).
It applies to the final 5.0.0 release on ArchKeel self and DATAMIMIC CE.

## Reason

The measured 5.0 roadmap reports 5,137 open self windows. Its operation probe found no complete
proof for 1,500 open pairs. The roadmap does not support a path to zero open windows for 5.0.
Projects can adopt ArchKeel by recording existing windows and rejecting new open routes.
Written dependencies and other doors must still have complete decisions.
Reject a count budget because it lets a removed window hide a new one.

## Decision

- Require zero FAIL, zero refusals and a decision for every required door rule.
  Each premise still needs approval from a code owner who did not write the claim.
- Block each unsupported rule, including each contract hygiene finding. Apply
  [AD-2120](ad-2120-the-release-gate-reads-typed-scope-holds.md) to undecided scope.
  Refuse unknown fields or blocker kinds. The core reports system scope completeness separately
  from the display text, which can explain an UNKNOWN inventory even when the scope is complete.
- Read `WINDOWS-ACCEPTED` as the window inventory. Require a complete inventory for each part.
  Check the number of rows against the core's coverage record. A missing or incomplete inventory blocks.
- Compare the ordered caller and target module pair with the trusted base. A script writer
  outside the scan uses its cited file as its module identity.
- A new open pair blocks. A closed pair that becomes open also blocks.
  A change to an open pair stays visible with the old and new window IDs.
- [AD-1860](ad-1860-a-window-with-no-rule-effect-needs-no-approval.md) closes a window when the
  core proves `no_effect`. List new pairs without rule effect with their IDs. These pairs do
  not block unless they become open. A closed pair with the same state can keep its new ID.
- If the frame does not bind both endpoints, use the stable ID and the existing move proof.
  Missing pair evidence must not make a changed open identity pass.
- Keep split pairs new unless a one-to-one proof binds the old and new code and compiler evidence.
  One old pair cannot pay for two new pairs.
- Keep the core verdict. An inventory with old open windows can remain UNKNOWN.
  Report the open count and each open window with its diagnosis and first action.

The gate uses the same wheel, contract and approval checks as AD-1980. It does not advance a base,
approve a claim, change a verdict or require the open count to reach zero.

The ratchet detects a new open runtime route. A different diagnosis or citation on an open pair does
not make a new route. A change to an approval still needs the required independent review.

`tests/test_cli_release_gate.py` checks the gate and its report. The release comparison tests
check the evidence required for a move.
