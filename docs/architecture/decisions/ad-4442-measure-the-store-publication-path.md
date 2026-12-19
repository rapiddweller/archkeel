# AD-4442 Measure the store publication path

Frame timings cannot isolate the cost of a cold Code index after a Base hit.
When a store request asks for timings, Core writes `archkeel-core-store-timings-1`
diagnostics to stderr. Keep the receipt on stdout and the stored data unchanged.
Use the existing monotonic phase clock. Leave timing off for ordinary requests.

Layer intervals are disjoint. Part and verification breakdowns describe work
inside those intervals. Do not add them to the layer totals. A process lifetime
can include work outside the measured stages. The clock reports wall time and
cannot measure CPU time or peak memory.

The phase clock tests check the disabled case and the interval boundaries.
