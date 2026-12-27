# AD-4450. Collect Kotlin syntax with the pinned Kotlin grammar

**Scope.** The owner approved the Kotlin parser dependencies for #2943 on 20 December 2026.
This decision covers source text supplied to the collector. No permission to use a Runner,
Admission, FACTS or project build follows from this decision.

Use the existing Tree-sitter 0.25 runtime with the crate
[tree-sitter-kotlin-codanna](https://crates.io/crates/tree-sitter-kotlin-codanna)
0.4.0 (MIT). The amendment below gives the reason for this crate. Only `native-kotlin` can use this grammar. The grammar uses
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

## Amendment: replace the grammar crate

**Status.** Accepted (#3201). The owner approved the grammar and its source on 26 December 2026.

`tree-sitter-kotlin-codanna` 0.4.0 replaces `tree-sitter-kotlin-ng` 1.1.0. The old crate goes.

**Reason.** The old grammar refuses valid Kotlin, for example a nested class with a line break before
its constructor. It also needs exponential time for some damaged files, so a scan can hang.
The table compares the two collectors on 4,987 files of kotlinpoet, okio, Exposed,
kotlinx.coroutines and ktor. #3201 gives the commits.

| | Old | New |
|---|---:|---:|
| Files with a parse error that the Kotlin compiler 2.2.0 accepts | 172 | 2 |
| Published definitions | 41,272 | 44,178 |
| Definitions lost in these five projects | - | 0 |
| Damaged files that need more than 5 s, of 3,000 | 12 | 0 |

40 definitions now have their type as owner. Before, they were functions of the file.

**Origin.** `src/`, `grammar.js`, `queries/`, `build.rs` and `LICENSE` in the crate are equal, byte for byte,
to commit `d6af96d2e23ef0a8ff5ab512864378cf08fba311` of
[fwcd/tree-sitter-kotlin](https://github.com/fwcd/tree-sitter-kotlin). A third party publishes the crate.
`Cargo.lock` pins its checksum. Compare a later version with fwcd before an update.

**Rejected.** A Git dependency on fwcd: it needs one more allowed source for the same content.
The fwcd crate 0.3.8 on crates.io: it is from August 2024 and does not hold this state.

**Limit.** Two valid files of kotlinpoet have a parse error with the new grammar only. The cause is a line
break between a lambda parameter and its `->`. ArchKeel reports a gap there. The definitions of
both files stay complete.

**Limit.** The grammar reads some valid declarations at the top level of a file as an expression, without
a parse error. It also accepts scripts, but the collector reads only `.kt` files, not `.kts`.
A `.kt` file holds only the package, imports, annotations, comments and declarations at its top level. The grammar
also puts the getter and the setter of a property there. So the collector reports a gap with the line
range for each other node, and reads nothing inside it. It does not rebuild the declaration.
The owner accepted this loss on 26 December 2026, because the gap has a file and a line.
[Known limits](../../known-limits.md) gives the forms, their upstream issues and the measured loss.

**Limit without a gap.** The grammar reads the body of this class as a lambda. The tree has no parse error
and no wrong node at the top level, so ArchKeel reports no gap for `companion` and `After`:

```kotlin
class X(b: B) : B by b {
    private companion object {
        fun mk() = 1
    }
}
class After
```

None of 9,131 files in eleven public projects has this form, so the collector has no rule for it.

The state `d6af96d` stays. The fwcd version 0.3.8 reads the first form, but in the measurement of the review
404 files have a parse error with it, and 4 with `d6af96d`.
