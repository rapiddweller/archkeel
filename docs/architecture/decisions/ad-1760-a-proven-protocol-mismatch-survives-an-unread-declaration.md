# AD-1760: A proven Protocol mismatch survives an unread declaration

**Status.** Accepted.

**Decision.** Read the canonical Protocol and the selected member before testing the completeness of the written initialization. An unread declaration can hold PASS. It does not erase a mismatch between two proven bindings or a selected member without an annotation.

Keep the provider, binding, and class checks. The binding check can ignore the body of a module branch guarded by the Python literal `False`. That body does not run and cannot replace the provider or the member type. Keep the complete written initialization check for PASS and for the other readers in [AD-1711](ad-1711-module-initialization-needs-positive-evidence.md).

An escape can open a class inventory without erasing a written member (#2306, M1.2g).
Keep its declaration and citation when the existing class and binding checks still hold.
A canonical Protocol opened by an escape can support FAIL only if its body leaves
`_is_protocol` unbound and the standard library proof still holds. Both the member
inventory and the canonical Protocol must be closed for PASS.

**Limit.** A live initializer can change which Protocol the contract names. It can also make `object` resolve to the required Protocol. Keep UNKNOWN if the initializer can affect that proof. The spelling of the annotation alone does not give FAIL.

**Rejected.** Drop the initialization and binding checks for all mismatches. That would give FAIL when a live initializer changes a required binding.

**Checked by.** `tests/test_cli_python_protocol_declarations.py` keeps three known violations and holds a matching annotation when the written initialization is incomplete. It runs a live initializer in CPython to check that `object` can resolve to the required Protocol.
