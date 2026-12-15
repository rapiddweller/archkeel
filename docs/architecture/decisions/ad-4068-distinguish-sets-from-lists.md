# AD-4068 Distinguish sets from lists

The owner approved `{"set": T}` in the marker-6 grammar. A set contains
distinct values. It requires no order. A list can repeat a value.
`WorkspaceMembers` declares three sets of text and a map from member paths
to sets of test targets. Cargo remains the source of the targets.

Contract owns the grammar and references. Studio uses the generated schema
and displays the element type. Eval compares written Rust `BTreeSet<T>` and
`HashSet<T>` annotations. It checks the element recursively. An unsupported
path, extra type argument or unknown element cannot establish a match.
This comparison does not resolve imports. Other language mappings stay open.

The grammar adds one definition and one alternative to `TypeExpr`. Older
readers reject contracts that use the new form. The grants do not change.
