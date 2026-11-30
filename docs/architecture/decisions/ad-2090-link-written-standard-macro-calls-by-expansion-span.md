# AD-2090: Link written standard macro calls by expansion span

**Decision.** A method call written inside a standard macro argument can settle a named
receiver doubt. The source scan keeps each method token and its invocation position.
Rustc links the method's HIR and MIR spans. The enclosing HIR must place it inside one
written invocation. Each macro in that expansion chain must come from the standard library.

The call record carries the invocation position apart from the method position. The
reader requires both positions and the same callee in every configuration. A test unit
can veto the link. A second call at the same span, a different callee, or a missing
receipt keeps the doubt. Existing execution checks still apply to the call.

**Rejected.** Match a method by name or by the start of the macro call. Two arguments
can use the same name and call different methods. A user macro can change or drop an argument.

**Limit.** This proof covers written dot calls in readable standard macro arguments.
Nested written macros and unread arguments stay held. The proof does not cover method
tokens that the macro body writes, or calls that an inactive `cfg` branch removes.

**Checked by.** `tests/test_collector_false_pass_rust_macro_call_receipts.py` compiles
the cases and runs the call counters. It checks same-name arguments, user rewrites,
repeated expansion, test-unit shadowing, inactive `cfg`, and nested macros.
