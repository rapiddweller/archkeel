# AD-1900 Open windows name their diagnosis

**Status.** Accepted by the owner (M2.6).

**Decision.** Keep `harness` in the self scope. A supported feature can compile product code.
Give each open window one typed diagnosis in the report. Keep the same rule results, window IDs
and rule links. Publish the diagnosis vocabulary from MODEL so the rule catalog uses the same
values as the frame schema. The shell prints the diagnosis that the core sends.

**Evidence.** `NoFacts`, `NoImpl` and `Incomplete` report a build effect. They do not prove that
a body is absent. A retained dispatch with a caller line reports missing call evidence. A
retained dispatch without a caller line shows possible runtime selection. The existing typed
dynamic import and runtime effect records also show runtime selection. Otherwise the report
marks the first hop as unchecked.

**Limit.** A target reached through a pair can have compiler evidence of its type. This does not
prove the first hop, as in #2361. The diagnosis uses existing records. It adds no edge and does
not change which gaps enter the window inventory. Module reach counts windows by caller/target
module pair, so a module split can change the count without changing what runs.
