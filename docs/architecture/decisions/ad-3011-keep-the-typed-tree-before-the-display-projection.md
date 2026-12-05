# AD-3011: Keep the typed tree before the display projection

The Core contract operation reads the complete validated `ContractTree` before it builds the
display result. The internal `read_tree` operation returns that tree and the repository reader.
The display result is not an authoring input: it omits rule and declaration fields.

The tree read does not start collection. The existing tree assembly validates IDs and references.
The operation does not authorize the contract.

We reject a second parser and an authoring path that reconstructs a contract from the display.
The tree is internal to Core; this change adds no external authoring API or writer.

The repository reader still uses path checks rather than pinned directory handles. It does not
protect against concurrent path substitution. Do not use this read as a write protection boundary.
A writer must check the revision inside a protected boundary and refuse unsafe platforms.
An external writer that does not take the same lock is not protected by an advisory lock.

`typed_read_keeps_rules_and_declarations_without_collection` checks the complete read.
`typed_read_refuses_duplicate_ids_without_a_partial_tree` checks a refusal.
