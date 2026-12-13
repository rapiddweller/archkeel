# AD-3617 Enforce typed Python boundaries by default

Accepted by the owner on 2026-12-12 for Marker 6. This extends AD-684 and
the explicit premises of AD-2260 rule 9. It supersedes earlier claims of
complete named constant resolution in the Python comparison survey.

The Python profile enables five construct defaults. Contract supplies typed
rules with reserved IDs. Model projects them for each applicable namespace.
Eval uses one rule selection for the verdicts and the run proof. The written
contract and its digest remain unchanged. Other profiles opt into no checks
through this decision.

Use the existing forbidden_construct grammar. Only an architect decision on
one construct with exact, uniquely observed callable owners can except a
site from a default. Eval names an applied owner as an exact_source premise
on a conditional pass. This grants no runtime window or interface access.
Missing evidence and other violations keep their normal precedence.

The [reference and example](../string-comparison-observation.md) specify
the syntax covered. Exercise the release entry point with
`tests/test_cli_python_defaults.py` and `tests/test_cli_python_profile_limits.py`.
