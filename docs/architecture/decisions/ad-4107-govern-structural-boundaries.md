# AD-4107: Govern structural boundaries

**Status.** Product direction for 5.0. Supersedes the product framing in
[AD-2260](ad-2260-doors-and-windows-the-one-model.md). Existing contract commitments remain in force
until an authorized revision changes them.

**Measure deeply. Govern structurally.** The [shipbuilding map](../boundaries-interfaces-evidence.md)
connects the design to its owners and source. A private implementation change that preserves all
commitments needs no architecture edit.

1. Specify ownership, responsibilities, interfaces, allowed dependencies and structural rules.
   The provider publishes capabilities. A consumer selects whole capabilities or a narrower set.
   Only specify a signature or data guarantee when changing it requires an architecture decision.
2. Keep observed calls, fields, bindings, locations and coverage in evidence. Never copy a trace
   into the contract as a permission list. Transport alone grants no member access.
3. Use one model for enforcement, architecture intelligence and engineering observations.
   Eval alone decides binding rules. A metric or observation has no verdict of its own.
   A responsibility statement guides review. It does not prove that the implementation complies.
4. Check first-party production code. Preserve direct external bindings and workspace re-entry.
   Test visibility in Discovery does not select verification inputs.
5. Keep each binding violation and its evidence. A missing fact that can change a decision gives
   UNKNOWN unless a violation already proves FAIL. An approved premise can give CONDITIONAL PASS.
   An empty detector result cannot prove complete coverage.

**New roots.** The shared Writer sets `contract_mode: structural` on `init_contract`.
It does not set the mode on children. Omission on an existing root keeps the previous policy.
Changing the parser default instead would silently change existing commitments.

**Cost boundary.** Before adding language analysis, demonstrate which architectural decision changes.
Keep the observation when no decision depends on further resolution. Do not fix the measured application
to accommodate the analyzer.

**Rejected.** Treating every language construct as a violation obscures architectural decisions.
Automatically granting all observed dependencies would make the implementation its own specification.
Neither approach protects encapsulation.
