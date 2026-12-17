# AD-4431: Require explicit candidate completeness

Status: Approved by the architect, 2026-12-17.

One delivered name and a count of one do not prove that the producer sent all candidates.
Model requires `candidates_truncated: false` as well as a resolved status, one name,
a count of one and one target entity. A missing flag leaves that candidate partial.
Do not fill in missing flags when reading stored facts.

A class can prove that a base is absent only if all its base edges resolve.
Use the edge result, not the producer status alone. This includes other relationship
kinds and nested classes. Eval still decides whether the rule needs that proof.

Python writes `false` for a base because classification supplies one target
and the writer sends that target in full. An unproved base does not qualify.
This describes the delivered list, not all possible runtime behavior.

`model/tests/unit/symbol_sites_tests.rs` checks missing and explicit flags, counts,
nested classes and all three base kinds. The Python collector's
`tests/unit/survey/declared/kind_tests.rs` checks the flag on emitted bases.
