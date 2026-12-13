# AD-3967: Keep Python alias operand resolution in the collector

**Status.** Rejected proposal for a separate operand check. AD-2636 still applies.

**Cause.** The Python declaration reader accepted every name in an explicit alias.
An exact grant could cover `X | Missing` or `tuple[Opaque, ...]` with `Any as Opaque`.
The facade then copied the same unproven alias kind.

**Decision.** Keep the written alias rule. Do not build a second resolver in the declaration reader.
It runs before the collector indexes all nested classes and resolves imports across modules.
The attempted check rejected valid dotted imports, nested classes, imported aliases and builtin types.

**Limit.** An exact grant checks the written alias, not each operand.
An opaque or missing operand can still give a covered import. A complete check needs the collector's resolved identities.

**Checks.** `explicit_alias_import_requires_one_origin_and_the_exact_grant` checks direct imports, facades and the sibling grant.
`valid_operands_keep_the_alias_at_both_ports` checks the valid forms that the proposed check rejected.
