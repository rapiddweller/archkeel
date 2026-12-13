# AD-991: Final 5.0 requires the complete system frame

Superseded in part by AD-2260 (window semantics).

Status: accepted. This decision applies only to the final 5.0.0 release tag.

## Decision

Before publication, install the candidate host wheel in an isolated environment.
Run its core against the system contract at the release commit.
Read the rule decisions in the bound system frame.
Each declared part must contain exactly the rules of its contract.
Each rule must have its declared kind and a PASS decision.
Reject a missing, repeated, foreign or undecided rule.
Reject a different commit, contract digest or core binary.
Print the premises that qualify the decisions.

The normal self-check and the rolling main-build wheel keep their present behavior.
They show UNKNOWN and do not require every rule to pass.
The fixture smoke test does not prove the system verdict.
The exit code and badge do not prove the complete set of rule decisions.

## Amendment 2026-11-29: two frames, doors and windows (owner decision D3)

This amendment replaces the original single-frame condition for the final 5.0.0 tag.
[AD-1980](ad-1980-the-final-gate-binds-two-release-frames.md) applies it at publication.

ArchKeel 5.0 releases when, on the pinned frames **ArchKeel self** and **DATAMIMIC CE**, run with the
candidate Linux wheel:

1. 0 FAIL and 0 refusal.
2. Every rule decides its doors (written imports, published names, written types and constructs), as
   AD-1720 defines them.
3. Every window has an approved contract entry, shown as PASS under assumption with its premise id, or a
   code change removed it. A proved `no_effect` window stays in the inventory and needs no approval
   [AD-1860](ad-1860-a-window-with-no-rule-effect-needs-no-approval.md). `WINDOWS-ACCEPTED` is PASS.
4. Every premise has a valid approval: a code owner other than its author approved the change that added or
   widened it, and the approval is bound to the claim contents and inputs.
5. No new window compared with the trusted base: a fixed window does not pay for a new one.
6. The wheel hash, commit, contract digest and rule rows match the published artifact.

DATAMIMIC EE is not a release frame for 5.0.

[AD-2030](ad-2030-the-final-release-keeps-the-window-inventory-and-rejects-new-windows.md)
replaces condition 3. It retains old open windows and requires a complete inventory.

## Limits

GitHub runs the workflow from the tagged commit. A tag at an older commit can use the old
publisher without this check. The release owner must establish an external control before release.
This decision does not establish that control.

The release check binds CE's inside contracts. It rejects system-level rules.
Before the final release, compare FastAPI and bazel_worker with 4.0.1. Release 4.0.1 gave PASS for FastAPI (AD-530); release 5 gives UNKNOWN with 10 gaps, all computed or literal dunder attribute reads (AD-1053, AD-1058). This difference is expected.
These comparisons are separate from the system check.

`tests/test_cli_release_system.py` checks the rule set, decisions and identity failures.
