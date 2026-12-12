# AD-3523: Verify frozen sets of enum literals

**Problem.** The exact constant grant in AD-3405 needs evidence that the binding names a constant.
The Python collector classified every call as an unknown value, including a frozen set of local enum literals (#2573).

**Decision.** Extend the Python declaration reader in AD-520. Reuse the Ruff tree, the sole binder and the existing enum inventory.
Accept the unshadowed builtin `frozenset` with one set display of known members of local, undecorated enums without methods.
The assignment must immediately follow that enum. An intervening statement can replace a member or expose the class.
Keep other calls as bindings. Eval still requires a provider declaration and an exact consumer grant.
A granted enum gives no permission to import a collection of its members.

**Limits.** This proves the written constant binding. It does not evaluate Python, prove type conformity or authorize runtime effects.
Do not infer a constant from capitalization or an annotation.
The contract has no builtin set type. A planned data type retains its own lifecycle gap.

**Checks.** `only_closed_enum_literals_can_prove_a_computed_frozen_set` rejects open inventories, decorated classes and unknown members.
`computed_constant_needs_proven_binding_and_exact_grant` checks the exact grant, sibling, missing grant, shadowed builtin and unknown input.
