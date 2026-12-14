# AD-3981 Check active member declarations

The method projection lost names when a method had no signature (#2617).
Keep each active method name on its type. Keep signatures only in the signature projection.
Check the names on the bound owner. Do not invent a signature binding (AD-3527).
The built-in check of AD-3977 also compares record fields and enum variants.
An authored rule retains its additional opaque field and alias checks.

The Python producer can close a plain annotated class or a measured enum when it accounts
for every statement and sees no possible member writes. Unread bases, decorators, dynamic
writes and skipped definitions keep the inventory partial. Field and method expressions
can bind class names. Accept only constant values and defaults, and simple evaluated
annotations (AD-3647). Future annotations do not run in the class body. Python rejects
assignment expressions in these postponed annotations before the survey.
A measured method can prove presence. Only a complete inventory can prove absence.
A missing owner binding stays UNKNOWN.
Keep the separate holds for omittable fields, planned items and opaque access (SM15).

Treating a partial inventory as empty gives false findings. Requiring a signature to check
a method name misses absent methods. `members_without_a_rule` tests both cases, field types,
enum names, `Any` and missing bindings. The explicit rule tests cover partial inventories.

A decorator can replace a class. A writer can also change or delete a method.
Keep the written declaration and the sites in its body. Use the existing
`source_member_binding_static` fact for presence and signature checks.
A partial inventory alone cannot distinguish replacement from an extra member.
The owner tests cover replacement, deletion and a writer imported by alias.

A base class can supply a metaclass that removes a declared method.
Use the collector's existing class proof for inherited or decorated
owners. Keep the method site when that proof is missing.
