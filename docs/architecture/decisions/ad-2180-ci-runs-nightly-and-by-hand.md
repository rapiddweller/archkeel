# AD-2180: CI runs nightly and by hand

Status: ended by [AD-2240](ad-2240-restore-automatic-ci.md). Owner decision, 2026-12-01.
Pauses the automatic CI triggers and the required check in [AD-674](ad-674-three-gate-tiers-and-merge-only-on-green.md)
and [AD-1270](ad-1270-the-merge-tools-are-deleted-and-github-enforces-the-pr-gate.md).

## Why

Large changes need a shorter review and merge cycle. The owner accepts local verification as the
merge condition during this period. Codex review stays active through its GitHub App.

## Decision

- Use the local gate in `CONTRIBUTING.md` before merge.
- Run `ci.yml` nightly on `main` at 02:00 UTC or by hand. A push to `main` starts no check.
- Run `pr-gate.yml` by hand on the selected branch with a full base commit SHA. Direct dispatch
  of `area-checks.yml` runs all areas. Both workflows keep their jobs and limits.
- Run `windows-cache.yml` nightly on `main` at 02:43 UTC or by hand.
- Keep Full verification, release and native wheels on their current triggers.
- The owner changes branch protection after this PR merges.

## Effect and known gaps

- Automatic Windows native checks and the Full matrix run nightly. A manual dispatch can run
  them sooner. Main breakage can remain unseen for up to 24 hours, plus runner queue time.
- Main CI saves the Rust build cache by commit and the release core by native tree. It also
  saves the self-check frame and input-keyed scan result. Only tested snapshots receive these
  entries. Manual PR checks can need an older Cargo cache, a rebuild or a new scan.
- Full and the 5.0 release restore compiler-facts work from main. They can start with older
  work or a cold cache before nightly CI refreshes it. A cold scan can hit its existing limit.
  The nightly Windows cache can also lag a lockfile or toolchain change.
- Release calls Full on its own tag and takes the wheels from that run. Native wheels build
  and test those artifacts in the same run. Neither needs a successful per-push run.

## Revert

Revert when the owner says, at the latest before the 5.0 release run.

1. Revert this workflow, inventory and documentation change to restore the previous triggers.
2. Restore `PR gate` as a required check on `main`.
3. Restore `enforce_admins` on `main`.

The owner does steps 2 and 3 after the automatic PR trigger is available again.

**Amendment.** Full now runs the Windows cache job on its nightly main schedule. It does not run by dispatch.
