# AD-3947: Check direct imports before rejecting own state

**Status.** Proposed, 2026-12-13, #2647. This refines AD-3611.

AD-3611 accepts only a discarded call without arguments. The result is too strict.
For example, `c: C = C(1)` followed by `c.put(2)` does not pass a foreign receiver to `put`.

Use the existing Python survey and its import origins. Check the unique class binding,
the uses of the instance name and the written methods of the producer together.
Accept a direct import, a simple annotation, a construction, a raise, a check with
an unshadowed `isinstance` or `issubclass`, or a call to a known instance method.
Methods can store literals or their parameters on the receiver.
Require complete input and keep the namespace and indirect access checks of AD-3611.

Do not accept every call by spelling. `C.put(other, 2)` can write to another module.
A subclass can supply a descriptor or `__setattr__`. Keep both cases open.
Also keep aliases, escaped instances, indirect reads and unchecked calls open.
This excludes callers that mix unrelated imports and producers with arbitrary method bodies.
The tests in `uses_scope_tests.rs` check both the receiver writes and the routes that expose them.

An unbound name does not prove a builtin base. For a written builtin base, check
`object`, `BaseException`, `Exception` or `ValueError` only when no binding shadows it.
Keep special fields, exception `args`, slots and possible class descriptors open.
Other builtins can add descriptors such as `OSError.filename`. Multiple bases stay open.
`uses_scope_state_tests.rs` checks these limits and hostile project bases.

Do not add a recursive resolver for project bases. Even a proven base does not
exclude an unbound method call or access through a module namespace. The CE scan
still encounters these independent proof limits. A base-only change cannot solve them.
