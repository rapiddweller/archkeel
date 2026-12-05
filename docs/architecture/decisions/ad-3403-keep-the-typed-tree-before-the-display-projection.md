# AD-3403: Keep the typed tree before the display projection

The Core contract operation reads the validated `ContractTree` before it builds the display
result. Its response includes the normalized typed contract and the directory grammar marker.
It retains the existing display projection for Target. The display projection is not an
authoring input: it omits rule and declaration fields.

The tree read does not start collection. The existing tree assembly validates IDs and references.
The operation does not authorize the contract.

We reject a second parser and an authoring path that reconstructs a contract from the display.
The typed result is the existing Contract model, not the original JSON document. Parsing can
normalize defaults and presence. The result is not a serializer for the directory grammar.
It is not a complete Node document for editing. In particular, absent and empty `rules`,
absent and null `public`, and absent and empty `through` are not distinguished.
The Contract node parser retains those node and requirement field presences on `Node`.
Directory assembly retains each parsed node by its source path. Core does not yet publish these
nodes. The presence of fields inside rules and declarations is not retained. The parser result is
not yet a writable document.
`serialize_node` writes nodes with `interface_boundary` and `no_component_cycles` rules and
without non-null declarations. These rules retain the presence of their optional fields. The
serializer refuses other rules and non-null declarations until their field presence is retained.
It does not write a repository file.
The `version` in the typed model names the rule feature version, not the directory grammar.
The separate `contract_schema` field identifies the directory grammar.
This change adds no authoring operation or writer.

On Unix, the contract reader opens each directory relative to a held handle with `NOFOLLOW`.
It opens the root from the filesystem root in the same way. A replacement path or a symlink
cannot redirect a later read through that handle. A concurrent rename can move an already open
directory, so a held handle alone does not prove that the directory is still below the root.
On Windows, the existing path-based reader remains. It does not give the Unix guarantee.

Neither reader is a write protection boundary. A writer must check the revision while its
cooperating writers hold the same lock. It must check again immediately before atomic replacement.
An external writer can still change a file between that last check and replacement: an advisory
lock and ordinary rename do not provide compare-and-swap. A writer must state that limit and
refuse platforms where it cannot meet its stated guarantee. Multi-file crash atomicity is not
provided.

`typed_read_keeps_rules_and_declarations_without_collection` checks the normalized read.
`typed_read_refuses_duplicate_ids_without_a_partial_tree` checks a refusal.
