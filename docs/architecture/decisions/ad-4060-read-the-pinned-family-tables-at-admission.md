# AD-4060 Read the pinned family tables at admission

**Reason.** Store validates standard library and SDK names for a family.
`pinned_names` returns only the names for one exact owner key. It cannot
establish which names occur in all supported versions of a family.

**Architect decision.** Store can read the published FACTS constants
`SDK_LIBRARIES` and `STANDARD_LIBRARY`. FACTS owns the tables. Store checks
the claims against the tables. No other constant is part of this grant.

**Checks.** Run the standard library tests. Check that the two named reads
leave the denied set and compare all other Store bindings.
