# AD-4108: Name transport types on grants

Status: Draft. The architect must decide the contract change.

## Problem

Consumers repeat provider types with empty member lists. Many of these types
already follow from a selected signature or another granted type.
Removing all empty lists loses some bindings. It can also remove the last
member restriction that tells Eval to check missing evidence.

## Decision

Use `types` for additional transport roots. Keep `uses` for explicit members.

```json
{
  "component": "store",
  "rationale": "Pass a token and read the row identifier.",
  "through": [],
  "types": ["Token"],
  "uses": [{"type": "Row", "members": ["id"]}]
}
```

Each name must identify one active, bound local type of the provider.
Reject duplicates and overlaps with direct or inherited uses or operation bindings.
Aliases still require explicit `uses` with empty members. Never follow an alias to its target.

Contract projects each transport root as the same empty member restriction as before.
The existing projection computes the referenced types in provider order.
It grants no members. Eval still checks opaque access and missing evidence.
An empty `through` selects no operation or interface.

## Limits and checks

Omit redundant roots only if the binding set and member checks stay the same.
Keep the explicit restriction from `native-collect` to `native-python`:
the signatures cover both types, but removing both entries removes the grant's member check.
Do not infer transport from all provider declarations or add another resolver.

`transport_preserves_member_denials_and_rejects_ambiguous_grants` checks the projection and invalid inputs.
Compare `contract_v2` before and after the migration. Check every binding,
nonempty member list, grant with a member restriction, hold and issue.
