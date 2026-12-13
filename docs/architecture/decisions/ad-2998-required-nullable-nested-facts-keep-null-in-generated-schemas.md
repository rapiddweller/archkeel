# AD-2998 Required nullable nested facts keep null in generated schemas

**Status.** Proposed. Fixes #29.

**Reason.** The collector writes a null default and annotation for some parameters.
Schemars removes null from an `Option<T>` schema when the field has `#[schemars(required)]`.
The generated Frame 2 schema then refuses valid source facts. The facts 11 schema has the same error.

**Decision.** Use the existing `Nullable<T>` schema type on each required nullable nested fact.
Keep the Rust field as `Option<T>` and keep the key required.
Regenerate the Frame 2 and facts 11 schemas from their types.
Do not change the Shell validator or the collector wire.

**Rejected.** Do not allow null for every string. That would accept invalid non-null fields.
Do not change the Shell validator. It must refuse records that break the published schema.

**Limit.** The release scan does not publish source symbol sections in the Frame.
The test checks real collector symbols against the generated Frame definition and checks a real Frame through Shell.
It cannot replay a source symbol record through the release Frame.

**Checks.** `native/core/src/frame_schema_tests.rs` checks required nullable parameter fields.
`tests/test_cli_frame_nullable.py` checks real nullable values and rejects invalid types and missing keys.
