# UML model target

The [contract grammar](../../src/engine/contract/src/grammar/rules.rs) reads
`declarations.uml`. A Target snapshot shows declared intent. During verification,
[Eval](../../src/engine/eval/src/lib.rs) compares target declarations with observed
facts. Drawing or editing a diagram alone proves no conformance.

## Conformance

The original [UNKNOWN-only decision](decisions/ad-470-the-uml-target-is-an-unknown-row-of-the-core.md)
predates [module and import comparison](decisions/ad-494-the-core-compares-the-module-and-import-part-of-a-uml-target.md)
and [symbol comparison](decisions/ad-512-the-core-compares-the-symbol-part-of-a-uml-target-when-the-run-needs-it.md).
The [decision code](../../src/engine/eval/src/uml.rs) keeps differences and reasons
for uncertainty. A proven difference gives FAIL. With no difference, an undecided
comparison, outstanding hold or empty comparison gives UNKNOWN. A completed comparison
without differences or holds gives PASS for that row.

[TypeScript examples](../../tests/test_cli_core_uml_compare.py) exercise a matching
target, a missing import and an undecidable component scope. A matching UML row
does not authorize an import. Check the separate dependency rules.

## Capabilities and compatibility

Use the [rule catalog](../rules.md) for rule availability and [Studio architecture](../../src/studio/architecture.md)
for presentation. The [earlier comparison guide](https://github.com/rapiddweller/archkeel/blob/dba51a83705c1f626f68813c08b229171c844c06/docs/architecture/uml-model-target.md)
describes the 4.0.1 implementation.
