# AD-3415: Run the indirect call analysis as `cargo check --release` and let the receipt state its contents

## Decision

1. The driver reads each workspace unit that Cargo compiles with `--emit=link` or `--emit=metadata`.
2. The indirect call pass runs `cargo check --release`, not `cargo build --release`.
   It keeps the release profile, because `cfg(debug_assertions)` must stay off.
3. Receipts and the cache index name their operation (`CheckRelease`).
   An index of another operation does not parse, so its receipts are never current.
4. Text and types say "compiler analysis". They do not say "release build".
   Examples: `AnalysisReceipts`, `AnalysisRun`, `CompilerReceipts.analysis`, the work directory `indirect-analysis`.
5. Each unit states in its `indirect_inventory` row whether it wrote the written inventory (`"written":true|false`).
   The analysis pass writes the statement. A unit with no binding has no `door_bindings` row, so the rows alone
   cannot show coverage.
6. The cache index records `written` for the set. The seal derives it from the units: all units must agree.
   A set that is written for one unit and not for another is partial. It is never sealed and never reused.
   The reader (`analysis_written`) also refuses a unit without the statement.
   The old index fields `profile` and `keep_written` are gone. `keep_written` stays only as a local variable of
   `build_receipt`: the written setting that the analysis run actually uses. On a reuse it is the setting of the
   receipts; otherwise it is the request (`wants_written`).
   Receipts that are written for every unit also serve a request for fewer facts.
   Discovery (written facts requested) and Verification (not requested) then share one analysis.
   Receipts without the written facts do not serve Discovery. The analysis runs again and then serves both.
7. The frame field `external_sites` is removed (`IndirectCalls`, `IndirectReport`, schema
   `archkeel-core-frame-2`, in place: the protocol is not published). No compatibility field stays in the live
   model. Facts 11 and old archives still read (test). The owner approved this item (D4: bounded; the historical Facts and archive readers stay).

## Reason

- `check` is much faster. ArchKeel workspace, default configuration, one run each: cold `check` 27 s against
  `build` 162 s; warm 3 s against 0 s.
- Measured cases (no more):
  1. ArchKeel workspace, default configuration, 27 units. Header fields, row kinds and counts, `indirect_call` rows
     and string tables are equal after the hash ids are normalized. Only 3 `indirect_call` rows differ, in
     `archkeel_rust_collector`: span file `syn-3.0.9/src/punctuated.rs`, a registry crate that only `build` inlines.
     Such a row is not a workspace site, so no rule reads it.
  2. Toy workspace with one member and one external library (`the_controls_of_the_compiler_analysis`): a written
     closure, a named function, an erased callback, internal dynamic dispatch of the library and a callback
     handover to the library. The same sites under `check` and `build`.
  3. Toy workspace with two members (`check_and_build_give_the_same_sites_across_a_member_boundary`): a
     member body with a dynamic call and a pointer call, inlined into the other member; an erased handover;
     a generic function; unused generic code with a pointer call and a `dyn` call. Sites, owners and kinds
     are equal. Completeness differs in one direction: under `build` the two inlined sites of member `b` are
     seen from two bodies and have no single witness, so `build` is incomplete and `check` is complete.
- Not measured: other configurations or feature sets, other workspaces, `cfg(debug_assertions)`-dependent code
  beyond the existing check against the check matrix, generic code that is instantiated in another member.
- The index equality used the request of the consumer as a property of the evidence.
  Discovery and Verification wrote `keep_written` true and false into the same index.
  Each run found the other's index unequal and rebuilt everything.

## Not changed

- The check matrix, the written facts, receipt hashes, header identity, source digests and the unit match.
- A cache miss still runs `cargo clean --release` and removes `raw`. A half-written `raw` is never sealed or accepted.
- The work directory key still contains the canonical scan root and the manifest path.

## Verification

Real-compiler tests (`make rustc-facts-e2e`):
`the_controls_of_the_compiler_analysis`, `production_receipts_are_reused_only_when_their_inputs_match`
(wrong operation, false `written` claim, old index shape),
`failed_production_builds_do_not_publish_complete_receipts`, `cache_sequence_*`.

## Frame and archive rules (owner approved the removal of `external_sites`)

Facts, checked in git:

- The published main build (`origin/main`, tag `main-build`) has `schema/archkeel-core-frame-1.schema.json` only.
  `archkeel-core-frame-2.schema.json` exists only on `release/5.0` (added and frame 1 removed by `919ff0576`).
  So Frame 2 is not published, and an edit of its shape is an edit of an unreleased format.
- Facts: `main` has the schemas of Facts 11 and the request. `release/5.0` adds Facts 13.
  AD-345 item 6: a published Facts schema never changes. `indirect_calls` is in neither schema file, so the rule
  does not cover the field.
- AD-3028: Facts 11 and 12 stay readable. Archives use their own envelope version (14) and have no schema file.
  A saved archive that holds `external_sites` must still read; a new archive without the field is not read by an
  earlier core that requires it.
- Data PR #2476 (`data/publisher-type-links`) also edits `schema/archkeel-core-frame-2.schema.json` (9 hunks, none
  near `IndirectReport` or `IndirectCalls`) and moves Facts 13 to 15 and the archive 14 to 16
  (`archkeel-facts-15.schema.json`, `envelope.rs`, `schema.rs`, `store`). Files that both PRs edit:
  `architecture-contract.json`, `rustc_facts_preparation.rs`, `rust/src/builder/written.rs`,
  `rust/src/collect.rs`, `rust/src/collect_reach_tests.rs`, `rust/src/type_reach_facts.rs` (renames) and the
  frame schema file (regenerated by `cargo test -p archkeel-core -- --ignored write_the_frame_schema`).

Done after the owner approval (#2476 and #2490 are merged):

1. Merge #2476 first. It fixes the protocol versions: Facts 15, archive 16, Facts 11 still read.
2. Rebase this PR on it. The conflicts are the renames. Regenerate the frame schema.
3. Then remove `external_sites` from `IndirectCalls`, `IndirectReport` and the frame schema in place under
   `archkeel-core-frame-2` (the unreleased protocol), with no compatibility field in the live model, as a separate
   authorized commit. Keep the read of Facts 11 and of old archives. A new test shows that an inventory with the
   old field still reads.
4. Final versions after both PRs: frame `archkeel-core-frame-2`, Facts 15 (11 readable), archive 16 (earlier
   archives readable).

| Option | Cost |
|---|---|
| (a) Keep the field, optional and unmeasured (never 0), same protocol | No break. A closed schema keeps a field that no reader uses. |
| (b) New `archkeel-core-frame-3`, keep the read of frame 2 | Two frame versions in the shell, Studio and Explorer for a protocol that is not published. |
| (c) Remove the field in place in unreleased Frame 2 (recommended) | Old saved frames of `release/5.0` fail. Nothing published uses frame 2. Needs the owner decision. |
