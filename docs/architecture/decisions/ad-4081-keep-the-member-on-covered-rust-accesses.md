# AD-4081 Keep the member on covered Rust accesses

Eval reported `uses:Order.total` for a denial but only `Order` after
the owner permitted `total`. A reader could not distinguish the covered
member from transport of the type.

Keep the matched type and member when `uses` proves the access.
Use the same observed binding as the denial. Keep the actual port in
`granted_operation`. Explicit operation grants still name their operation.
Studio and MCP read the decision without resolving the member again.

If another build leaves the same written site undecided, both rows keep
the common type binding. One build cannot supply another build's member.
Keep both verdicts and the reason for the hold. The shell still rejects
conflicting bindings under AD-3900.

The written access tests check a selected method and a field. An unknown
member still holds the decision. A different member still fails.
