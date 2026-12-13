# AD-3020: Verification does not draft its inputs

Status: accepted. Implements the implicit drafting part of owner decisions D11 and D15.

## Decision

`validate` and `report` use existing configuration and the required Contract. If either is
missing, they refuse without a verdict. They do not draft files. Refusal exits 2, or 1
with `--baseline`. `--no-init` remains accepted for compatibility and has no effect.

Drafting is an explicit `archkeel init` action. This supersedes the implicit drafting path in
[AD-638](ad-638-validate-and-report-draft-a-missing-archkeel-toml-and-never-overwrite.md).
Explicit system drafting and existing system configuration lookup in
[AD-660](ad-660-init-drafts-a-system-for-a-mixed-repository.md) stay in effect.

## Reason, alternatives and limits

At `1d61e2c25`, both commands wrote a draft and completed Verification against it with UNKNOWN.
An UNKNOWN verdict is not a refusal. Writing the draft first or supplying it in memory has
the same problem: the requested Verification uses intent drafted by that run.

Discovery still needs a scan configuration, but no Contract, and returns no architecture verdict.
This decision does not add a confirmation check for a later Verification after explicit `init`.

## Checks

- `tests/test_cli_auto_init.py::test_a_project_without_configuration_is_refused_without_writing`
  checks both commands. `tests/test_cli_auto_init.py::test_the_json_refusal_has_no_verdict_or_draft`
  checks the refusal envelope.
- `tests/test_cli_init.py::test_a_configured_project_without_the_contract_is_refused` checks both commands
  with configuration present. `tests/test_cli_exit_outcome.py::test_missing_configuration_under_a_baseline_exits_1`
  checks the baseline exit.
- `tests/test_cli_core_only_scan.py::test_discovery_without_contract_and_verification_refusal`
  checks the mode split. `tests/test_cli_system_init.py::test_init_drafts_one_part_for_each_language_area`
  checks explicit system drafting.
