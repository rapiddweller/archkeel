# AD-3081 Refuse script namespace effects that no collector writes

**Status.** Accepted. Owner decision, 24 December 2026.

**Problem.** Admission bound a runtime-effect source resolution gap to a
`script_namespace_effect` record. It checked the suffix of the file
(`.js`, `.ts`, `.tsx`), the IDs `TS_RUNTIME_EFFECT` and `UNKNOWN_RUNTIME_EFFECT`
(AD-4059) and the feature `script-globals-v1` (AD-688). The deleted Python
TypeScript collector wrote these records (#1125, #1131). No current collector,
sidecar or driver writes them. The check, its suffix list and its feature
condition had no input.

**Decision.**

1. Delete the binding of a runtime-effect source resolution gap to its effect
   record. Admission refuses such a gap: "source resolution gap has no bound
   resolution dimension".
2. Refuse a `script_namespace_effect` record. A reply that holds one is never
   admitted, so it cannot give a PASS.
3. A later commit deletes the kind from the wire vocabulary, the facts schema
   and the core frame schema. A decoded reply then fails on the unknown kind.

**Kept.** The dimension `runtime_effects` stays. A `collection_gap` of this
dimension still binds as a pair site, and Model reads it. The feature
`script-globals-v1` stays: Model reads it for the symbol of an import. The
frozen reply `tests/golden/typescript/synthetic-gaps.json.gz` stays unchanged
(AD-343). A test shows that it is refused.

**Rejected.** Move the suffix list to facts (the first form of #3081). It kept
a check that no input reaches.

**Limit.** A new producer of script effects needs a new decision and a new
check.

**Checks.** `admission/tests/unit/construct_consistency_tests.rs`:
`a_script_namespace_effect_record_is_refused`, and
`every_frozen_construct_and_signal_has_consistent_identity` refuses exactly the
frozen `synthetic-gaps` reply, for this kind.
