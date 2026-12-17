# AD-4201: Observe Python dictionary match and assignment expressions

**Status.** Accepted.

**Cause.** The construct reader did not observe a match subject as a decision. It did not retain
the selection bound by an assignment expression. A class body also hid a global name before its
first local binding.

**Decision.** Read the match subject as a decision. Bind assignment expressions after their value.
Read an unbound class-body name from its enclosing scope.

**Alternatives.** Ignoring these forms gives a false PASS. Treating every dictionary as dispatch
would report data that does not drive a decision.

**Limit.** Conditional rebinding and calls before a later module rebinding remain open in #2705.

**Checks.** `tests/test_cli_python_string_dispatch.py` checks the three forms and their controls.
