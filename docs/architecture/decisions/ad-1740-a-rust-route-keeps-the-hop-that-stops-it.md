# AD-1740 A Rust route keeps the hop that stops it

**Status.** Proposed (#2283).

**Reason.** A route into an inline module can stop before the first hop. The Rust encoder omitted the flag in this case. The model read the absence as a complete route. This let a forbidden-symbol rule pass and made a used item look unused.

**Decision.** Keep the hops that the Rust walk records. Record where the walk stops, including when there are no hops. A blocker uses the existing route cause and the import's citation. The private worker carries the cause and its location. The public facts schema stays the same.

For a Rust item, the model reads a complete walk only when it has recorded hops, an explicit end and no blocker. This uses the existing optional `route_complete` field. The model still judges the route for each rule. A missing flag cannot prove that no later hop exists. The reader keeps observed hops, module imports and glob imports under their existing rules. Dart keeps its current interpretation.

**Rejected.** Treat an empty chain as a module import. The collector can know the imported name without knowing its route. Do not add a gap to unrelated rules or add a collector certificate.

**Limit.** This decision does not resolve inline routes. It holds the existing renamed-item checks when the route is incomplete.

**Checked by.** `test_collector_false_pass_rust_item_route.py` compiles the file and inline forms and a whole-module control. It checks the exact rule verdicts and the blocked hop. `imports_effect_tests.rs` checks the old optional field and Dart's interpretation.
