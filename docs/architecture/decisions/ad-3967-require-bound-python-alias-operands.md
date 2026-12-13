# AD-3967: Require bound Python alias operands

**Status.** Proposed. Extends AD-2636.

**Cause.** The Python declaration reader accepted every name in an explicit alias.
An exact grant could cover `X | Missing` or `tuple[Opaque, ...]` with `Any as Opaque`.
The facade then copied the same unproven alias kind.

**Decision.** Check each operand before the reader emits the alias kind.
Use the module bindings, earlier classes and aliases, and the existing import targets.
Use the same resolved target for absolute and relative imports.
Retry readers of newly proven aliases up to the class index limit. A cycle cannot prove itself.
Check builtin types against the annotation and exception names, including the classes that only type expressions need.
Keep the binding when the reader cannot prove the kind. Eval then leaves the exact grant undecided.

**Alternatives and limits.** A spelling check misses renamed imports. A second resolver in Eval can disagree with Python.
An external import proves a written dependency, not the contents of the external package.
The reader does not infer a type from a call or evaluate a signature.

**Checks.** `explicit_alias_import_requires_one_origin_and_the_exact_grant` checks direct imports, facades and the sibling grant.
`an_unproven_operand_withholds_the_alias_kind_at_both_ports` checks opaque, missing, late, shadowed and reassigned operands.
`builtin_alias_operands_need_visible_type_names` checks `type[Model]`, `range`, `memoryview`, `ValueError` and their shadowed forms.
