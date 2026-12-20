# AD-4451 Parse Java syntax with the published grammar

For #2943 the architect approved the Java collector's use of the shared
Tree-sitter runtime and the pinned Java grammar. This applies
[AD-3245](ad-3245-evaluate-existing-tools-before-building-generic-capability.md).

## Scope

The `native-java` component owns `archkeel-java-collector`. Its `collect`
operation takes one UTF-8 input. It returns written syntax sites and the
parser recovery flag. The component has no dependency on another workspace
component. This decision gives no caller access to the collector.

`EXTERNAL-TREE-SITTER` adds the Java collector to the runtime users.
`EXTERNAL-TREE-SITTER-JAVA` admits the Java grammar only there.
Cargo permits the Java collector to use the runtime and `tree-sitter-java`.
The grammar uses the existing `tree-sitter-language` binding.

## Build or reuse

The published MIT grammar `tree-sitter-java` 0.23.5 works with the workspace
runtime 0.25.10. It provides deterministic parsing without a JVM. ArchKeel
keeps only the traversal that selects the supported sites. The grammar
adds one package to the lock file and avoids maintaining a Java parser.

The tests cover repeatability, duplicate calls, UTF-8 byte positions and
parser recovery. A broken package must not yield a truncated package name.
An intact class remains visible after a package error. A clean parse gives
no evidence of resolved targets or complete project coverage.
