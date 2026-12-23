# AD-4465 Publish written calls of Java and Kotlin

**Status.** Proposal for owner review. The owner approved the contract rights for this change.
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
- The calls stream exists only when the request asks for Explorer evidence. A check has no call
  consumer and does not pay ([AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md)).
  This is the switch of the Dart collector (AD-2883).

Rejected: the inventory derives the caller from source extents. Each parser would have to
report each unpublished scope too.

## Cost

[AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md), section B.

- **Consumer.** MCP `code_search` with `scope="calls"`.
- **Stage.** The request with Explorer evidence. This includes the Discovery Base.
- **Cost.** The ArchKeel repository has no Java or Kotlin source, so its cost does not change.
  The table gives two public projects, median of 3 runs, baseline `e6981a7f1`.

| Measure | jsoup before | jsoup after | kotlinpoet before | kotlinpoet after |
|---|---:|---:|---:|---:|
| Call rows | 0 | 36 475 | 0 | 14 967 |
| Discovery Base time | 0.58 s | 1.07 s | 0.18 s | 0.37 s |
| Discovery Base peak RSS | 410 MiB | 920 MiB | 65 MiB | 298 MiB |
| Discovery Base store | 26.9 MB | 61.9 MB | 4.5 MB | 20.1 MB |
| Base with code index, time | 1.11 s | 2.07 s | 0.33 s | 0.69 s |
| Base with code index, store | 54.8 MB | 127.1 MB | 7.1 MB | 39.2 MB |

A request without Explorer evidence has no call consumer. Its reply has the same byte size as
before this change. Its time and peak RSS are equal within noise.

The Base holds the calls because the Dart switch covers the Base. The owner can move the calls
to the code index stage.

## Limits

- Java method references and enum constants with arguments are not calls.
- A Java constructor is not a published symbol. Its calls belong to the module.
- A Kotlin annotation with arguments is a written constructor invocation, so it is a call.
- Implicit Kotlin operator calls are not listed.

## Tests

`tests/test_cli_jvm_written_calls.py` and the unit tests of both collectors.
