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

## Amendment: link a Java call by its written names

**Status.** Proposal (#3098). The owner chose this order on 2026-12-25: first the written forms that
need no new binding, no type inference, and several overloads stay open.

The code index kept each Java call open. A user could not ask "who calls this method". This step
links a call only when its written names select one declaration (JLS 6.5.5, 15.9, 15.12.1).
The call record stays unresolved and changes no verdict. The link is a navigation candidate.

- `m(...)` links to the nearest type around the call that has a member `m`. `this.m(...)` links
  to the type around the call. `this(...)` links to a constructor of that type.
  The binding is `Receiver` with that type.
- A type with supertypes links only if each supertype is a project type that the written names
  decide: a type around it, a type of the same file, a single-type import, or the same package.
  The methods of all these supertypes are candidates too. A link needs one fitting declaration,
  and the own type must declare it. A method that only a supertype declares stays open, because
  `Receiver` cannot name that supertype.
- `T.m(...)` and `new T(...)` link when a single-type import names `T`. The binding is `Import`
  with that import. A type of the same file or the same package stays open: no existing binding
  states it. `Module` does not fit, because the target is a member, not a module declaration.
- A call stays open, with its reason, when any of these is true:
  - a supertype is outside the scan, or the type is an enum or an annotation type;
  - the name is a method of `Object`;
  - several declarations take the written argument count, or a parameter count is unknown;
  - a variable, parameter, type parameter, local type or single static import in the file has
    the name `T`, or an inherited member type or field can hide it;
  - `T.m(...)` is in a file with a static import on demand: it can bring a field `T`;
  - the type is a record: its canonical constructor and its component accessors are not written,
    so a call with the name of a component stays open;
  - the file of the call, of the target type or of a supertype has incomplete names: an escape,
    a CR alone or parser recovery can hide a declaration (AD-4461);
  - the call is in an anonymous class, a local class, a field or an initializer.
- Limit: an annotation processor can add a member that no source shows. Lombok
  `@AllArgsConstructor` adds a constructor, so `new T(a, b)` can link to a written constructor
  with the same count that javac does not select. No rule reads these links. This limit is
  reasoned from the documented behaviour of Lombok; no test or scan runs it.
- The links of a part are built after all its files are read, in one module of the inventory.
  A link never crosses parts.

**Acceptance.** javac resolves each call of the production sources; every link must name the
declaration that javac names.

| Project | Linked production sites | Right pairs | Wrong | Not judged |
|---|---|---|---|---|
| jsoup `5e3c284`, with the exact escape rule of AD-4461 | 699 | 590 | 0 | 0 |
| jsoup `5e3c284`, before that rule | 280 | 245 | 0 | 0 |
| `rd-lib-common` `9aa5de8` | 1,081 | 966 | 0 | 0 |

These counts are from before the record, static import and incomplete-file rules. They can only
fall. Cost against main, 3 alternating rounds: the code index takes 1.219 -> 1.264 s on jsoup
and 1.123 -> 1.197 s on `rd-lib-common`. The code store grows by 3.1 MB and 3.9 MB. The Base store
does not change. A name that can hide a type is read from its declaring node: a parent lookup
in the grammar searches from the root and cost 0.3 s on jsoup.

## Amendment: name the written place with `WrittenName`

**Status.** The owner approved the value `WrittenName` on 2026-12-25, 15:05: one new value for a
navigation link in the facts, with its entry for the component that states it and for the readers
that show it. It is navigation only. Model and Eval do not read it, and no existing entry gets wider.
Java uses it now. Kotlin and Dart can use the same value later.

`NavigationBinding::WrittenName { evidence }` names the written place that decides a link. The
report adds that place to the evidence of the link. `call_paths` shows it as `written_place`.

- `x.m(...)` links through the written class type of `x`. The collector finds the declaration of
  `x` by the scope rules of the grammar (JLS 6.3, 6.4.1): a local or a parameter whose scope holds
  the call, else a field of the type around the call. The variable of an enhanced `for` is in scope
  in the body only; a call on its name in the iterated expression stays open. The written path `A.B` resolves `A` as a
  simple name and `B` as a member type that `A` declares. The evidence is the written type.
- `T.m(...)` and `new T(...)` link when `T` is a type of the same file or the same package. The
  evidence is the written `T`.
- A type that a name selects without an import counts only from the same scan root as the file
  that names it. A test set and each module can be compiled apart, so a type of the same package
  in another root does not decide the name. The call stays open, and nothing falls through to an
  outer type or a static import. This holds for `x.m()`, `T.m()`, `new T()` and the supertypes of
  an inherited `m()`. A file's root is the longest scan root that holds it, so a nested root is
  another root. Inside one root, main and test code never share a package: a test directory or a
  module directory below the root is part of the module name, and a root inside a test directory
  holds only test code.
- Accepted loss (decided by the lead on 2026-12-25 by the owner's step-back rule, which counts
  the correct links of a project in total): a test class that extends a main class of its package without
  an import has an undecided supertype, so each call in it stays open. Against main `c9d8b94510`,
  1 test site in jsoup and 197 in `rd-lib-common` that main linked stay open (M); javac did not
  check the test calls. In total the step links more: main code 1,170 against 677 sites in jsoup and
  2,035 against 1,431 in `rd-lib-common`, all right against javac, and more test sites too.
- `m(...)` links to a method that a project supertype passes on by its written modifiers
  (JLS 8.4.8, 9.4.1). A private method and a static method of an interface pass on nothing. A
  package-private method of another package is not inherited. A package-private method of the
  package of the type passes only if the type and all its supertypes are in one package; else the
  call stays open, because a missing proof is never "not inherited". The evidence is the written supertype of the type around the call that leads to the method.
- `m(...)` links through one single static import of `m` when no type around the call has a member
  `m` (JLS 15.12.1). The target must be static. The evidence is the import.
- A call stays open, with its reason, when any of these is true:
  - `x` is declared by `var`, as an array, a primitive, an untyped lambda parameter, a pattern,
    a record component or an enum constant;
  - `x` is not a local, a parameter or a field of the type around the call: it can be a type or an
    inherited field;
  - the written type is a type variable, a qualified name with a package, or a member type that
    the outer type does not declare;
  - two single static imports name `m`, also when a comment hides the owner of one, or only a
    static import on demand can bring `m`;
  - a name without an import selects a type of the same package in another scan root. So a call
    from a test to a main type of its package without an import stays open too, a known loss;
  - the modifiers of a supertype method are unknown, or a package-private method of the package of
    the type can pass through another package;
  - a call writes type arguments, `new A.B()` or an anonymous class: "this form of call is not read".
- The link states the declared target, not the runtime target. An override in a subtype is not a
  second link.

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
