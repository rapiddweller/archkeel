# Contributing to Archkeel

Thank you for helping. This page lists what a pull request needs to pass the local gate and review.
CI runs on pull requests, on each push to `main`, nightly and by hand
([AD-2240](docs/architecture/decisions/ad-2240-restore-automatic-ci.md)).

Before placing a change, identify the [user decision](PRODUCT.md) it improves and the
[component that owns it](ARCHITECTURE.md). A proposed target does not override an accepted decision.

## Before changing a language analyzer

See [Add a language](docs/adding-a-language.md) for a worked example from Dart source to Studio.

Follow [AD-4406](docs/architecture/decisions/ad-4406-measure-deeply-govern-structurally-prove-selectively.md)
and the [structural decision](docs/architecture/decisions/ad-4107-govern-structural-boundaries.md).
Classify the work. Evidence acquisition (A) improves a collector and needs no binding rule.
Architectural evaluation (B) names the boundary, binding rule, missing fact and a runnable counterexample.
Semantic completeness (C) stops. Use existing compiler evidence first.
After two failed approaches, apply the Hydra stop rule before another experiment.

## Set up

Install [uv](https://docs.astral.sh/uv/), then:

```bash
uv python install 3.11.12 3.12.10
uv sync --locked
```

`.python-version` pins 3.11.12: CI runs the gate on it. Full also runs the shell tests on 3.12.
The Rust core decides each run (AD-432), so you need a Rust toolchain: `src/engine/rust-toolchain.toml`
pins it. Run `make core` to build `archkeel-core` (it uses the fast `gate` profile by default; pass
`ARCHKEEL_CORE_PROFILE=release` for the full release profile). Without the core binary, `archkeel validate`
refuses with exit 2. The tests build their own core; without `cargo` they are skipped locally.
Browser checks and Mermaid rendering require Node.js 22 and npm.
Run `make typescript-compiler-check` for the native collector and strict UML project.
Run `make studio-ui-check` to install Studio dependencies, check types and verify the bundle.
Main supports Rust and TypeScript projects and the import rules of Python (AD-450) and Dart
(AD-468) projects. Use archkeel 4.0.1 for the other Python and Dart rules.
Native Python and Dart unit tests stay under `src/engine/`. The tests that compared them with the
Python collectors are deleted; the Python collectors are gone, and a release 4.0.1 oracle is not wired.

## Before you push

Find affected consumers and tests before implementation. Run focused tests during work.
Reuse evidence when the code, inputs and environment are unchanged; check only the affected delta.
The lead coordinates builds and self-checks. The reviewer challenges the change and its evidence;
the reviewer does not repeat the author's full checks by default.

Before integration, run relevant tests and `make ci-pr-static`. `make pr-precheck` is a cheap
format, lint and Rust format check, not a complete gate. Reuse its overlapping results when valid.
Run `make native-check` for native changes. Use `make pr-gate-report` only for a keep-going
diagnostic. `make ci-pr-check` includes a self-check and selected tests; do not run it after an
equivalent check without a relevant change.

The [PR workflow](.github/workflows/check.yml) uses the [check plan](tools/select_areas.py) to select jobs for the changed paths.
On a draft, `Draft checks` runs the code-only language boundary check and verifies the planned fast checks.
`PR gate` does not run on a draft.
Agents must mark a pull request ready for review only after `make native-check`, `make ci-pr-static` and the targeted tests pass locally.
The `ready_for_review` event starts a new run. The full `PR gate` checks the PR text and requires all planned jobs to pass.
The wheel job runs only if the plan selects it.

Run comprehensive verification on a stable integrated candidate. Coordinate one `make self-check`
for the candidate and reuse its frame for review when the scanned inputs match. If integration
changes those inputs, verify the affected delta. For a new feature, check a real repository too.

One independent review covers the change. Fix its findings and run targeted checks. Use false-PASS
counter-examples where the change can enable a PASS. Record unrelated findings in the existing
register. Once a bounded work package is reviewed and integrated, reopen it only for new evidence.

The PR text follows [.github/pull_request_template.md](.github/pull_request_template.md). It starts with "## Explained simply"; a PR without it is not merged.
Complete the [Language boundary section](.github/pull_request_template.md#language-boundary) for every PR.
After a correction to the PR text, rerun the failed `PR gate` job ([AD-4556](docs/architecture/decisions/ad-4556-check-the-language-boundary-before-merge.md)).

Follow the [PR handoff](.github/AGENTS.md#pr-handoff).
Wait for green hosted checks on the final head before merging. Respect branch protection.
Integration, architecture acceptance and final release acceptance are separate decisions. The release
condition below remains unchanged. A PR that deletes a whole feature states the owner's approval.

- Refresh the branch only for a conflict or to include the current main before integration. Preserve all commits and repeat checks on the new head.
- Full runs on `main` nightly, and by dispatch when useful. A failure on `main` follows the [issue rule](AGENTS.md#what-to-work-on), except when `main` no longer builds locally: then fix it at once, because no agent can work.
- Run `python3 tools/ci_daily.py` for the daily line. Targets: CI at most 10 min, queue wait at most 3 min.
- Revisit these rules when the Rust corpus is complete, or after a second red `main` of more than 1 hour.

### Counter-examples for a PASS

The claim in [AD-4107](docs/architecture/decisions/ad-4107-govern-structural-boundaries.md#amendment-what-a-pass-states)
says what a PASS states and when a PASS is false. A counter-example outside that claim is a known limit:
document it once and do not build a check for it.

A false PASS destroys trust, so a PASS must be hard to get. A false FAIL or UNKNOWN makes someone look at it, so it finds itself.

- A change **can enable a PASS** when, for some input, a rule result moves from FAIL or UNKNOWN to PASS. It also can when it removes a gap, an edge or a scanned file.
- Such a change must list the **counter-examples** that the author tried. A counter-example is code that must break the PASS. The probe is the test file that holds it.
- Each counter-example needs proof that its code runs (it compiles or executes on the target toolchain) and the result UNKNOWN or FAIL.
- A counter-example inside the claim that still gives PASS becomes a strict-xfail probe and a row in `docs/known-limits.md`. The PR text names it.
- The reviewer adds its own counter-examples. The author does not wait for them.
- Only a change that moves a PASS to a FAIL or an UNKNOWN needs no list. A change that moves a FAIL to an UNKNOWN needs one: with a baseline an accepted UNKNOWN exits 0 and hides a real violation.
- A false FAIL is a normal bug.

Each CI run runs the fast tests, one area in each job (`make fast-test AREA=...`).
The PR gate selects areas from changed paths with the rules of `tools/areas.py`. A native or CLI
source change runs the main-tier tests of its selected areas in parallel. A native report change
selects the CLI and report areas. Other native and CLI changes select every area. A native change
also runs `native-check`. Changes to the gate run all areas and the native check. Other changes
keep the PR-tier selection. A path that no rule names selects every area.
Every Python file change selects every area
([AD-3000](docs/architecture/decisions/ad-3000-run-all-areas-when-python-imports-are-dynamic.md)).
The slow files of `SLOW_FILES` in
`tools/areas.py` (memory, large scans) carry the marker `slow` and run only in the nightly Full run.
A requested area that holds no test after the marker filter fails. Samples do not replace testing the behavior you change.
Python import rules run through the release core in `tests/test_cli_native_python_imports.py`.
Dart import rules run through the release core in `tests/test_cli_native_dart_imports.py`.
To check a local DATAMIMIC CE checkout without changing it, run:

```bash
ARCHKEEL_DATAMIMIC_CE_ROOT=/path/to/datamimic-ce uv run --locked pytest tests/test_cli_datamimic_ce_integration.py
```

The test checks the result and its evidence. It does not require the CE contract to pass.
Without `ARCHKEEL_DATAMIMIC_CE_ROOT`, pytest skips the test.
No new recordings replace the other Dart project tests.

The nightly **Release** run and a dispatch of **Full verification** run the Full jobs. They run `make ci-core-check SKIP_TESTS=1`, which
includes the UML TypeScript compiler check. It also runs `make self-check`. It runs the whole suite in area jobs on Linux/Python 3.11, and the shell tests
and the package check on Linux/Python 3.12.
Full and Release call the same reusable jobs (`_tests.yml`, `_wheels.yml`) with the same time
limits (#3024). A release tag runs them before package build and publication. Use `make ci BASE=origin/main` locally for the complete gate.
Jobs run on pinned images (`ubuntu-24.04`, `ubuntu-24.04-arm`, `macos-15`,
`macos-15-intel`). The Linux wheel jobs use manylinux and musllinux images pinned by digest. A move
to a new image is a deliberate change. The PR needs the local gate; CI and the nightly Release run on `main` check the image after the merge.

Use existing Make targets or dispatch Full verification for diagnostics; do not add temporary
workflows. A new workflow file needs the approval of the owner in its PR text (AD-1251).

## Where things run

Each aggregate uses `${{ !cancelled() }}`. It must report failed checks and stop on cancellation (AD-4440).

| Workflow and job | Runs on | Command to reproduce |
|---|---|---|
| CI: Lint, types and architecture | push to `main` or by dispatch | `make ci-pr-static`, then `make self-check` |
| Check: PR gate | pull request or dispatch | `make pr-gate PR_BASE=<base-sha>` |
| Check: wheels / Native wheel: manylinux x86_64 | same as above, when the plan selects it | `make native-wheel NATIVE_TAG=py3-none-manylinux_2_17_x86_64` in the pinned image, then the acceptance with `ARCHKEEL_E2E_WHEEL` ([AD-4420](docs/architecture/decisions/ad-4420-the-pr-gate-runs-the-installed-wheel-acceptance-on-linux.md)) |
| CI: tests / Tests: `<area>` | push to `main` or by dispatch | `make fast-test AREA="<area>"` |
| CI: tests / Native: Rust checks and dependency policy | push to `main` or by dispatch | `make native-check` |
| CI: native-wheels / Native wheel: `<target>` (manylinux x86_64, macOS arm64) | push to `main` or by dispatch | `make native-wheel NATIVE_TAG=<tag>` on the target |
| Publish main build: Validate and publish | a successful CI push run of `main` (`workflow_run`), or dispatch on `main` with `run_id` | `python3 tools/publish_main_build.py` with `BUILD_SHA` and `BUILD_RUN_ID` of that run ([AD-4440](docs/architecture/decisions/ad-4440-a-newer-run-cancels-the-whole-older-run.md)) |
| CI: All checks passed | push to `main` or by dispatch | none: it needs every CI job and reports the time of each job ([AD-341](docs/architecture/decisions/ad-341-ci-has-a-time-budget-and-a-test-runs-on-any-free-worker.md)) |
| Full: verify / Base checks | dispatch (Release runs the same jobs nightly) | `make ci-core-check self-check SKIP_TESTS=1` |
| Full: verify / Tests: `<area>` | same as above | `make full-test AREA="<area>"` |
| Full: verify / Linux: shell and package on Python 3.12 | same as above | `make shell-compat`, then `make sdist smoke` |
| Full: wheels / Native wheel: `<target>` (five targets) | same as above | `make native-wheel NATIVE_TAG=<tag>` on the target |
| Full: Rule test on pinned projects | dispatch only (Release does not run it) | `python3.13 -I tools/bench/rule_test.py <core of the manylinux wheel>` |
| Full: All Full checks passed | same as above | none: it needs every Full job; a job without a step had no runner, not a failed check |
| Release: Full, build and draft | nightly (Full only), each version tag | `make sdist plugin-release VERSION=<version>`, then `python3 -m tools.publish_release draft` |
| Release: publish | the owner publishes the draft release | `python3 -m tools.publish_release fetch`, then `uv publish` of `dist/` |

To run the hosted PR gate, fetch the base branch and supply its full commit SHA. For a PR into `main`:

```bash
git fetch origin main
gh workflow run check.yml --ref <pr-branch> -f base="$(git rev-parse origin/main)"
```

The dispatch checks the selected branch. Use a branch that contains the intended merge result when
you need to check that result. Full dispatch runs all areas.
On a pull request, the PR gate calls `_tests.yml` with the areas that its plan selects.

The final 5.0.0 release also checks the complete system frame with its candidate wheel
([AD-991](docs/architecture/decisions/ad-991-final-5-0-requires-the-complete-system-frame.md)).
Every required door rule must be present once and decided. The frame keeps each premise.
The release condition is the one of [AD-2260](docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md):
0 FAIL, 0 UNKNOWN and every window approved. There is no comparison with a trusted base.
Before release, compare FastAPI and bazel_worker with 4.0.1. These comparisons are separate.
Release 4.0.1 gave PASS for FastAPI (AD-530). Release 5 gives UNKNOWN with 10 gaps, all computed or literal dunder attribute reads (AD-1053, AD-1058). This difference is expected.

A red job means its command failed: run the command in the third column to reproduce it.
`tools/areas.py` puts each test file in exactly one area. The main tier runs `make fast-test`;
Full runs all tests, on `main` nightly, by dispatch, or when a release calls it. No PR runs Full. Full covers changes to these paths, and a PR that changes them gets no run before its merge:
`.github/workflows/**`, `.github/actions/**`, `.python-version`, `pyproject.toml`, `uv.lock`,
`tests/conftest.py` and `tools/full.mk`. `tools/full.mk`
holds each Make recipe that CI does not run, such as `full-test` and `shell-compat`. The `Makefile`, the
`tools/areas.py` do not start Full. Tests in CI check that `tools/areas.py`
still gives each area its files and matches the Full job matrix. A change to a `Makefile` variable
(`UV`, `TEST_WORKERS`) does not start Full: the nightly run covers it. Full on `main` checks it
after the merge. Name a new test file so that an area pattern matches it.

`fixtures/matrix.json` states the intent of each run (PASS, FAIL or UNKNOWN) and the issue that blocks it when the core
differs; it holds no observed count. A test fails when the core gives another status than the intent without a named
blocker (AD-1261). Studio is the one interactive view of a result; the standalone HTML report and its gallery are gone.
No workflow runs on Windows in 5.0. Windows comes back with 5.1 (#2923).

## Rust documentation and helpers

Each non-test `.rs` file under `src/engine/` starts with a `//!` line that names its responsibility.
Each public item has a short `///` that says what it is or what it means (`missing_docs` is
`deny` for every crate). A macro that declares items takes the doc of each one from its input.

There is no central utils module. A helper lives in the component that owns its meaning. Code that
several crates share lives in the lowest crate that owns that meaning. For example, `collection/text`
owns line rules and `collection/source` owns source reads. A helper that one crate uses stays in that crate. No module,
file, directory or crate is named `util`, `utils`, `common`, `helper`, `helpers`, `misc` or
`shared`.

Test code does not live beside implementation code. `<crate>/src/` holds implementation only.
A unit test that needs private access lives in `<crate>/tests/unit/<path below src>`. The module
that it tests attaches it with `#[cfg(test)] #[path = "<relative path>"] mod tests;`, so no
visibility changes. A test that uses only the public API is an integration test in
`<crate>/tests/*.rs`. Test fixtures live in `<crate>/tests/fixtures/`. File and identifier names
state their meaning, not a version number such as `v6`. A wire word such as the marker
`archkeel-contract-6` stays as data.

## Browser assets

Run `make schemas` after a schema source changes. It regenerates the Rust schemas first, then the
Studio types and validators. It also builds the Studio assets and installs the pinned dependencies.

Edit the Studio TypeScript in `src/studio/src/`. Run `make studio-ui-generate` to build the assets
in `src/archkeel/cli/assets/`. Git ignores the generated files. Run `make studio-ui-check` to
type-check Studio and check the assets in a clean build. Both targets install the pinned Studio
dependencies. After installation, `uv run --locked python tools/studio_ui.py` can build the assets
without network access when the Python environment is ready.
Tests build missing or stale assets once. Build the assets before calling `uv build` on a checkout.
The Make package targets prepare the assets for you. The installed Studio needs no Node.js.

## Inspect the native self-check

`make self-check` prints at most 40 lines from the system result: the
verdicts, the violations, the largest UNKNOWN causes, files over the size limit
and near it, the import hotspots and the cycles. Run it before you change code and before you push.
The gate decides the exit code. The full output is in
`test-artifacts/selfcheck/self-validate.log` ([AD-1088](docs/architecture/decisions/ad-1088-make-self-check-prints-the-first-minute-of-a-change-in-40-lines.md)).

ArchKeel checks the Rust source of `src/engine/` with its own core (AD-432). No file lists accepted
gaps, no run is compared with an earlier run, and no label approves anything
([AD-1260](docs/architecture/decisions/ad-1260-the-self-check-gate-checks-one-run-and-compares-nothing.md)).
The `CI` badge in the README shows the last push run on main. That run includes `make self-check`.

```bash
make self-check
```

This builds the core, runs one system check of `docs/architecture/architecture-system.json` (the shell,
`src/engine/`, the Studio UI and the report Explorer) and prints the counts (rules PASS, FAIL and UNKNOWN,
gap records, violations). The gate checks each part on its own rules. It is red when the result is missing,
empty, malformed or a refusal, or when the core reports FAIL, UNKNOWN or a violation in any part.
The gate log records `self-check gate: GREEN` or `self-check gate: RED (exit 1)`. A FAIL or a
violation has no approval path: fix it. A new class of gaps gets a decision record. Never change
checked code so the analyzer can see it; fix the instrument (AD-2260 rules 7 and 11). The
full result is in ignored `test-artifacts/validation-system/result.json`.

The system check reads the contract tree: the root node `.archkeel.json` and the nodes of the
Rust core in `src/engine/`, the Python shell in `src/archkeel` ([shell](docs/architecture/shell.md), AD-478)
and the Studio UI in `src/studio/`. One run scans each part once
([AD-1380](docs/architecture/decisions/ad-1380-the-self-check-scans-each-part-once.md)). To scan
one part alone, run `archkeel report --config <its configuration>`. The tools have no architecture
contract.

## A behaviour change carries its decision

- **Test first.** Add the test that shows the issue, see it fail, then make it pass.
- **Record the decision.** A change in behaviour gets an `AD-<n>` file under
  [docs/architecture/decisions/](docs/architecture/decisions/) with its reason, the rejected
  alternatives, its limit and the tests that check it. The index is generated from the files
  (`python tools/decision_index.py`, [README](docs/architecture/decisions/README.md)): add the one file and edit no
  shared list. Update documents that describe
  the old behaviour. Keep the decision short. The
  [roadmap](docs/roadmap.md) lists open work only.
- **ArchKeel is the single point of truth for architecture drift.** ArchKeel is the single point of truth for every kind of architecture drift in this repository. An architecture rule goes into the contract tree (`.archkeel.json` and its nodes), or it becomes an ArchKeel feature. The self-check enforces it. Do not add a custom test, script, ledger, remembered number or CI gate for architecture drift.
- **Keep the contract true.** A new crate or module in `src/engine/` needs a node in
  `src/engine/<crate>/.archkeel.json`, and a new import between components needs a `requires`
  entry with its reason. A new module in `src/archkeel/` belongs to a component of the shell contract
  (AD-432). Its first docstring or `//!` line names one
  responsibility, and no `forbidden_responsibilities` item of its component applies to it.
  Never widen a rule to make a check pass.
- **Keep each selected source file within ArchKeel's 500-line budget.** `make self-check` reports
  sizes while M7.4 splits the oversized files. The self-contracts adopt `limit` when the last split
  lands ([AD-1870](docs/architecture/decisions/ad-1870-file-size-is-a-contract-rule.md)).
  Split source only at a real responsibility seam.
  Change generated files through their source or generator.
- **A change in `src/engine/` needs a Rust toolchain.** `src/engine/rust-toolchain.toml` pins it. Run
  `make native-tools` once for the pinned `cargo-deny` and `cargo-auditable`. Then run
  `make native-check` ([AD-316](docs/architecture/decisions/ad-316-native-collectors-live-in-native-and-reply-with-protocol-8.md)).
  Without `cargo`, the native tests are skipped locally. CI always has `cargo`, so they
  fail there when it is missing. `make native-wheel` builds the platform wheel of your host with
  the core, its SBOM and its third-party notices, then installs it alone and reads the verdicts of its core
  ([AD-436](docs/architecture/decisions/ad-436-a-platform-wheel-carries-the-core-and-no-other-wheel-is-built.md)).
- **A performance change earns at least 10 %.** Compare the median of three interleaved runs,
   before and after, on the supported project that the change targets.
  Below 10 % the change is discarded; record the measurement on the issue instead.
- **Commit messages** start with an imperative sentence and explain why in the body.
- **Rust code follows measured rules** ([AD-327](docs/architecture/decisions/ad-327-rust-architecture-rules-are-measured-in-the-gate.md)).
  A function has at most 100 lines, cognitive complexity 15, nesting 4 and 7 arguments. Nesting 4
  uses the units of clippy: the function body and an `impl` block each count as a level. A free
  function can hold 3 nested `if` blocks, and a method 2. Production
  code has no `panic!`, `unreachable!`, `todo!` or `unimplemented!`. A function over a limit carries
  `#[expect(clippy::..., reason = "...")]`; remove it when you fix the function. A new crate or module needs
  a node in the contract tree. Do not add a module cycle (the contract
  rule `NATIVE-NO-MODULE-CYCLES` fails). `make native-report` counts
  indexing, arithmetic and `as` casts that can panic or truncate.

## Write in Simplified Technical English

Write issues, pull request text, commit messages, docs, decision records, contract rationales, code comments,
agent briefs and agent reports in
[ASD-STE100](https://www.asd-ste100.org/) (Simplified Technical English). Aim for about 80 % of
the spec. The full spec is very strict, and 80 % already makes text much easier to read. This
applies to people and to coding agents. Agents receive it through [AGENTS.md](AGENTS.md).

- Write one idea in each sentence. Steps: up to 20 words. Descriptions: up to 25 words.
- Write steps in the imperative, one action in each step, and number them.
- Use the active voice and the present tense. Use "must" for a requirement and "can" for a possibility.
- One word has one meaning. Do not use synonyms for variety. Use the same term for the same thing every time.
- Use plain words: "use", not "utilize"; "start", not "initiate". No slang, no idioms.
- Keep the articles (a, an, the). Do not stack more than three nouns.
- Put a warning before the step it affects.
- Define a technical term once. Keep command, flag and file names exact, in code font.
- Keep a paragraph to six sentences or less. Use lists and tables for facts and steps.

Before: "The collector's deadline can potentially be overridden by users who might want to
accommodate larger repositories." After: "Set `collector_timeout_seconds` to give the collector more
time on a large repository."

Do not rewrite old text only for style. New and changed text follows this standard.

## Update the agent skill

Edit [skills/archkeel/SKILL.md](skills/archkeel/SKILL.md). The CLI asset links to this source.

## Plugin files: what is where

The repository root is the plugin. There is no second copy.
- `plugin.json`: the Codex and agent-plugins manifest.
- `.claude-plugin/plugin.json`: the Claude Code manifest. Packaging requires the same version.
- `.claude-plugin/marketplace.json`, `.agents/plugins/marketplace.json`: catalogs with `source ./`.
- `skills/archkeel/SKILL.md`: the skill source. The CLI asset is a link to it.
- `docs/assets/archkeel-mark.svg`: the icon, a link to the report asset.
- `make plugin-release` builds the plugin ZIP from the root for each release tag.

## Release assets

The tag workflow builds the plugin with the Python package.
`make plugin-release VERSION=5.0.0` sets both exported manifest versions from the tag
and verifies the ZIP and checksum under `build/plugin-release/`. Source manifests
stay unchanged; no manual version bump or later asset upload is needed.

A release has two steps ([AD-4401](docs/architecture/decisions/ad-4401-main-wheels-on-every-push-and-releases-published-on-demand.md)):

1. Push the version tag. Full, the build and the job `draft` run. The draft release has the six platform wheels,
   the sdist, the plugin ZIP and `SHA256SUMS`. Nothing goes to PyPI.
2. Read the draft. Click "Publish release" to send the release to PyPI. The job `publish` checks the tag, the
   commit, the author of each asset and `SHA256SUMS`, and uploads exactly the wheels and the sdist of the release.

Do not create a release or add an asset manually: `publish` refuses a release or an asset of a person.
After CI passes for a push to `main`, `main-build.yml` publishes the six wheels without Full (AD-4440).
