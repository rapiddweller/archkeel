# AD-3977 Check active constant types by default

The absence of an authored rule held even a measured mismatch at UNKNOWN (#2617).
Use the existing default rule path for `S8-CONFORMITY`. It requests symbols and uses
the same Eval comparison, evidence, proof and findings as `signature_conformity`.
An authored rule replaces the default. The contract document does not change.
This supersedes the rule selection limit of AD-3527 and AD-3636 for active constants.
Hygiene gaps alone cannot report a FAIL. A second comparison can disagree with Eval.

Python records the scalar value in `constant` and its measured type in `literal_type`.
Only the linked collector supplies `literal_type`, as for inferred local types.
Model preserves this provenance. Eval compares the supplied type without reading the value.
Use the written annotation when present. Do not infer a type from a call, alias,
unmapped annotation or missing binding. Rust and TypeScript use written annotations.
The comparison checks the published type. It does not check assignment compatibility.
Planned items retain their holds.

`constants_without_a_rule` and `test_cli_native_python_constants.py` check agreement,
drift, wrong kind, missing binding, `Any`, computed values and explicit rule selection.
