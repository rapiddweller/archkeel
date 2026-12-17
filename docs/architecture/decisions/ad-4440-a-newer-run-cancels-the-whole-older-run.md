# AD-4440: A newer run cancels the whole older run, and the main build publishes in its own run

**Status.** Accepted. Owner decision of Alexander Kell, 2026-12-17, design by the lead. Amends AD-4402 (rules 4 and
5, the `ci.yml` groups), AD-4401 (points A.1 to A.4: the publisher leaves `ci.yml`) and AD-863 (the trigger).
A new workflow file, `main-build.yml`, is approved by the owner in this decision.

## Reason

Measured on `main`, 2026-12-17: CI #3077 (run 50127334010) and #3078 (run 50129084974) were both open.
AD-4402 put a group on each job of `ci.yml`. Such a group cancels an old job only when the same job of the new
run starts. So the jobs of #3077 fell one by one from 18:32 to 18:40, and both runs used runners. The aggregate
`check` had `if: always()`. GitHub documents that `always()` "returns true, even when canceled"
([status check functions](https://docs.github.com/en/actions/reference/workflows-and-actions/expressions#always)),
so #3077 stayed open until its aggregate got a runner. The owner standard is: a new run cancels the old run and
every job in it, at once.

## Decision

1. `ci.yml` has one workflow-level group, `${{ github.workflow }}-${{ github.ref }}-${{ github.event_name }}`, with
   `cancel-in-progress: true`. The job-level groups, the job `publish-main-build` and the input `publish` are deleted.
2. `main-build.yml` ("Publish main build") publishes. `workflow_run` starts it when a CI run of `main` completes.
   Validation runs only for a successful push or a manual dispatch on `main` with `run_id`.
   For both triggers, a read-only job verifies a successful push run of `ci.yml` on `main` in this repository.
   The publisher checks that the build commit is in the history of `main` and downloads the six
   wheels of that run (`actions/download-artifact` with `run-id`; permission `actions: read`). Then
   `tools/publish_main_build.py` publishes with `BUILD_SHA` and `BUILD_RUN_ID` of that run. Only this job has
   `contents: write`.
3. Only the publish job enters `main-build-publish-refs/heads/main`, the previous publisher's group, without cancellation.
   A failed or cancelled run cannot replace a waiting publication. Both triggers use the same group.
   The publisher never moves the main build to an older commit (AD-863).
4. No workflow uses `always()`. Each aggregate (`check`, `PR gate`, `verified`) has `if: ${{ !cancelled() }}`.
   It still runs when a job fails, so a failure is not a skip. A cancelled run skips it and ends at once. Steps
   that saved caches or uploaded logs with `always()` now use `!cancelled()`.
5. Publication now needs the whole CI run to pass, not only the six wheels (AD-4401 point 4). A failed lint or test
   job of `main` leaves the previous complete set public.

## Why this construction

- A workflow-level group cancels the whole older run
  ([concurrency](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)).
  A job of a cancelled run continues only if its `if` is still true
  ([cancellation reference](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-cancellation)).
  With no `always()`, nothing of the old run continues.
- A `workflow_run` run is a run of its own, so the cancel of a newer CI run cannot reach it
  ([`workflow_run`](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_run)).
- Dispatch can select another ref. The validation job accepts dispatch only on `main`.
  The workflow uses its own publisher because older commits read the publication run ID instead of the build run ID.

## Rejected

- Job-level groups (AD-4402): the old run stays open, as measured above.
- A publish job in `ci.yml` with `if: always()`: the docs do not say that a concurrency cancel spares it, and it
  keeps the cancelled run open.

## Limits

- On a busy `main`, a push that comes before CI ends cancels the older run. The main build is published only after
  a quiet period of one CI run. The owner accepts this.
- `main-build.yml` is checked before the merge only by actionlint, the property test and a local run of its check
  step against real runs. Its first `workflow_run` after the merge is the live proof.

## Tests

`tests/test_make_gate.py` (`test_every_concurrency_group_follows_the_standard`: no `always()` in any workflow; no
cancelling group covers a publish job; `test_each_aggregate_needs_every_job_and_fails_closed`),
`tests/test_main_build.py`.
