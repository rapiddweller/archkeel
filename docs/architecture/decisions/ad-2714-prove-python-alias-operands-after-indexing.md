# AD-2714: Prove Python alias operands after indexing

**Status.** Owner decision 17 Dec 2026. Alexander Kell. Extends AD-2636 and addresses the limit in AD-3967.

**Cause.** The written form of `Element: TypeAlias = X | Missing` supplied the alias kind.
The exact grant then covered both a direct import and a facade import without evidence for `Missing`.

**Decision.** An exact alias grant in `complete_requires` checks a written commitment.
The provider must declare the alias explicitly. Each named operand must have an available binding with an owner, a route and evidence.
The escape survey and Eval check runtime changes independently. The annotation and class proofs still check the operations they need.
An escape can change what runs. It cannot change which name the author wrote.

Keep the original expression. Resolve its operands in the declaring module after the collector indexes classes, imports and re-exports.
Use the existing name resolver and the binding order of an eager assignment.
Use the local module binding even when a re-export also records its name.
Keep the terminal module or external symbol in the existing re-export walk.
Check the external identity, so renaming `typing.Any` cannot prove an operand.
Resolve the first class after the module prefix. Check its nested path in the class index.
For `T = TypeVar("T")`, the assignment binds `T`. The grant does not certify the constructor or the result of `T[int]`.
Read names in subscriptions and unions without checking their roles or argument counts.
`None | None` has two literal operands and no missing name. Its exact grant can pass even though Python raises `TypeError`.
For `import collections.abc`, the binding is `collections`. Append `abc` only once when resolving `collections.abc.Iterable`.
For `import collections.abc as collections`, the binding refers to `collections.abc`.
Use the module that `import_target` recorded. The local name alone cannot distinguish the two imports.
An alias can depend only on resolved aliases. A cycle cannot supply its own proof.
The explicit declaration determines the kind, even when an operand has no binding.
Keep each occurrence, qualified binding, position, resolution status and cause. Publish these in Explorer even without a rule.
Pass the cause through alias chains and facades: missing name, missing nested member, late binding or opaque operand.
Model retains the cause. Eval checks both the declaration and its binding evidence at the written port.
It names the cause in the hold. See the [evidence grants](ad-4409-grant-the-alias-gap-vocabulary.md).

**Alternatives.** An early check lacks nested classes and imported aliases.
A second resolver in Eval can disagree with the collector. Rejecting the spelling `Any` rejects a local class with that name.
Checking whether Python produces a valid type conflates the two commitments and duplicates a type checker's work.

**Limits.** The collector checks written external paths, not the contents of external packages.
Star imports do not prove a unique binding. The alias stays undecided.
Computed operands and aliases still pending after the existing declaration rounds remain unproven.
Under AD-4406, stop at the written binding. Use a Python type checker to check type expressions.
The escape survey covers scanned modules. An external module handoff alone does not establish a window.

**Checks.** `incomplete_alias_operands_remain_undecided_at_both_ports` checks missing names, missing members, later bindings and opaque operands.
It checks both local and imported alias chains. `valid_operands_keep_the_alias_at_both_ports` checks the valid forms and denied sibling imports.
`reexported_module_keeps_the_alias_at_both_ports` and `module_qualified_nested_class_keeps_the_alias_at_both_ports` check the two module paths.
`python_alias_operand_routes_at_both_ports` checks scanned and external names, re-exports, star imports, qualified modules and nested classes at both ports.
`alias_grants_check_bindings_without_evaluating_types` checks the written commitment.
`dataclass_fields_keep_their_arity_check` checks that eager fields still require a valid argument count.
`a_handoff_before_rebinding_keeps_the_scanned_module_window` checks the independent runtime commitment.
