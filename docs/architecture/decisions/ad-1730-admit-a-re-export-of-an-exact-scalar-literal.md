# AD-1730 Admit a re-export of an exact scalar literal

**Status.** Proposed. First admission form of AD-1720. Part of #2088.

**Reason.** A literal assignment can be present when the survey withholds a module. The old
symbol inventory cannot identify the literal on that route.

**Decision.** Keep the literal syntax and its binding evidence in version 1 of the linked scalar
observations. Keep these observations outside the symbol inventory and the wire protocol.
`model-admit` checks the sole definition, the sole imports, and the residual effects on each
module of the route. A closed scan must cover other code that can change the binding.
An operation outside the closed form keeps its possible effect. The model reports a blocker and
the site of that operation when it has one.

**Limit.** The form reads string, integer, float, Boolean and bytes literals through up to eight
`from` imports. An annotation does not prove the value. The existing scope premise still applies.
The form does not admit other values or narrow other rules' effects.

**Check.** `tests/test_collector_false_pass_python_scalar.py` runs the re-exports and the
mutations in CPython. It checks the verdict and blocker for each negative case. The model test
checks an injected candidate with no binding evidence.
