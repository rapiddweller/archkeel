# AD-4114: Publish a record projection

Status: Approved by the architect, December 2026

## Decision

A provider may publish all current and future public fields of one record as a unit.
The consumer needs an explicit grant. This amends SM15 for that case.

Introduce a projection only for a class B record (a shared data view).
Every consumer with any field right on that record must already have all its public fields.
The migration must add no permission. Keep the existing FACTS interfaces and methods.
This decision covers the 59 measured FACTS records at `138b4f49a`.
Each further record needs a new measurement and an architect decision.

## Reason

Model and Python both have permission to access all 14 fields of `FileMeasures`.
Adding a count to that projection need not change the architecture.
Today the provider must list the fields and the grants must repeat their names.
Conversely, TypeScript has permission to access only `ImportData.binding`.
Publishing all 36 fields there would give TypeScript 35 more permissions.

## Contract

Give a record one alternative to `fields`: `projection`, a list of local transport types.
An empty list means no further type transport. Keep the existing binding and method declarations.

```json
{
  "kind": "record",
  "name": "FileMeasures",
  "binding": "native.archkeel_facts.measures:FileMeasures",
  "projection": ["ModuleName"]
}
```

In an interface or a direct grant, select the projection explicitly:

```json
{"type": "FileMeasures", "projection": true}
```

1. Contract accepts this grant only for an active, uniquely bound provider record with a projection.
   Allow optional `members` for separately declared methods. Reject duplicate or overlapping grants.
   An explicit projection satisfies the member requirement for an interface with no operations.
2. Keep the rules of AD-4103, AD-4105 and AD-4108 for existing selectors.
   Only a whole interface inherits its projection grant. Neither `types` nor `members: []` alone grants fields.
3. Use the existing transport closure for the listed types. Require unique, active local bindings.
   Do not derive transport from new source fields. Never grant members of a referenced type.
4. Carry the projection permission in `MemberUse` and `effective_uses`. Keep each observed member and its evidence.
   Do not expand the permission from a list of observed sites.
5. Eval checks the same provider, publication route and nominal owner for written and symbol accesses.
   Only a proven public field of that record qualifies. A method needs its own grant.
   Missing proof that can change the decision gives UNKNOWN.
6. A projection promises no exact field names, types or count. Keep `fields` for a shape commitment or a narrower view.
   Never use a projection to discharge an existing field conformity check.

## Limits and rejected alternatives

The permission covers field access. It does not prove a read rather than a write.
Use it only where that distinction needs no independent decision. Keep mutation operations explicit.
Keep internal state outside the projection. A new public field is visible to **all** projection grantees by design.
If that is not acceptable, retain the named fields.

Granting fields through transport would expose nested state. A wildcard over declared members would still require the field list.
Removing fields without preserving their type references would silently remove transport rights.
Keep those references once at the provider, not once per consumer.

## Required counterexamples

- Add a public field. A projection grantee can access it. A transport-only caller cannot.
- Deny a private field, a same-name method, a different owner and a nested member without its own grant.
- Keep UNKNOWN for an ambiguous owner or missing field evidence. Retain any independent FAIL.
- Reject a projection on an opaque type, alias, enumeration, planned type or unbound type.
- Check both Eval paths, schema and Writer round trips, topology and access evidence.
  Compare the full sets of bindings and member rights before and after the migration.
  Run the system self-check. A PASS alone cannot show that no permission grew.

## Amendment (2026-12-31, issue #3298): selected record fields (`open_fields: true`)

Status: Approved by the owner (Alex), 2026-12-31, for ArchKeel 5.0.

A record now has three explicit modes:

1. **Closed record** (default: `fields`, no `open_fields`, no `projection`): exact field set; an added public field fails.
2. **Selected-fields record** (`fields`, `open_fields: true`, no `projection`): `fields` states a selected subset. Mapped to `DeclaredTypeKind::SelectedRecord`.
3. **Projection record** (`projection`, no `fields`, no `open_fields`, no `lifecycle`): grants all public fields as a unit under the rules above.

Rules for `open_fields: true`:

- Require `fields`. Forbid `projection`. Reject `open_fields: false`. Do not overload `projection`.
- Reject `Use.projection: true` on a selected-fields record. Reuse `Use { type, members }` and `MemberUse` unchanged.
- In Eval `type_conformity`, check record kind, complete attribute inventory, static binding, and existence, public visibility, and type annotation of each declared field. Skip undeclared attributes (including unselected fields with unknown visibility).
- In Eval `requires_uses` and `requires_written`, deny any ungranted field, including transport-only grants and nested types. On symbol sites, require the member kind to match the declaration (field vs. method); a collision stays `UNKNOWN`.
- In `hygiene.rs`, retire `DataType.fields` for `SelectedRecord` under the same conditions as `Record` (measured or `signature_conformity`, and no `omittable: true` field).

Limits:

- No collector changes and no new language semantics.
- Existing closed `Record` and `Projection` meanings stay unchanged.
