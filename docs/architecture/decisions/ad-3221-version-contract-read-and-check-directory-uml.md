# AD-3221: Version contract read and check directory UML

The typed node response uses operation `contract_v2` and schema
`archkeel-core-contract-2`. The result states that version. The Core refuses the old `contract`
operation with a typed refusal. An old Core refuses the new operation. Neither side reads a
response of the other version as its own.

A directory node is the component declaration. Its grammar has no separate provenance field.
The graph check therefore does not require separate provenance for the component owners and
requirements that it constructs from directory nodes. This does not add a provenance value.
The check still requires independent provenance for UML entities, relationships and scopes.
Versioned contracts keep their existing component provenance requirement.

The node schema checks structural bounds that the parser checks. It does not replace the parser
or validate references between declarations. Contract read still performs those checks.
The Core and Python tests exercise a directory tree with UML, a missing UML provenance, the
version boundary and invalid rule fields.
