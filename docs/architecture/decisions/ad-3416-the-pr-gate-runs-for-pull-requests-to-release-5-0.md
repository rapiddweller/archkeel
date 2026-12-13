# AD-3416: The PR gate runs for pull requests to `release/5.0`

Status: accepted. Owner approval: the 5.0 delivery mandate, D0. Extends [AD-2240](ad-2240-restore-automatic-ci.md).

## Decision

The workflow `pr-gate.yml` also starts for a pull request whose base branch is `release/5.0`.
It starts for the same events as before: opened, synchronize and reopened.
No new workflow file and no second gate exist. The check name `PR gate` stays.

## Reason

Work for version 5.0 merges into `release/5.0`, not into `main`.
Before this change the gate ran only for the umbrella pull request from `release/5.0` to `main`.
A pull request to `release/5.0` had no hosted check, so a red state was found late.

## What the gate reads

- The base is the base commit of the pull request (`github.event.pull_request.base.sha`).
  The selection of areas, the new-file check and `PR_BASE` use it, so they read `release/5.0`, not `main`.
- `tools/fetch_history.py` (AD-1222) still fetches `main`. `main` and `release/5.0` share history
  (merge base `f98007a62`), so the merge base with `main` exists.
- The caches that the gate restores are saved by runs on `main`. A pull request to `release/5.0` finds the key of
  the native tree only when `main` has the same tree. A miss builds the core and the compiler facts as for any
  pull request whose tree changed: slower, not wrong.
- No job reads the base branch name. The publishing jobs stay limited to `refs/heads/main`.

## Not changed

`ci.yml` still runs on each push to `main` and on schedule. A push to `release/5.0` does not start it.
Branch protection is a setting of the repository and stays with the owner.
