# AD-2714: Prove Python alias operands after indexing

**Status.** Proposed for #2714. Extends AD-2636 and addresses the limit in AD-3967.

**Cause.** The written form of `Element: TypeAlias = X | Missing` supplied the alias kind.
The exact grant then covered both a direct import and a facade import without evidence for `Missing`.

**Decision.** Keep the original expression. Resolve its operands in the declaring module after the collector indexes classes, imports and re-exports.
Use the existing name resolver and the binding order of an eager assignment.
Use the local module binding even when a re-export also records its name.
Keep the terminal module or external symbol in the existing re-export walk.
Check the external identity, so renaming `typing.Any` cannot prove an operand.
Resolve the first class after the module prefix. Check its nested path in the class index.
For a binding such as `T = TypeVar("T")`, use the standard reader's proof for the resolved name.
A proven leaf can be a type argument in `list[T]`. It does not prove that `T[int]` works.
Keep the required role on each alias dependency. `X: TypeAlias = T` cannot turn a leaf into a subscription head.
`X: TypeAlias = list` preserves the generic head. Only a proven parameter specification can replace a callable parameter list by name.
Resolve the head before checking its key. A tuple such as `(T,)` has no proven head.
For `import collections.abc`, the binding is `collections`. Append `abc` only once when resolving `collections.abc.Iterable`.
For `import collections.abc as collections`, the binding refers to `collections.abc`.
Use the module that `import_target` recorded. The local name alone cannot distinguish the two imports.
An assignment of `typing.List` preserves its one-argument head. Applying it once does not preserve that head.
For a direct collection head, check the resolved path and the argument count.
Reject a write to the name or an escape of the imported head, its module or a parent package.
Passing `OrderedDict` as a factory does not pass `collections` or `collections.abc.Mapping` to the factory user.
A read of `topology.modules` can block propagation through an assignment. It does not change the written import.
A union can expose `Mapping[str, str]` after subscription. This does not expose `Mapping` before the lookup.
An alias can depend only on proven aliases. A cycle cannot supply its own proof.
Keep the binding, written expression and evidence when the collector cannot prove the kind.
Copy only a proven kind to a facade. Eval decides the grant at the written port.

**Alternatives.** An early check lacks nested classes and imported aliases.
A second resolver in Eval can disagree with the collector. Rejecting the spelling `Any` rejects a local class with that name.

**Limits.** The collector checks written external paths, not the contents of external packages.
Star imports do not prove a unique binding. The alias stays undecided.
The standard proof follows AD-3986. Python 3.14 and incomplete inputs supply no standard proof.
This also withholds `Union`, `Optional` and `Callable` applications that require a verified standard head.
It does not evaluate Python operators. Aliases still pending after the existing declaration rounds remain unproven.

**Checks.** `incomplete_alias_operands_remain_undecided_at_both_ports` checks missing names, missing members, later bindings and opaque operands.
It checks both local and imported alias chains. `valid_operands_keep_the_alias_at_both_ports` checks the valid forms and denied sibling imports.
`reexported_module_keeps_the_alias_at_both_ports` and `module_qualified_nested_class_keeps_the_alias_at_both_ports` check the two module paths.
`python_alias_operand_routes_at_both_ports` checks scanned and external names, re-exports, star imports, qualified modules and nested classes at both ports.
`python_alias_operand_kinds_at_both_ports` and `unproven_typing_operands_stay_unknown_at_both_ports` check generic aliases and their counterexamples.
