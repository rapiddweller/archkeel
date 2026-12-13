# AD-3215: Serialize parsed nodes through the existing document serializer

The contract reader retains typed nodes and the presence of their source fields.
Consumers need to embed those nodes in a typed response without serializing them again.
`Node` implements `Serialize` through the existing directory document serializer.
The byte serializer uses the same implementation.

We reject a second node representation because it can lose field presence or diverge from
the contract parser. This decision does not add nodes to the Core response or define a
schema for that response. Those changes require a schema for the node document.

The node serialization tests check direct serialization, missing and null fields, empty
lists, and nested UML field presence.
