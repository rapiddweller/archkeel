# AD-3421: The native tests with compiler facts run in their own CI job

Status: accepted. Delivery mandate of the owner, item 2.

## Decision

1. `make native-test` runs every package of `native/` except `archkeel-core` and `archkeel-collect`.
2. `make native-test-compiler` runs those two packages with `ARCHKEEL_ALLOW_BUILD=1`.
3. The job "Native: Rust tests with compiler facts" in `area-checks.yml` installs `rustc-dev` and `llvm-tools`
   (`make type-reach-setup`) and runs `make native-test-compiler`. It has its own timeout of 30 minutes.
   It uses the same selection as the job "Native: Rust checks and dependency policy".

## Reason

Nine tests of `archkeel-core` and four of `archkeel-collect` run a Rust scan that needs the compiler facts.
The job `native-check` runs without `ARCHKEEL_ALLOW_BUILD` and without `rustc-dev`, so a scan is refused
("the operator has not allowed builds") and the tests fail. The Makefile states that the cold `cargo check`
runs do not fit into the 15-minute budget of `native-check`. A separate job keeps that budget.

## Not changed

- The other packages still run in `native-check`. No test is skipped, and no package runs in both jobs.
- Some tests of these two packages fail with the prerequisites too (checked locally on the base:
  `a_proven_registry_derive_exposes_its_forbidden_helper_edge`, `unproved_derive_targets_hold_every_otherwise_pass_row_of_a_fixture`
  and four `archkeel-collect` tests). They keep their own owner and stay red until fixed.
- The hosted time of the new job is recorded in the pull request text after its first run.
