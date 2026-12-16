# AD-4105: Publish member grants in a provider interface

Both the contract result and the verification topology publish `effective_uses`
from the projected requirement. An empty list means no effective members.
Relationship review uses that list even if a live document states something else.
Only the first page carries grants. Keep the last grant with the first site when
both fit. If they exceed the response limit, report the omitted grant count.
The shell checks `if`, `then` and `contains` in the generated grammar with the
existing validator. The test oracle checks the conditional list constraint.

**Status.** Owner decision. Extends [AD-4103](ad-4103-grant-a-named-provider-interface.md) and amends
[AD-3405](ad-3405-contract-v6-grammar-reader-and-freeze.md).

**Reason.** The provider can own one named set of member grants. The consumers of FACTS need the
same two identifier methods. Repeating those grants at each consumer can make their permissions differ.

**Decision.** A provider interface can include `uses`, with the same `type` and `members` fields
as consumer `uses`. The type must be local, active and explicitly bound. Each member must be declared,
active and unambiguous. An interface with `operations: []` must list at least one member.

Only a whole-interface selector grants those member permissions. An explicit `interface.operation`
can still grant transport of types from its signature. It gives no permission from the interface's
`uses`. `members: []` permits transport only.

The Contract sends the effective `MemberUse` entries and type bindings through the existing grant
projection. It refuses overlapping type uses and operation bindings. A repeated type use overlaps
because each entry also grants transport of that type. Eval uses the same member evidence and
verdict rules for both declaration forms. The symbol-based check denies a measured member access
when the grant authorizes only transport of the type.

**Limit.** An opaque type does not expose an undeclared field or method. A member declaration
never substitutes for evidence of an observed access. A collector without the necessary member
evidence gives UNKNOWN when the rule needs that evidence.

**Rejected.** Inferring rights from the types in an operation signature would grant members the
provider never named. A second member check for interfaces would duplicate the existing check.

**Evidence.** Native tests check declaration validity, projection and missing member evidence.
CLI fixtures run permitted and forbidden member accesses. The FACTS pilot moves the `FactId.as_str`
and `EvidenceId.as_str` permissions to `identifiers`. A comparison of the effective grants checks
that the pilot changes no type binding or member permission.
