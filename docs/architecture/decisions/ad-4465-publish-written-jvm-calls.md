# AD-4465 Publish written calls of Java and Kotlin

**Status.** Accepted. The owner approved this change and its contract rights, 2026-12-23.
Extends [AD-4453](ad-4453-return-typed-syntax-replies.md).

## Reason

The Java and Kotlin parsers already see each written call. The inventory dropped it.
`code_search` with `scope="calls"` found no site in these languages (issue #3015 found the gap
in the Kotlin callee).
This is evidence acquisition ([AD-4406](ad-4406-measure-deeply-govern-structurally-prove-selectively.md)).

## Decision

- Each parser supplies the written callee, the call site and the published caller.
  The parser owns the scope rules of its grammar.
- The shared inventory builds each call record once. A new syntax profile adds no record code.
- A call is unresolved and has no target. It changes no rule verdict.
- A call names a published function or method. Any other call belongs to its module.
- The Kotlin collector removes a prefix operator from the callee (issue #3015).
- Only the code index holds the calls. The calls stream exists only when `code_index` is set. The pass that builds it already sets `code_index` in the
  resolver settings of Python and Rust. Java and Kotlin now take the same value.
  A check and the Discovery Base have no call consumer and do not pay
  ([AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md), B).
- A search for JVM calls waits for the code index. [AD-4479](ad-4479-answer-a-written-call-search-while-the-code-index-builds.md)
  allows written calls, target not checked, only when the project scan store holds matching calls.
  Views that read only the Base show no Java or Kotlin call.

Rejected: the inventory derives the caller from source extents. Each parser would have to
report each unpublished scope too.

## Cost

[AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md), section B.

- **Consumer.** MCP `code_search` with `scope="calls"`.
- **Stage.** The code index, on request.
- **Cost.** The ArchKeel repository has no Java or Kotlin source, so its cost does not change.
  The table gives two public projects, median of 3 runs, baseline `e6981a7f1`. Other builds ran
  on the machine (load 7 to 9). Base and new runs alternate.

| Base with code index | jsoup before | jsoup after | kotlinpoet before | kotlinpoet after |
|---|---:|---:|---:|---:|
| Call rows | 0 | 36 475 | 0 | 14 967 |
| Time | 1.19 s | 1.59 s | 0.35 s | 0.51 s |
| Peak RSS | 489 MiB | 674 MiB | 72 MiB | 156 MiB |
| Store | 54.8 MB | 88.6 MB | 7.1 MB | 22.2 MB |

A check, a verification and the Discovery Base have the baseline cost: the same reply and store
bytes, and time and peak RSS within noise.

Rejected: calls in the Discovery Base. No reader needs them there, and on jsoup they took the
Base from 0.58 s and 410 MiB to 1.07 s and 920 MiB.

## Limits

- Java method references and enum constants with arguments are not calls.
- Calls in a Java field, an initializer block, an anonymous class or a local class belong to the module.
- Calls in a Kotlin `init` block, getter or local function also belong to the module.
- An explicit Java method type argument stays in the callee (`x.<T>f`). The callee is one
  written range.
- A Kotlin annotation with arguments is a written constructor invocation, so it is a call.
- Implicit Kotlin operator calls are not listed.

## Tests

`tests/test_cli_jvm_written_calls.py` publishes a verification store with and without the code
index: the Base store is the same, and only the code store holds calls. The unit tests of both
collectors check the callee and the caller.

## Amendment: publish each named Java definition

**Status.** Accepted (#3098).

The Java collector published only top-level classes and their methods. On jsoup `5e3c2843` this is
1,539 of 2,518 written definitions, and `Connection` was not found. The parser already saw the other
types. No recorded reason excluded them.

- The Java collector reports each named type inside named types at any depth, its methods and its
  constructors. An element of an annotation type is a method. Each overload is one definition.
- A constructor has the method kind `constructor`, as in Python and TypeScript.
- Each member names its enclosing type (`parent` and `lexical_parent_id`). A call resolver reads both.
- An interface and an annotation type have the class kind `protocol`, as a TypeScript interface and
  a Rust trait. A record has the kind `class`. Both kinds exist in FACTS. Its contract
  now declares them and the method kind `constructor`.
- A call in a constructor names the constructor.
- Local and anonymous types, and the methods of an enum constant body, keep their coverage gap.
  No other file can name them.
- With a missing closing brace, later members of the outer type can go to the nested type. The gap
  is at the missing token. It shows in `coverage.collection_gaps`, not on the row of the member.
- Two gaps at one place no longer refuse the scan. A symbol gap and a parser gap are both kept. An
  equal gap is kept once.
- Fields, enum constants and the generated members of a record or an enum are not published.

No rule for Java reads a symbol: Admission accepts only file limits and direct module bans. A new
definition changes no verdict. `tests/test_cli_java_definitions.py` holds the counter-examples.

## Amendment: publish each named Kotlin definition

**Status.** Accepted (#3098). It applies the Java amendment to the Kotlin forms.

| Written form | Published as |
|---|---|
| class, annotation class, object, companion object | class, kind `class` |
| interface, functional interface | class, kind `protocol` |
| enum class | class, kind `enum` |
| function or extension function at the top level | function |
| function or extension function in a type | method |
| secondary constructor | method, method kind `constructor` |

- An unnamed companion and a secondary constructor have no written name. Their name is the keyword,
  `companion` or `constructor`.
- Properties, enum entries, type aliases and primary constructors are not published. The first three
  keep their coverage gap. A primary constructor is part of the header of its class.
- Local and anonymous code keeps its gap, also in an initializer or an argument of the header.
- A definition without an owner is published only when it stands directly in the file. The grammar can
  read a type as an expression; its members are gaps then. An identifier after a parser error is no name.
- After a parser error the grammar can lose the header of a class. The members then stand directly in the
  file and are published without their owner. In `kotlin-compiler-embeddable` 2.5.0 this is 613 of 39,439
  published definitions, in 227 files with a syntax error. Before this change the number was the same.
- Some valid Kotlin files give a parser error over most of a class. Its definitions there are not published.
  kotlinpoet `794a139e` has five such files. They hold 240 of the 1,009 definitions that the parser
  of the Kotlin compiler finds.

No rule for Kotlin reads a symbol or an import: Admission accepts only file limits.
`tests/test_cli_kotlin_definitions.py` holds the checks.

## Amendment: java-analyzer names the target of a Java call

**Status.** Accepted (#3213). The owner approved the dependency, its fork and both license exceptions
on 26 December 2026. It replaces two amendments of 25 December 2026 that linked a call by its
written names, and the resolver that they described.

**Reason.** The code index could answer "who calls this method" for few Java calls. ArchKeel had its
own resolver for that: scopes, imports, supertypes and access rules in about 1,300 lines. It left
each call open that needs the type of an expression. An existing tool answers these calls.

**Decision.** The Java collector embeds [java-analyzer](https://github.com/l0ng-ai/java-analyzer)
(MIT) through the fork `rapiddweller/java-analyzer` at one exact revision.

- The library decides each target. ArchKeel joins a call to its target by exact source places: the
  end of the written callee and the start of the declared name. It has no fallback and no own rule.
- A link has the binding `Analyzer` with the revision and the JDK version. It is for navigation
  only. No rule reads it, and the call record stays unresolved.
- The library runs in a worker process of the core, as rust-analyzer does
  ([AD-4412](ad-4412-rust-analyzer-navigation-without-a-build.md)). Its failure, its time limit and
  its memory limit end only the call links. The coverage names the cause.
- It gets only the sources that the scan selected. Main code sees no test code. It reads no build
  file, no library archive and no user cache, and it starts no JVM.
- A JDK gives the types of library calls. `JAVA_HOME` selects it, else the newest JDK of the known
  folders. The version, the image path and its size are part of the code key, so the index of
  another JDK is never used.
- A class without a written constructor stands for its implicit one: `new X()` links to `X`.
- An image with a class that the library cannot read, for example of a newer JDK, counts as no JDK.
- Without a JDK, a call of a method with other methods of the same name in its class is a
  candidate. The reason of the call says so, and the coverage says what to do.

**Search before you build.** Five Java tools were compared in #3213. This one gave the most correct
caller pairs without a JVM at scan time.

**Limits.**

- A target that is a record accessor, or a member of an enum constant, a local or an anonymous
  class has no published definition. The call stays open with that reason.
- Each Maven or Gradle module is a scan part. Admission accepts a link only inside one part, so a call
  into another part stays open. In gson, that is 630 of 12,538 calls that javac resolves.
- A part can hold two source roots that declare the same type name. A link can then name the wrong one.
- Generated members, for example of Lombok, are not in the sources.
- `NavigationBinding::WrittenName` and `Receiver` have no producer now. Their removal changes the
  FACTS schema and Studio, so it is a separate change.

## Amendment: record the end of each callable

**Status.** Accepted. Owner order of 25 December 2026, 15:05: record where a method ends, in the
existing field.

**Reason.** `change_impact` compares the changed lines with the lines of each definition. A Java or
Kotlin definition held only the line of its name. So an edit inside a method named no method, and the
answer was "file modified".

**Decision.** The Java and Kotlin collectors report the offset after each method, constructor and
top-level function. The inventory writes its line into the existing field `body_end_line`, as the
TypeScript and Rust collectors do. A callable on one line keeps the field empty.

- The store format does not change. The value of the field in the Base store and in the code store
  changes. No rule reads the field, so no verdict changes.
- A line inside a local or anonymous type belongs to the method around it.
- `compare_graphs` compares a digest of the lines of each definition. For Java and Kotlin it now
  covers the whole body, not only the line of the name.
- Limit: a definition starts at the line of its name. An edit of an annotation, a modifier or a
  return type on a line before the name stays `changes_outside_recorded_definitions`.
- Limit: without its closing brace, a method can also cover the next method. Then an edit in the
  second method names the first. The file has a parser gap.
- Limit: a field, a property and an initializer block have no definition of their own.

**Checks.** `tests/test_cli_jvm_written_calls.py`: an edit inside a body names its method, and for
Java also its caller. The unit tests of both collectors compare the source text up to each end.
