# AD-1720 The self-contract states the evidence-first target

**Status.** Accepted (owner decision 2026-11-29). It changes the ownership that [AD-518](ad-518-the-python-collector-writes-the-symbol-declarations-that-it-binds-once.md) rules 3 and 4 gave. It builds on [AD-1710](ad-1710-name-the-import-that-blocks-a-boundary-type-route.md).

**Reason.** AD-518 lets the Python survey withhold the records of a name or a module when it doubts them (`native/python/src/survey/mod.rs`, the `admitted` filter of `declarations`). The model then cannot apply a proof or a declaration, and one text names several causes. AD-1710 measured the effect on DATAMIMIC CE: 268 of 278 `no_record` rows are an unproved source binding at 111 import sites. Six proof PRs (#2235, #2251, #2255, #2262, #2272, #2273) tried to prove an absence form by form and did not converge. Audit #2278 found that an empty hazard list is used as evidence that a fact holds.

**Decision.**
1. The collector observes. The Python survey writes each observed definition, binding and import as evidence, also in a module with a hazard, and names each blocker with its site. It does not withhold evidence to express doubt. It does not use an empty hazard list as evidence.
2. The model admits. A new component `model-admit` (`native.archkeel_model.admit`) is the only owner of the step from a candidate to a proven fact. It admits a fact for one use only through a closed, positive proof form. An operation that no proof form bounds keeps a wide effect. A failed proof gives a typed blocker with its site, cause and remedy.
3. `model-graph` derives and does not admit. `model-match` reads a symbol of the reply only through the public items of `model-admit`.
4. The invariant of every proof form: replace a proven input with an opaque one, and the proof must not get stronger.

**What the contract measures.** `NATIVE-INTERFACE-BOUNDARY` and `NATIVE-REQUIRES-COMPLETE` check the imports of and into `model-admit` against its `public` list and the `requires` entry of `model-match`. The responsibility lines (no withholding, no admission outside `model-admit`) cannot be seen in imports. Review checks them, as AGENTS.md states.

**Migration.** The package does not exist when this record lands. Each proof form PR adds its part. The first one (the re-export of a literal constant) creates the package. The old `admitted` filter stays for each consumer that has not moved, and goes when the last consumer moves.

**Measured** with `make self-check` on `c837eb9bb` plus this record. The gate is green with 0 violations. One rule moves from PASS to UNKNOWN: `NATIVE-NO-COMPONENT-CYCLES` reads `no_receipt` ("a component is planned"). Three gaps name the planned target: `reference package unscanned` for `native.archkeel_model.admit`, and `interface usage unknown` for its public items. These are the measure of the target that is not built yet. They go when the first proof form creates the package.
