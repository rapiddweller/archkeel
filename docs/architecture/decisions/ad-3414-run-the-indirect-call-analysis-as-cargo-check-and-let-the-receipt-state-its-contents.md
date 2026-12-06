# AD-3414: Run the indirect call analysis as `cargo check --release` and let the receipt state its contents

## Decision

1. The driver reads each workspace unit that Cargo compiles with `--emit=link` or `--emit=metadata`.
2. The indirect call pass runs `cargo check --release`, not `cargo build --release`.
   It keeps the release profile, because `cfg(debug_assertions)` must stay off.
3. Receipts and the cache index name their operation (`CheckRelease`).
   An index of another operation does not parse, so its receipts are never current.
4. Text and types say "compiler analysis". They do not say "release build".
   Examples: `AnalysisReceipts`, `AnalysisRun`, `CompilerReceipts.analysis`, the work directory `indirect-analysis`.
5. The index records what the receipts hold (`written`). The seal reads this from the receipts (`door_bindings` rows).
   It does not copy the request of the consumer.
6. Receipts that hold the written facts also serve a request for fewer facts.
   Discovery (written facts requested) and Verification (not requested) share one analysis.
   Receipts without the written facts do not serve Discovery. The analysis runs again and then serves both.
7. The frame field `external_sites` is removed (`IndirectCalls`, `IndirectReport`, schema `archkeel-core-frame-2`).
   No supported reader used it. The producer still skips a site in a file outside the project.

## Reason

- `check` gives the same facts as `build` for the workspace, and it is much faster.
  The ArchKeel workspace, default configuration: cold `check` 27 s against `build` 162 s; warm 3 s against 0 s.
  Both runs give 27 units and the same rows, except 3 `indirect_call` rows in `archkeel_rust_collector`.
  Their span file is `syn-3.0.9/src/punctuated.rs`, a registry crate. Only `build` inlines that library call.
  Such a row is not a workspace site, so no rule reads it.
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
