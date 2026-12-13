# AD-3235 Keep undrawn UML declarations accessible

The UML views distinguish an absent list from a declared empty list.
An absent UML declaration is not an empty UML declaration.
A snapshot that does not contain UML publication reports it as unavailable.

Each UML view lists every entity and relationship it does not draw.
The list includes the complete published declaration, without inferred edges.
The list scrolls and does not truncate its records.
The current map query has no pagination for the UML declaration.

Member details show the written parameter kind, default status and provenance.
An absent field stays marked as not declared; explicit null stays visible as null.
If layout fails, the list retains every declared entity and relationship.
The Core still refuses invalid UML and missing required provenance.
