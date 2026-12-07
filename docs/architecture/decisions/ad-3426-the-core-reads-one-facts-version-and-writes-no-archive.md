# AD-3426: The core reads one Facts version and writes no archive

**Status.** Proposed by the Data owner. The owner decided the rule: remove obsolete archive writers and readers where no
supported requirement remains; keep PUBLISHED historical schema files as references.

**Problem.** The Store read Facts 11 to 16 and wrote archives 12, 14 and 16 (`save_reply`). Each native collector wrote a
13.0.0 reply, and the Rust collector wrote 15.0.0 only when it had signature types. Nothing in production saved or read an
archive. Tests called `save_reply` and kept Facts 13 alive. The version branches (`has_callable_evidence`,
`has_rust_signature_types`, `is_saved`) were extra paths to test and to keep correct.

**Decision.**
1. The core reads ONE reply version: `15.0.0`. `ProtocolVersion` has one value. A reply of any other version is refused
   at decode (`unknown variant`).
2. Each native collector (Python, Dart, TypeScript, Rust) writes `15.0.0` for every request version
   (`Version::compressed`). The facts types did not change: Facts 15 already holds the 13 shapes as optional fields, so a
   reply without signature types is valid Facts 15.
3. The archive code is removed: `archkeel_store::save_reply`, `SavedReply`, `SavedFacts`, the saved-reply schema
   generator, the versions 12, 14 and 16, and the saved-only branch of `ingest_reply`. A decoded reply stays an
   unlinked observation and carries no written-site inventory or scope premise: only a collector in this process states
   them (`ingest_typed`).
4. Published schema FILES stay unchanged as historical references: `archkeel-facts-11`, `-13` and `-15`. The
   `ProtocolVersion` enum is not part of any schema file.
5. External collectors are not a supported release feature (`docs/known-limits.md`: a `collector_argv` is refused;
   `docs/reference.md`: an external collector gives at most UNKNOWN; `native/collect/src/config.rs`). The reply wire
   between the core and its own collectors is internal and may move.
6. Request versions stay as the own collectors send them today: 8 (default), 9 (test sources excluded) and 10 (Python).
   Request 3.0.0 has no writer in production. It is removed in a separate change with its own protocol statement,
   because `archkeel-request.schema.json` is generated from the list.

**What stays.** The 15.0.0 reply, its schema, the request schema, the in-process trust (`ingest_typed`), and the refusal of
an older reply.

**Check.** `a_reply_with_an_older_protocol_version_is_refused`, `a_reply_of_an_older_protocol_is_refused`,
`a_decoded_reply_is_unlinked_and_cannot_carry_written_sites`, and the real replies of the four collectors through the
Store.
