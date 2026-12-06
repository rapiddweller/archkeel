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
7. The frame field `external_sites` is removed (`IndirectCalls`, `IndirectReport`, schema `archkeel-core-frame-2`).
   No supported reader used it. The producer still skips a site in a file outside the project.
   This item needs an owner decision on the protocol and the archives. See "Frame and archive rules".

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

## Frame and archive rules (owner decision needed for item 7)

- AD-345 item 6: a published Facts schema never changes. `indirect_calls` is not in the published Facts 11 or
  Facts 13 schema files, so this rule does not apply to the field.
- AD-3028: archives use their own envelope version and have no published schema file. A saved archive that
  holds the field still reads (test `an_inventory_with_the_removed_external_sites_field_still_reads`). A new
  archive has no field, so an earlier core that requires it cannot read a new archive.
- The frame schema `archkeel-core-frame-2` is closed. A frame of the base (with the field) is refused by the new
  schema, and a new frame is refused by the old schema (proof command in the PR text).
  The shell and the core ship in one wheel, and recent changes (`bcddf635e`, `ff2cb6b15`, `037f8280c`) edited the
  schema of protocol 2 in place.

| Option | Cost |
|---|---|
| (a) Keep the field, optional and unmeasured (never 0), same protocol | No protocol change. A field that no reader uses stays in a closed schema. The report must omit it. Old frames and new frames both pass. |
| (b) Publish the changed shape as `archkeel-core-frame-3`, keep the read of frame 2 | Shell, Studio and Explorer read two versions. A new schema file and a decision on how long frame 2 stays. |
| (c) Break the shape in place with an owner decision (the current change) | Old saved frames and old cores fail. Same as the recent in-place edits, but a published-schema rule is bent. |

Not implemented beyond the current change until the lead decides.
