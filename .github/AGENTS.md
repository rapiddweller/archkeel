# GitHub Actions

Follow the [product mission and analyzer stop rules](../AGENTS.md#product-mission-measure-deeply-govern-structurally).
The gate enforces Eval's binding decisions. Never turn engineering observation counts into a second gate.
Reuse one verified frame for identical inputs. Coordinate Cargo builds and reuse the shared compiler cache.

A job has no condition that
can skip it; only an aggregate job uses `if: ${{ !cancelled() }}`. No workflow uses `always()`: it keeps a cancelled run alive
(AD-4440). The exceptions are the main build publisher of `main-build.yml` (AD-824, AD-1223, AD-4401, AD-4440), Full's scheduled Windows cache job (AD-1390), the two events of `release.yml`:
a tag push drafts, a published release uploads (AD-4401), and the platform selection of `native-wheels.yml`:
with `linux_x86_64_only` (the PR gate) the macOS job skips and the Linux job builds and accepts only the
manylinux x86_64 wheel (AD-4420); with `main_wheels_only` (main merges, B3) only manylinux x86_64 and
macOS arm64 run; nightly and release runs leave both false for all five non-Windows wheels (#2911), and the draft fast-check selection (C3): on a draft PR, `area-checks.yml` skips `tests` and `native-compiler` when `draft_fast_only` is true, `pr-gate.yml` skips `wheel-e2e` and `pr-gate`, and `draft-checks` reports green when `build-core`, `base`, and `area-checks` pass and red only on a real failure, cancel, or skip. Do not add temporary or diagnostic workflows;
use existing Make targets or dispatch Full verification. A new workflow file needs the owner's
approval in its PR text: no test lists the workflow files (AD-1251).

Run hosted checks for a PR with the existing workflows.
No label or edit trigger may start `pr-gate.yml`: a skipped run replaces the required `PR gate` check (AD-1061). `ready_for_review` starts `pr-gate.yml` to run the full gate after a draft PR ran only fast checks.

Every PR text follows [pull_request_template.md](pull_request_template.md). It is the merge baseline: the first section is "## Explained simply".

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
