# AD-2405: Conditional pass is a fourth result

## Context

AD-2260 rules 9 and 13 define four results and put verdicts in the evaluator.
An approved window is a premise, not proof.
A plain PASS must not hide an approved window.

## Decision

The evaluator produces `PASS`, `CONDITIONAL_PASS`, `UNKNOWN`, or `FAIL`.
It aggregates results in this order: FAIL > UNKNOWN > CONDITIONAL PASS > PASS.
The ruling writes the evaluator's result once into the frame status.
The report and shell read that status.

An approved window makes a passing result conditional.
The collector `scope_premise` states the checked scope and does not change a PASS (AD-2402).
The owner accepts `decided_by: agent` and `decided_by: architect`.
The `approved_by` field is free text that names an approver.

`CONDITIONAL_PASS` exits with code 0.
The release target permits approved windows, so a nonzero exit would fail that target.
A gate that must distinguish the two passing results reads `status`.
It logs `frame.premises` for a conditional result.

## Alternatives and limits

A separate exit code would make the release target fail a normal CI step.
Exit code 0 alone does not distinguish an unconditional PASS from a conditional result.
The existing ruling still collects UML results, gaps, and approvals.
Moving that remaining decision into the evaluator is a separate ONE-DECISION item.

## Check

`tests/test_cli_conditional_pass.py` checks the fixed order with approved windows,
a violation, and missing evidence.
`tests/test_cli_python_user_code_site.py` checks approved and unapproved windows.
