# AD-3453: Planned operations need definition evidence

A reference to a planned operation does not prove its implementation. The review keeps the
operation as planned until one definition has a matching definition ID and observed file ID.
The existing nearest component owner must match the provider. Missing or ambiguous identity
remains unknown. The core verdict is unchanged.

We rejected treating imports and inferred receivers as definitions: both can exist without one.
We also rejected matching by name alone: different definitions can share a name.
The check recognizes function and method definitions with exact module and file identities;
other or incomplete evidence remains unobserved, not proof of absence.

Tests cover real scans with and without a definition, FAIL and UNKNOWN verdicts, imports,
inferred receivers, reexports, provider ownership, missing or mismatched file IDs, and ambiguous
definitions of any kind.
