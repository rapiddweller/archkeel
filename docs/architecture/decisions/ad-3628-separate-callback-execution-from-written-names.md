# AD-3628 Separate callback execution from written names

A direct call of a local generic callable names the local binding.
The caller can supply different functions. The missing target matters
for the dependency graph, even when every name in the source is known.

The Rust worker records this distinction at the call. It must resolve
the local path and the trait operation. An unresolved instance, a macro
expansion or a compiled example gives no such proof. Arguments, type
references and written function items retain their own evidence.

Only the linked, trusted scan carries the distinction to Eval.
The public facts and audit formats stay unchanged. A missing marker
gives no relief. Stored results keep their recorded verdict.

Eval applies AD-924 only to direct source-name checks. Other missing
names still hold the rule. A forbidden name still fails it. AD-3439
continues to apply to rules that need the target. No edge is inferred.

The callback tests check a function item and a closure. Each case
must fail for the named function and pass for an absent type under
the source-name rule. The same type check without that option and
the module cycle check must stay open without further evidence.
AD-3631 specifies the separate runtime evidence for written cycles.
