# AD-3213: Preserve rule and declaration fields in directory nodes

The node serializer writes every supported rule kind from the typed Contract model.
The model retains optional field presence when the parser normalizes a value.
It also retains the spelling of reach declarations and the presence of their optional lists.

The serializer writes declaration lists, budgets, premises, window patterns and reach records.
It refuses UML declarations because their nested field presence is not yet retained.
It does not write repository files or change contract authorization.

The node roundtrip tests check absent and present defaults, null and empty lists.
They check the refusal for UML declarations.
