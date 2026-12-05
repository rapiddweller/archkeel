# AD-3233 Publish declared UML with the Target snapshot

The Target snapshot stores the root node's parsed UML declaration as JSON.
The map query returns that declaration with the Target map.
It does not store the complete nodes or parse the contract again.
Snapshot format 20 makes an older cached Target rebuild on the next launch.

The component view uses the existing component map.
The interface and class views show declared classifiers and their declared members.
They show supported explicit relationships between classifiers in the view.
They do not infer an interface role, relationship, type, error or multiplicity.
The views show the whole contract, not the current component scope.
The source scan and its observed type shapes remain separate.

The map does not yet draw relationships to members or components in these views.
It does not establish whether an annotation names a declared entity.
The contract does not supply dedicated error, constraint or multiplicity fields.
The relationship notation and view filters are specified by
[AD-3234](ad-3234-distinguish-realization-from-dependency.md).
