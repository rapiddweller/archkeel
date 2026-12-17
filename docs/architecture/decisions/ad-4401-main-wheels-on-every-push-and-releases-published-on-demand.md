# AD-4401: Each main push publishes its wheels, and a release reaches PyPI only when the owner publishes it

**Status.** Accepted. Owner decisions of Alexander Kell, 2026-12-17 (two parts: the main build and release split,
then the reduction to six workflow files). Amends AD-1223 (point 2) and AD-863 (trigger, groups and notes).
It replaces the automatic PyPI upload of the tag workflow.

## Reason

Measured on 2026-12-17:

- `main-build.yml` started only by dispatch. Only the nightly Full run published the main build (AD-1223).
  PR #2839 removes the publisher of Full, so no automatic path stays.
- Main had no commit from 2026-12-01 to 2026-12-13. Since 2026-12-13 the Windows wheel of each nightly Full
  run fails, so `publish-main-build` is skipped. The newest public build is
  `4.0.2.dev1210+gf98007a62` of 2026-12-01. Main is 82 commits ahead.
- `release.yml` uploaded to PyPI and published the GitHub release as soon as a tag passed Full.
  The owner had no point to stop a release after the build.

## Decision

### A. The main build

(AD-4440: the publication moves to `main-build.yml`, which runs after a successful CI push run of `main`, and it needs
the whole CI run to pass. The input `publish` of `ci.yml` is replaced by a dispatch of `main-build.yml` with `run_id`.)

1. `main-build.yml` is deleted. `ci.yml` owns the main build. Each push to `main`, without path filters, runs the
   checks of CI, the job `native-wheels` (it calls `native-wheels.yml`) and then `publish-main-build`.
   A dispatch of `ci.yml` with the input `publish` on `main` publishes again. A dispatch without it only checks.
2. (Replaced by AD-4402: a newer run cancels the older run's checks and wheel builds; a started publication runs
   to its end.) The workflow group `ci-main` has no cancel (AD-674). A started run finishes, and the newest waiting run replaces
   an older waiting run. So the newest head of `main` always gets wheels.
3. Publication stays serialized in the group `main-build-publish` (AD-4402: `main-build-publish-<ref>`). `tools/publish_main_build.py` stays the one
   publisher. It skips a commit that does not descend from the public or staged build, so the latest pointer
   never moves to an older commit.
4. Publication does not depend on Full or on the other CI jobs. `publish-main-build` needs only the six wheel jobs.
   If one platform fails, it is skipped, and the previous complete set stays public.
   The aggregate `All checks passed` needs the wheels, not the publisher. The publisher also refuses fewer than six wheels.
5. The notes of the release `main-build` have the title "Latest main build (not a release)". They say that Full
   and release acceptance are separate. They give the full commit SHA, the commit date, the exact version,
   the six wheel names, `SHA256SUMS`, the run link and these install commands:

   ```sh
   uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]==<version>'
   uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]>=5.0.0.dev0'
   pip install --only-binary=archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]==<version>'
   pip install --only-binary=archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel[mcp]>=5.0.0.dev0'
   ```

   The floor is `.dev0` of the line of the build version. It is not a second constant.
   Both forms forbid a source build: `--no-build-package archkeel` for uv, `--only-binary=archkeel` for pip.

### A2. Six workflow files

The repository keeps six workflow files: `ci.yml`, `pr-gate.yml`, `full-verification.yml`, `release.yml` and the
two reusable files `area-checks.yml` and `native-wheels.yml`. The reusable files have only `workflow_call`,
so they do not show as workflows of their own. PR #2839 deletes `windows-cache.yml`; this change deletes `main-build.yml`.

### B. The version of a main build

A main build is `5.0.0.devN+g<sha>`. hatch-vcs stays configured as it is (`source = "vcs"`).
The owner adds the lightweight tag `5.0.0.dev0` to a commit of `main` that is older than the next built commit.
setuptools-scm then gives `5.0.0.devN+g<sha>`, where N is the number of commits after the tag.

Checked in a clone on 2026-12-17 with `hatchling version`:

| Tags | Commit | Version |
| --- | --- | --- |
| `4.0.1` only | `f932d290d` | `4.0.2.dev1292+gf932d290d` |
| `5.0.0.dev0` on the parent | `f932d290d` | `5.0.0.dev1+gf932d290d` |
| `5.0.0.dev0` on the same commit | `f932d290d` | `5.0.0.dev0` (no `+g`: the publisher refuses this build) |
| `5.0.0rc1` on the same commit | any | `5.0.0rc1` |
| `5.0.0` on the same commit | any | `5.0.0` |

The tag `5.0.0.dev0` matches no tag pattern of `release.yml`, so it starts no release.

### C. The release

1. A version tag push runs Full, then `build`, then `draft`. `draft` runs `tools/publish_release.py draft`.
   It creates or completes one draft GitHub release for the tag commit with nine assets: the six platform
   wheels, the sdist, the plugin archive and `SHA256SUMS` of the other eight. It reads each asset back and
   compares the bytes. Then it stops. Nothing goes to PyPI.
2. The owner publishes the draft in GitHub ("Publish release"). The event `release: published` starts the job
   `publish` of the same `release.yml` in the environment `pypi`. PyPI trusted publishing is bound to this file
   name and this environment, so both stay.
3. `publish` builds nothing. `tools/publish_release.py fetch` refuses the release if one of these is true:
   - the tag does not match the version pattern;
   - the tag does not name the commit of the run, or the release names another commit;
   - the release or one of its assets was not made by `github-actions[bot]`, the token of the workflow;
   - the assets are not exactly the nine names of the version;
   - `SHA256SUMS` does not list the exact digests of the eight other assets.
   Then it writes only the six wheels and the sdist to `dist/`. The job attests them and uploads exactly those files.
4. A release that the token of a workflow (`GITHUB_TOKEN`) creates or publishes starts no workflow.
   This is the intended safety property: the draft job cannot start a PyPI upload, even by mistake.
   Only a person, or a token that is not `GITHUB_TOKEN`, can start `publish`.
5. The plugin archive keeps its own `.zip.sha256` in the build. The release does not carry it:
   `SHA256SUMS` lists the archive.

## Rejected

- Keep the main build in Full: one red platform test of Full blocks every preview for days.
- Keep `main-build.yml` with a push trigger: a seventh workflow file, and a second run for each push.
- A `version_scheme` in `pyproject.toml`: no built-in scheme gives `5.0.0` after the tag `4.0.1`. A custom scheme
  needs a plugin package as a build dependency.
- A second workflow file for the PyPI upload: PyPI trusts only `release.yml` with the environment `pypi`.
- A dispatch input to publish a tag: it has no release identity to check. The published draft has one.

## Limits

- Each push to `main` runs six wheel jobs. A waiting run is replaced, so the cost is at most one build at a time.
  A CI run on `main` takes as long as its slowest wheel job, so fewer pushes get their own CI run.
- `All checks passed` of CI is red while a wheel fails.
- While a platform fails, the main build stays at the last complete set. Today the Windows wheel fails in
  `tests/test_cli_installed_wheel.py`, so the first new build needs that fix.
- After the tag `5.0.0rc1`, setuptools-scm gives `5.0.0rc2.devN+g<sha>` on `main`. The floor in the notes follows.
- Another workflow of this repository with `contents: write` could also upload as `github-actions[bot]`.
  The check of the uploader protects against a person, not against a workflow of this repository.
- The release event, the asset uploader field and the trusted publishing of a `release` event are checked only
  with a fake and by a GET of the live release `main-build`. The first real release confirms them.

## Tests

`tests/test_main_build.py`, `tests/test_publish_release.py`, `tests/test_make_gate.py`,
`tests/test_cli_release_system.py`.
