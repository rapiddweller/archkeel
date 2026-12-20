# AD-4452 Link Java and Kotlin declarations to Studio

For #2943 the owner approved the Runner access needed to publish the
observations of [Java](ad-4451-collect-java-syntax.md) and
[Kotlin](ad-4450-collect-kotlin-syntax.md). The component contracts name
the operations, types and members used by the linked producers.

The grammars own parsing. Runner selects files under explicit roots,
uses Source to read them and maps written declarations to the existing
FACTS types. Build supplies provenance and Wire assembles the typed reply.
Admission checks the records and Runner verifies the reported input digests
before publication. The two profiles share this path because they publish
the same subset of declarations. Neither invokes a JVM or a build.

A file module identifies a path under a configured namespace. A method
has a lexical owner but no inferred dispatch kind. Member inventories are
partial. A source location cannot establish an import, visibility, a call
target or a runtime window. Eval keeps runtime obligations open. The
existing replay schema excludes the two linked profiles.

The [Studio test](../../../tests/test_explorer_jvm_symbols.py) follows a
class and its method to the source file and checks an independent file
limit. A removed file must invalidate the source link.
