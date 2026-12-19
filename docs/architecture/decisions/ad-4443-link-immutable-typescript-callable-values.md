# AD-4443 Link immutable TypeScript callable values

Extend the TypeScript navigation evidence in [AD-4407](ad-4407-evaluate-resolvers-for-code-navigation.md).

A callable type can declare the selected signature separately from the value that runs. When the signature is outside the bound symbol, require an identifier at the call site. Use tsrs symbol identity and the initializer of that identifier’s single immutable binding. Admit an indexed function literal or an identifier that binds directly to one. For a factory call, tsrs must select the immutable arrow factory itself. Its body must return an indexed function literal directly or after straight-line declarations and expressions.

The evidence names the function that the call can enter. The factory can still return closures with different captured values. This path retains unresolved causes for direct property reads, aliases of property reads, mutable bindings and alternate returns. The existing call fact carries the source candidate with its original call location. It gives no new binding proof.

The `typed_const_calls_keep_the_implementation_anchor` test checks the target locations and refuses a mutable binding and a factory with alternate results.
The `typed_namespace_properties_do_not_prove_a_callable_value` test passes a structurally compatible object with another implementation. Both the direct property call and its local alias stay unresolved.
