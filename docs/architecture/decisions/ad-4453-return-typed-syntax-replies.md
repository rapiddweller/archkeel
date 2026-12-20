# AD-4453 Return typed replies from the Java and Kotlin collectors

For #2943 the owner approved only the accesses that the two collectors and
the shared inventory need for this transfer. This decision supersedes the
division of work in [AD-4452](ad-4452-link-syntax-inventories.md). It
retains the evidence limits and input checks of that decision.

## Decision

Runner used to interpret the syntax of two grammars and construct their
FACTS records. Each collector now converts its own parser output to
declaration spans and gaps. Both collectors use the same file selection,
source anchors, identities, member inventories and reply format. Keep
that work in one component, `native-syntax-inventory`, in the collectors
layer. It has no dependency on either grammar.

1. Runner lists Git candidates. It calls only the selected collector's
   `typed_reply` with its typed request, candidate paths and exclusions.
2. Java and Kotlin each pass the request to their own inventory operation
   with a parser for one source file. Each transports only its request,
   `Reply` and `CollectorFailure` from FACTS. The parser supplies `Class`,
   `Method` and `Gap` spans. Only Kotlin also supplies `Function`.
3. The inventory selects files under the requested roots. Source supplies
   the bytes, digests and line counts. The inventory maps spans to FACTS
   and uses Wire to assemble the symbol and gap sections. Build support
   supplies provenance. The only new use of `serde_json` is `to_value`
   for the dirty state of the input.
4. Runner checks the reply profile, supplies stream coverage, runs
   Admission and verifies the live inputs before publication.

The parser APIs from [AD-4450](ad-4450-collect-kotlin-syntax.md) and
[AD-4451](ad-4451-collect-java-syntax.md) remain available. Runner loses
access to those operations and parser types, the syntax record builders,
the Source tree reader, build support and production Wire assembly.
The Rust oracle still uses Wire as a development dependency.

## Verify the boundary

The [inventory tests](../../../src/engine/collection/syntax-inventory/src/lib.rs)
check exclusions and ambiguous module paths. The
[Studio test](../../../tests/test_explorer_jvm_symbols.py) follows each
method to its source and rejects a stale link. A file limit can pass while
runtime obligations remain unknown. The change grants no JVM process,
project build, name resolution or replay capability.
