# AD-3015 Publish written calls of Java and Kotlin

**Status.** Proposal for owner review. The owner approved the contract rights for this change.
Extends [AD-4453](ad-4453-return-typed-syntax-replies.md).

## Reason

The Java and Kotlin parsers already see each written call. The inventory dropped it.
`code_search` with `scope="calls"` found no site in these languages.
This is evidence acquisition ([AD-4406](ad-4406-measure-deeply-govern-structurally-prove-selectively.md)).

## Decision

- Each parser supplies the written callee, the call site and the published caller.
  The parser owns the scope rules of its grammar.
- The shared inventory builds each call record once. A new syntax profile adds no record code.
- A call is unresolved and has no target. It changes no rule verdict.
- A call names a published function or method. Any other call belongs to its module.
- The Kotlin collector removes a prefix operator from the callee (#3015).
- The calls stream is always present, also without an Explorer request. The Rust and Python
  collectors do the same.

Rejected: the inventory derives the caller from source extents. Each parser would have to
report each unpublished scope too.

## Cost

Measured on one loaded machine, best of 3 runs.

| Project | Call rows | Store scan before | Store scan after |
|---|---:|---:|---:|
| jsoup | 36 475 | 1.3 s | 2.3 s |
| kotlinpoet | 14 967 | 0.4 s | 0.8 s |

A scan without a store also carries the calls. Its reply grows from 20 MB to 39 MB on jsoup
and from 2 MB to 12 MB on kotlinpoet. The Dart collector avoids this cost with an Explorer
switch (AD-2883). The owner can ask for the same switch here.

## Limits

- Java method references and enum constants with arguments are not calls.
- A Java constructor is not a published symbol. Its calls belong to the module.
- A Kotlin annotation with arguments is a written constructor invocation, so it is a call.
- Implicit Kotlin operator calls are not listed.

## Tests

`tests/test_cli_jvm_written_calls.py` and the unit tests of both collectors.
