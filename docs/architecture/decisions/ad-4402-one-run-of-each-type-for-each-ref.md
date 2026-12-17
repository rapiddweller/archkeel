# AD-4402: One run of each type for each ref; a newer run cancels the older run

**Status.** Accepted. The `ci.yml` construction (job-level groups, the publisher in `ci.yml`) is replaced by
AD-4440: one workflow-level group, and the publication runs in `main-build.yml`. Owner decision of Alexander Kell, 2026-12-17 (central standard). Amends AD-674 (point 5),
AD-863 (serialization) and AD-4401 (point A.2). The rules are in [.github/AGENTS.md](../../../.github/AGENTS.md#concurrency-one-run-of-each-type-for-each-ref).

## Decision

Each branch, tag or pull request runs at most one run of the same workflow and event type. A newer run of the
same type cancels the older run and every job in it. The owner decided two exceptions:

1. The main build publication (`publish-main-build` of `ci.yml`, about one minute) is never cancelled during the
   upload. The wheel builds before it are cancelled.
2. In `release.yml`, a newer push of the same tag cancels `verify`, `build` and `draft`. The PyPI `publish` always
   runs to its end.

| Workflow | Group | Cancel |
| --- | --- | --- |
| `pr-gate.yml` | `${{ github.workflow }}-<PR number or ref>-${{ github.event_name }}` (workflow) | yes |
| `full-verification.yml` | `full-verification-${{ github.ref }}-${{ github.event_name }}` (workflow) | yes |
| `ci.yml` | `${{ github.workflow }}-${{ github.ref }}-${{ github.event_name }}-<job>` on `lint`, `area-checks`, `native-wheels`, `check` | yes |
| `ci.yml` `publish-main-build` | `main-build-publish-${{ github.ref }}` (job) | no |
| `release.yml` | `${{ github.workflow }}-${{ github.ref }}-${{ github.event_name }}` (workflow) | push only |
| `area-checks.yml`, `native-wheels.yml` | none: the calling job owns the group | — |

## Reason, with the GitHub documentation

- Each cancelling group contains the event. Without it, a dispatch on `main` with `publish=false` cancelled the
  wheels of a push, and neither run published (review of #2858).
- Each group contains the ref. The old fixed group `ci-main` let dispatches of a feature branch replace the waiting
  runs of `main`: runs 50051319383, 50057809027 and 50059448234 of `main` were cancelled, and no main build was published.

- A workflow-level group cancels the whole older run ("the previous run will be cancelled";
  [Control the concurrency of workflows and jobs](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)).
  A job group without cancel inside that run does not protect the job from the run cancel.
- `jobs.<job_id>.concurrency` is allowed on a job that calls a reusable workflow
  ([Supported keywords for jobs that call a reusable workflow](https://docs.github.com/en/actions/reference/workflows-and-actions/reusing-workflow-configurations#supported-keywords-for-jobs-that-call-a-reusable-workflow)).
  So `ci.yml` can cancel `area-checks` and `native-wheels` as whole called workflows.
- In a called workflow, `github.workflow` is the name of the caller. A group that the caller and the called
  workflow share cancels the caller (same page). Group names ignore case. `release.yml` had `release-<tag>`, and Full,
  called by it, had `Release-<tag>`: the same group. Full now writes its own literal name.
- `ci.yml` has no workflow-level group. Only job groups can cancel a job, and `main-build-publish-<ref>` has no cancel.
  So no newer run cancels a started publication. `publish-main-build` needs `native-wheels` of its own run.
  A cancelled wheel build has the result `cancelled`, and the default `success()` condition skips the publication.
- A published release starts its own run (event `release`). Its group ends in `-release` and has no cancel.
  A tag push run has a group that ends in `-push`. So a tag push never cancels a PyPI upload.

## Rejected

- A workflow-level group in `ci.yml` and `if: always()` on the publisher. The
  [workflow cancellation reference](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-cancellation)
  keeps a running job whose `if` is still true. It does not say that a concurrency cancel takes the same path, and
  `always()` also starts a job in a cancelled run. The job groups need no such assumption.
- A separate publish workflow (`workflow_run`): a seventh workflow file (AD-4401 keeps six).

## Limits

- `ci.yml`: an older run whose jobs are cancelled still runs its aggregate `check` (`if: always()`), which reports
  "A check job was cancelled". The aggregate of the newer run decides.
- On a busy `main`, a push that comes before the wheels finish (about 20 to 30 minutes) cancels them. The main build
  is published only after a quiet period of one wheel build. AD-674 point 5 queued the runs for this reason
  (38 of 40 runs cancelled on 2026-11-17). The owner accepts this.
- Ordering inside one group is not guaranteed for runs that queue close together (GitHub note on FIFO order).
  The publisher still never moves the main build to an older commit (AD-863).

## Tests

`tests/test_make_gate.py::test_every_concurrency_group_follows_the_standard` checks the rules as properties of
whatever workflow files exist. It lists no file names (AD-1251). The workflow inventory test and the `ci.yml` text
pin of `tests/test_main_build.py` are deleted: AD-1251 deleted the reviewed list of workflow files and trigger pins.
