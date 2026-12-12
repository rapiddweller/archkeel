# AD-3611: A proved direct construction can preserve own state

**Status.** Owner decision, 2026-12-12, #2611. This refines the outside-name condition of AD-2260 only.

An outside reference by itself does not prove that a method can run with a foreign receiver.
Accept a direct import only when one written binding names the class and the scan has complete source.
Each use of the binding must be a direct call with no arguments that discards its result.
Unrelated declarations do not affect the proof. Calls inside functions use the same test.
The producer must have a unique plain class whose methods only set own fields to literals.
Keep every other test from AD-2260. In particular, keep the write open for reflection, aliases, a missing source,
unbound calls, an escaped instance, and bases that the scan cannot prove.

Do not infer safety from a call spelling or follow values between functions.
The closed form deliberately leaves more complex constructions open.
See the minimal pair and controls in `uses_scope_tests.rs`.

**Review control.** The proof stops at an indirect read in the consumer or producer.
A module object, a package that exposes it, or an imported function can give access to its namespace.
Keep the write open for these routes. This can hold unrelated attribute and subscript reads.
The tests also exercise a module alias, a reflective call and a function's globals in a third module.
