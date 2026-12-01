# AD-2190: Rust doors read written compiler sites

`complete_requires` and `interface_boundary` use the written sites of each
verified Rust build. A named path uses the compiler binding at the provider
the caller names. A local alias delegates to its binding site. Each qualified
suffix still needs its own check. A re-export is also a site of its provider.
Only a public re-export at the library root checks its destination publication.

A method, overloaded operator, or field selector uses its compiler-resolved
owner. An operation on a nominal type uses that type's definition identity.
A selected implementation in another component needs a separate permission.
A blanket implementation has no nominal owner for its type parameter.
The compiler's stable definition hash includes the crate identity.

An exact grant covers the identity that the compiler binds to that entry.
A module grant covers its exposed entries. An exact interface entry publishes
the bound identity of that provider, including a re-export at its crate root.
A grant for the factory does not grant the type that the factory returns.

The compiler inventory comes from items in the active build. Hygienic spans
retain the source tokens inside a macro expansion. A source location without
a reliable origin or an operation without a unique owner keeps the rule
UNKNOWN. A violation from a verified build wins over a missing proof.

The compiler facts use the existing Rust build verification and worker
boundary. A request for compiler facts without a verified build cannot prove
PASS. Other collectors and lexical-only requests retain their existing rules.
The same physical edges still feed cycles and forbidden dependencies.
Execution windows and hygiene use their independent facts.

This decision supersedes the operand receipt of AD-2080 and the possible
publication route of AD-1136 for these two rules. It supersedes the use of
AD-428, AD-604, and AD-608 route hops to judge compiled Rust sites.
