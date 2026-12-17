# AD-4420: The PR gate runs the installed-wheel acceptance on Linux

**Status.** Accepted. Owner decision of Alexander Kell, 2026-12-17 (pipeline plan "PR wheel E2E on Linux").

## Reason

The PR gate job `wheel-e2e / Native wheel: macOS arm64` blocked pull requests. GitHub repeatedly assigned no
macOS arm64 runner: #2858 run 50078924116 failed two attempts with "not acquired by Runner". The required
check `PR gate` needs this job, so the PR could not merge.

## Decision

1. `native-wheels.yml` has the input `linux_x86_64_only` instead of `macos_arm64_only`. The PR gate sets it. The run
   then builds only the manylinux x86_64 wheel, with the existing Linux build in its pinned image.
2. The same job then runs the installed-wheel acceptance on the Ubuntu host: a clean venv holds only the wheel, and
   the tests start `archkeel`, `archkeel studio` and `archkeel-mcp` with the Chrome of the runner. The selection is
   the same as on macOS: `-k "(wheel and not source) or authorization"` on `tests/test_e2e_workflow.py` and
   `tests/test_e2e_browser.py`.
3. The main build (`ci.yml`) and Full run all six wheels. The manylinux x86_64 and the macOS arm64 jobs both run the
   acceptance there. So each test that ran on the macOS PR leg still runs on macOS on `main`.

## Comparison of the test identities

| Part | macOS arm64 PR leg (run 50062485169) | Linux |
| --- | --- | --- |
| Acceptance: collected | 6 (2 deselected) | 6: the same identities; the files have no platform condition |
| Acceptance: result | 6 passed, 0 skipped (294 s) | 6 passed, 0 skipped (38 s; PR gate run 50106741221) |
| `make native-wheel`: `tests/test_cli_installed_wheel.py` | 11 passed, 1 skipped (Windows redirected output) | 11 passed, 1 skipped, same skip (main run 50086264630, PR gate run 50106741221) |

The six identities: `test_the_workflow_from_discovery_to_a_proven_violation[wheel]`,
`test_wheel_evaluated_revision_refuses_missing_or_partial_identity` with four parameters, and
`test_the_vertical_slice_discovery_then_a_draft_contract_on_the_installed_wheel[wheel]`.

## Skipped jobs

`.github/AGENTS.md` allows no job condition that can skip a job, except the listed cases. The PR mode skips the
macOS and Windows jobs. Before this change the PR mode skipped the Linux and Windows jobs in the same way, without
an entry in that list. The list now names this case. The Linux job has no condition, so the PR gate always runs
its wheel and acceptance. A missing Linux job fails the aggregate `PR gate` (run 50096156665).

## Matrix

The Linux matrix has only `include` entries. GitHub applies `exclude` before `include`, so an `exclude` removes
nothing here (run 50096156665 created no Linux job). A `fromJSON` choice between the PR list and the full list
selects the entries, as the macOS job did before.

## Rejected

- Keep macOS arm64 and retry: the runner is not assigned at all; a retry waits again.
- A runner label with more capacity (`macos-latest`): the same pool and the same risk.

## Limits

- A defect that only the macOS arm64 wheel shows is found after the merge, by the main build.
- The selection part `or authorization` matches no test: `test_the_authorization_step_is_manual` moved to
  `tests/test_e2e_guardrails.py`. That drift exists on `main` before this change, and the selection stays the same
  so that both platforms run the same tests.
