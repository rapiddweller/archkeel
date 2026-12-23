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
- Only the code index holds the calls. The calls stream exists only when `code_index` is set. The pass that builds it already sets `code_index` in the
  resolver settings of Python and Rust. Java and Kotlin now take the same value.
  A check and the Discovery Base have no call consumer and do not pay
  ([AD-4454](ad-4454-budget-evidence-collection-by-consumer-and-cost.md), B).
- `code_search` with `scope="calls"` always waits for the code index (PR #3017).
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
- A Java constructor is not a published symbol. Its calls belong to the module.
- Calls in a Kotlin secondary constructor, `init` block, getter or local function also belong
  to the module.
- An explicit Java method type argument stays in the callee (`x.<T>f`). The callee is one
  written range.
- A Kotlin annotation with arguments is a written constructor invocation, so it is a call.
- Implicit Kotlin operator calls are not listed.

## Tests

`tests/test_cli_jvm_written_calls.py` publishes a verification store with and without the code
index: the Base store is the same, and only the code store holds calls. The unit tests of both
collectors check the callee and the caller.
