# AD-3011: Keep the typed tree before the display projection

The Core contract operation reads the complete validated `ContractTree` before it builds the
display result. The internal `read_tree` operation returns that tree and the repository reader.
The display result is not an authoring input: it omits rule and declaration fields.

The tree read does not start collection. The existing tree assembly validates IDs and references.
The operation does not authorize the contract.

We reject a second parser and an authoring path that reconstructs a contract from the display.
The tree is internal to Core; this change adds no external authoring API or writer.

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

`typed_read_keeps_rules_and_declarations_without_collection` checks the complete read.
`typed_read_refuses_duplicate_ids_without_a_partial_tree` checks a refusal.
