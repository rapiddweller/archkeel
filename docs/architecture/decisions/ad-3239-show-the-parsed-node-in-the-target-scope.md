# AD-3239 Show the parsed node in the Target scope

The Target publisher retains the Core's parsed node documents and their repository-relative paths.
Component rows carry `contract_path` when the Core supplies a node for the component.
The existing scoped `overview` query returns `contract_path` and `contract_node` for that scope.
It omits both fields when the snapshot has no node for the scope.

The node belongs to the revision in the same reply.
It preserves declared fields and their presence. It does not preserve the source bytes.
We reject rereading the file because the working tree can change after publication.
We reject adding the document to each component row because map and search pages do not need it.
This extends [AD-3233](ad-3233-publish-declared-uml-with-the-target-snapshot.md).
The Target tests check a nested node, a leaf, and a snapshot without node documents.
