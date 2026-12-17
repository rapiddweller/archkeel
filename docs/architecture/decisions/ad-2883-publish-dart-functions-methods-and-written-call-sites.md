# AD-2883: Publish Dart functions, methods and written call sites

**Status.** Owner decision, 17 December 2026. **Owner:** Alexander Kell.
Implements the first part of the Dart row of
[AD-4407](ad-4407-evaluate-resolvers-for-code-navigation.md). Builds on
[AD-4430](ad-4430-parse-dart-with-the-published-grammar-crate.md).

## Owner decision

The architect approved on 17 December 2026 that the Dart collector publishes call sites and
function and method declarations from the parse tree, without resolution. This extends the
architect-owned component `native-dart` with these fact kinds.

## Problem

AD-4407 selects the Dart analysis server as the navigation producer. Admission accepts a source
call candidate only when its `call_id` names a `calls` record and its `declaration_id` names a
class, function or method symbol of the same reply. The Dart reply had neither, so no producer
could attach an answer.

## Decision

1. The survey publishes each top-level function (also `external`) as a `Function` symbol, and each
   method of a published class, enum or mixin as a `Method` symbol (instance or static), with the
   class as its parent. Getters, setters, operators and constructors are not methods here.
   `source_member_binding_static` is false: Dart dispatches an instance call at run time.
2. The method inventory of a class lists the published method ids. It stays `partial`.
3. The survey publishes each written call as one `calls` record: a call (`g()`, `a.b()`, `a?.b()`,
   `g<int>()`), a cascade call (`..d().e()`) and an instance creation (`A.new()`, `A<int>.n()`,
   `new A<int>.n()`, `const A()`). Each call in a cascade cites its own selector.
   A named creation cites the constructor selector, not the generic type. The
   record is `unresolved`, has no target and says `no Dart call resolver ran`. The evidence is the
   called name. A call inside a published function or method names it as `source_definition_id`
   and `source_scope`. Any other call belongs to its module.
4. The `calls` section is only in a reply with source navigation (`explorer`: Studio, MCP and
   Discovery). A verification reply has the sections of AD-4430: no rule reads a Dart call, and
   the call records are about ten times the rest of a large reply.
5. `source_calls` stays `unsupported` for Dart until the analysis server bridge supplies targets.

## Measured

On the 366 Dart packages of AD-4430, before the review fixes for cascades and constructors:

- 30,707 functions, 137,915 methods and 1,585,387 written calls. 78 % of the calls name their
  function or method.
- No record of AD-4430 is lost or changed, except the method ids in the partial method
  inventories. No gap is added or lost.

Cost on the Flutter framework package (the collector only, release build):

| Reply | Size | Time |
| --- | ---: | ---: |
| AD-4430 | 42 MB | 4.7 s |
| Verification (no call sites) | 68 MB | 4.8 s |
| Source navigation (call sites) | 476 MB | 10.5 s |

## Counter-examples

- **New facts can create obligations.** Rule support for Dart is decided per rule kind
  (`capability.rs`), not by the sections of a reply. The Dart CLI families (110 tests) and the
  frames of `fixtures/G-dart`, `I-flutter-shop` and `J-compass` have the same status, rules,
  violations, held scopes, windows and gaps as on `main`.
- **A call record can claim a target.** Each record is `unresolved` with an empty target list.
  A test checks it.
- **A shared name can bind the wrong caller.** A call needs an enclosing scope and one matching
  declaration in its own file. Module `shop.a.b` is not function `b` in `shop.a`.
- **Chained calls can copy a large receiver many times.** Each expression keeps at most 400 UTF-8
  bytes of valid source. A leading `…` marks an omitted prefix. The file and the byte range of
  the called name identify the call, independently of this display text.

## Limits

- A call in a getter, setter, operator, constructor, extension or field initializer belongs to
  its module.
- A call in a source with a syntax error, or without a proven library, is not published.
- The analysis server bridge, its limitations (for example a missing
  `.dart_tool/package_config.json`) and the `Analyzer` binding follow in a separate change.
