# GitHub Actions

Follow the [goal](../AGENTS.md#goal) and the [decision rules](../AGENTS.md#who-decides).
The gate enforces Eval's binding decisions. Never turn engineering observation counts into a second gate.
Keep the Macroscope architecture review independent of the PR author. Follow the
[language boundary](pull_request_template.md#language-boundary) for all shared code.
A green PR gate cannot clear a confirmed ownership violation. Before relying on
Macroscope, verify a completed review of the current head. A skipped, neutral,
cancelled or stale result provides no clearance. Inspect changes to the check
definition against the base policy. Never let a PR weaken its own review.

## PR handoff

1. Claim work for this PR and SHA. Read decisions and outstanding evidence first.
   Record the exact base and head. A local patch needs a publishing agent with the
   actual checkout. For an assigned internal work branch, run the applicable
   [verification](../CONTRIBUTING.md#before-you-push), push reviewed changes by
   fast-forward and open or update one draft PR. Preserve other contributors' work.
   Never push to main, force-push, bypass hooks or create a trigger-only commit.
2. A separate reviewer checks the final remote diff and replays counterexamples.
   Attach the source location, command, observed result and base/head selection
   comparison where applicable. Separate local results from CI. Resolve a thread
   only after verifying its fix on that SHA. Follow CONTRIBUTING before Ready.
3. Compare inherited findings on identical inputs. Track unrelated baseline debt
   once with an owner and reproducer. Block regressions, affected claims, missing
   proof and in-scope debt. Do not waive absolute self-check, CI or release gates.
4. After PR CI finishes, read each latest check for that SHA again. If a review
   waited on CI, publish the missing evidence and request a supported recheck
   once per new evidence set. Never infer approval from elapsed time or CI alone.
   Route missing access, quota or unavailable rechecks to the responsible operator.
5. Apply the base [approval policy](../.macroscope/approvability.md) and any stricter
   head policy. Check old and new paths, including moves and deletions. A change to
   enforcement or a neverApprove path goes to the owner for exact-head review and
   manual integration. It cannot approve itself. A human decision cannot override
   a required check. If GitHub requires an ineligible check, report the ruleset
   conflict. Do not retry the same input or bypass protection.
6. Only the board orchestrator can merge an ordinary internal PR into main after
   all gates pass. Recheck current base, head, required checks, independent review,
   threads, policy and board veto immediately before merging with expected head SHA.
   A changed head invalidates approval. Verify the resulting merge SHA and main CI.
   An unknown result never authorizes a merge.

## PR budget

PR CI has a 15-minute end-to-end budget. Measure from the triggering PR event
through completion of all required checks on that head, including queueing,
preparation, builds and the final gate. Report an incomplete run as unverified.
Main, nightly and release pipelines have separate budgets. Preserve all required
tests, assertions, coverage and platform guarantees. A timeout is not a speedup.

Reuse one verified frame for identical inputs. Coordinate Cargo builds and reuse the shared compiler cache.

A job has no condition that
can skip it; only an aggregate job uses `if: ${{ !cancelled() }}`. No workflow uses `always()`: it keeps a cancelled run alive
(AD-4440). The exceptions are the main build publisher of `main-build.yml` (AD-824, AD-1223, AD-4401, AD-4440), the two events of `release.yml`:
a tag push drafts, a published release uploads (AD-4401), and the platform selection of `_wheels.yml`:
with `scope: pr` (the PR gate) the macOS job skips and the Linux job builds and accepts only the
manylinux x86_64 wheel (AD-4420); with `scope: main` (main merges, B3) only manylinux x86_64 and
macOS arm64 run; nightly and release runs use `scope: all` for all five non-Windows wheels (#2911), and the plan of `check.yml` (the one PR pipeline, #3024): the job `plan` selects the jobs from
`tools/select_areas.py` `PLAN_RULES`, and a job that the plan does not select skips. The aggregate `PR gate`
fails when a selected job does not succeed or a job that the plan did not select runs. On a draft PR
(C3), `Draft checks` replaces `PR gate` and checks only the planned fast checks. Do not add temporary or diagnostic workflows;
use existing Make targets or dispatch Full verification. A new workflow file needs the owner's
approval in its PR text: no test lists the workflow files (AD-1251).

Run hosted checks for a PR with the existing workflows.
No label or edit trigger may start `check.yml`: a skipped run replaces the required `PR gate` check (AD-1061). `ready_for_review` starts `check.yml` to run the full gate after a draft PR ran only fast checks.
One pipeline runs on each push to `main`: `ci.yml`. `main-build.yml` publishes its wheels after a successful run.
Release is the nightly run. Full verification runs only by dispatch (#3024).

Every PR text follows [pull_request_template.md](pull_request_template.md). It is the merge baseline: the first section is "## Explained simply".
The required `PR gate` checks the [language boundary](pull_request_template.md#language-boundary),
including for docs-only PRs. See [AD-4556](../docs/architecture/decisions/ad-4556-check-the-language-boundary-before-merge.md).

## Concurrency: one run of each type for each ref

Owner decision of 2026-12-17 ([AD-4402](../docs/architecture/decisions/ad-4402-one-run-of-each-type-for-each-ref.md)).
Each branch, tag or pull request runs at most one run of the same workflow and event type.
A newer run of the same type cancels the older run and every job in it, at once.

1. Write one workflow-level group: `${{ github.workflow }}-<ref or PR number>-${{ github.event_name }}`, with
   `cancel-in-progress: true`. A group without the ref lets a run of another branch replace the run. A group
   without the event lets a dispatch cancel a push run, for example its wheels before the publication.
2. A workflow that another workflow calls and that also runs alone (Full) writes its own literal name in the group.
   In a called workflow, `github.workflow` is the name of the caller, and a shared group cancels the caller.
3. A reusable workflow (`workflow_call` only) has no group. The calling job owns it.
4. A job that must never be cancelled runs in its own run, never in a run that a newer run cancels.
   Job-level groups do not replace a workflow-level group for checks: they cancel an
   old job only when the same job of the new run starts, so the old run stays open (CI #3077, AD-4440).
5. Protected jobs, as the owner decided: the main build publication (`main-build.yml`, started by `workflow_run`
   after a successful CI push run of `main`) and the PyPI `publish` of `release.yml` (event `release`, so
   `release.yml` adds the event to its group and cancels only push runs).
   Only the validated main build job enters the fixed publication group, without cancellation.
   A workflow-level group here would let a failed CI run replace a waiting publication.
6. No job and no step uses `always()`. Use `${{ !cancelled() }}`: it runs after a failure, but not in a cancelled run.
