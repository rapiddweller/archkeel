# AD-2240: Restore automatic CI

Status: accepted. Owner decision, 2026-12-01. Ends [AD-2180](ad-2180-ci-runs-nightly-and-by-hand.md).

Run the PR gate and area checks on pull requests. Run CI on each push to `main`.
Keep the nightly and manual runs. The PR gate takes its base SHA from the pull request
or from the manual input. Area checks run both directly and through the PR gate.

The owner restores branch protection, including the required `PR gate` check and
`enforce_admins`, after this change merges. The Windows cache check stays nightly and manual.

Verification does not stop at the first failure. Independent checks run to completion; a failed
build can block checks that need it. The aggregate lists failed jobs, steps and test names.

**Amendment.** CI no longer runs nightly because main pushes already run the same checks.
The manual run stays. Full still runs nightly.

**Amendment.** Full now runs the Windows cache job on its nightly main schedule. The area checks run through their callers only.
