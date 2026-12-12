# AD-2631 Python overloads have one written operation binding

**Status.** Proposed. Extends [AD-2210](ad-2210-python-doors-read-written-bindings.md) for #2631.

A Python operation can have consecutive `typing.overload` declarations and one
undecorated module-level implementation. The collector uses the implementation
as the written binding when those statements are the only binders of the name.
An overload declaration alone does not provide an implementation.

The decorator must have a sole direct import of `typing.overload`, or be
`overload` on a sole direct import of `typing`. The import must come first.
Aliases are allowed. A `typing` module in the scan prevents this proof.

The proof uses the existing module binders. It keeps runtime windows and
signature checks separate. Checking a decorator by its spelling alone can
accept a shadowed name. Widening callable-kind evidence would also affect
receivers and annotation readers.

The release-core test `test_overloaded_operation_import_uses_written_binding`
checks direct and facade grants, a missing grant, and unresolved bindings.
