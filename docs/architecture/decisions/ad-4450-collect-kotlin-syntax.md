# AD-4450. Collect Kotlin syntax with the pinned Kotlin grammar

**Scope.** The owner approved the Kotlin parser dependencies for #2943 on 20 December 2026.
This decision covers source text supplied to the collector. No permission to use a Runner,
Admission, FACTS or project build follows from this decision.

Use the existing Tree-sitter 0.25 runtime with
[tree-sitter-kotlin-ng](https://github.com/tree-sitter-grammars/tree-sitter-kotlin)
1.1.0 (MIT). Only `native-kotlin` can use this grammar. The grammar uses
`tree-sitter-language`. The workspace contract restricts direct imports and
`src/engine/deny.toml` restricts the Cargo edges.

## Build or reuse (AD-3245)

The pinned grammar and runtime parse UTF-8 source deterministically. They remove the
need to maintain a Kotlin parser or run a JVM. The collector still owns the map from
grammar nodes to byte ranges and lexical owners. The grammar builds with the existing
C toolchain. This costs one additional dependency and avoids a second parser runtime.

The collector keeps syntax gaps and surviving sites together. A nested call records
its written expression and lexical scope. This does not establish a binding, a runtime
target or complete coverage. The unit tests check damaged input, nested calls,
constructor properties, companion objects and imports. Run
`cargo test --locked -p archkeel-kotlin-collector` from `src/engine` after a grammar update.
