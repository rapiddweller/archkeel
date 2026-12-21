# AD-4442 Measure the store publication path

Frame timings cannot isolate the cost of a cold Code index after a Base hit.
When a store request asks for timings, Core writes `archkeel-core-store-timings-1`
diagnostics to stderr. Keep the receipt on stdout and the stored data unchanged.
Use the existing monotonic phase clock. Leave timing off for ordinary requests.

Layer intervals are disjoint. Part, verification and code publication breakdowns
describe work inside those intervals. Do not add them to the layer totals. The
breakdown stages `model_derivation`, `eval_rules` and `report_ruling` lie inside
`evaluate` and `join`. They use a peek of the clock, so they add no phase tick. A process lifetime
can include work outside the measured stages. The clock reports wall time and
cannot measure CPU time or peak memory.

The phase clock tests check the disabled case and the interval boundaries.

For a system scan the identity check and the collector use the same validated
contract tree. Base takes its documents from the input recheck. Keep the Git
state check and work limits at collection. A Code scan starts only after all
parts pass preflight. It can collect two parts at a time. Their intervals can
overlap. Keep results and refusals in contract order. Each part uses its own
clock and cannot request compiler facts.
