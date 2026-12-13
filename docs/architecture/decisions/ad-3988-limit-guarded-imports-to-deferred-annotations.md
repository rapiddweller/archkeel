# AD-3988: Limit guarded imports to deferred annotations

## Decision

For #2648, keep the guard evidence of AD-450 separate from runtime names.
CPython sets `TYPE_CHECKING = False` in `Lib/typing.py` at lines
2501/3249/3160/3484 on the 3.10/3.11/3.12/3.13 branches.
Use the AD-3986 table to verify the guard. Require a sole direct import
in the body of a module-level guard and a proven target from AD-3987.

The annotation reader can read that leaf when the module postpones
annotations or the entire annotation is a string. Decide this once
at the outer expression. A quoted part of `list['T']` does not qualify.

Do not add the name to the runtime index. A future import does not defer
the right side of `Alias: TypeAlias = list[T]`. A base class also needs
a runtime binding. Both uses keep their hold.

## Checks

`guarded_annotation_tests.rs` checks the same name at deferred and eager
sites, including an alias value and a base. It also checks guard replacement,
unproven targets, a cycle and a second binding.
