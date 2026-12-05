# AD-3212: Preserve structure rule fields in directory nodes

The directory node serializer writes the supported structure rules from the typed Contract model.
It retains whether the optional type-checking flag was present.
The parser rejects null for this flag, so a Boolean presence field is sufficient.
The layer rule rejects null and empty component lists, and its optional list retains absence.

The serializer continues to refuse other rule kinds and non-null declarations.
Writing normalized fields without their source presence can change the document.
This decision does not authorize writes to the repository or change contract authorization.

`directory_roundtrip_preserves_structure_rules` checks missing and present flags and each added rule.
`directory_serialization_refuses_unimplemented_rules_and_declarations` checks the remaining refusal.
