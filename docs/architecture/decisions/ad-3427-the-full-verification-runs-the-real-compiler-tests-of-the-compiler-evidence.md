# AD-3427: The full verification runs the real-compiler tests of the compiler evidence

**Status.** Accepted by the lead (2026-12-07).

## Context

The ignored tests that start the real compiler (`make rustc-facts-e2e`: 21 tests in `archkeel-collect`, 3 in
`archkeel-rust-collector`) ran in no CI job. They hold the controls of the compiler analysis (AD-3415): the sealed
receipts, the coverage of every unit, the reuse between Discovery and Verification, the cross-member and generic
code cases. A change that broke them could merge unseen. A PR job cannot run them: they need `rustc-dev`, run one at
a time (`--test-threads=1`) and take about 15 minutes.

## Decision

The workflow `full-verification.yml` has a job `rustc-facts-e2e` that runs `make rustc-facts-e2e`. The job is part of
the aggregate `verified`, so the release gate (which calls the workflow), the nightly run on main and a dispatch all
run it. No PR gate runs it and no new workflow exists. The timeout of 60 minutes is a hang guard (AD-341).

## Consequences

A break of these controls shows in the nightly run and blocks the release, not the PR. The log of the run is the
artifact `verification-logs-rustc-facts-e2e`. The hosted duration is recorded in the pull request after the first run.
