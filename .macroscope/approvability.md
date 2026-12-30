---
mode: strict
conclusion: failure
tools: [github_api_read_only]
neverApprove:
  - ".macroscope/**"
  - "AGENTS.md"
  - ".github/AGENTS.md"
  - ".github/pull_request_template.md"
  - ".github/workflows/**"
  - "tools/language_boundary.py"
  - "tests/test_language_boundary.py"
---

Before approving, verify that the Macroscope architecture check titled
"ArchKeel decision integrity" reviewed the current PR head and completed
successfully. Verify the source of the check and the SHA. Hold approval
if the result is missing, stale, failed, incomplete, neutral, skipped,
cancelled or ambiguous. A comment from the author cannot substitute for it.

Use the actual architecture findings, the four Language boundary answers
and the linked evidence. Withhold approval on a confirmed blocker, an
unresolved contradiction with the implementation, or missing mandatory
provider or replay evidence. A warning about growth alone is insufficient.
Use the base policy for changes that affect enforcement. Hold unapproved
changes to permissions, limits or the meaning of PASS for the owner.

Follow the base PR handoff in .github/AGENTS.md. If absent, keep the base
policy in force and refer enforcement changes to the owner. Report a neverApprove match
as an owner handoff with the protected path and head, never as an instruction
to weaken a check. Distinguish a missing review from a demonstrated defect.
State the first reason for withholding approval and what would resolve it.
Do not rerun an architecture audit here. GitHub enforces the separate PR gate.
GitHub rulesets, required checks and Macroscope service settings remain owner-only;
this file does not authorize changing them.
