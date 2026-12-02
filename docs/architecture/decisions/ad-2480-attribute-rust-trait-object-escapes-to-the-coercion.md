# AD-2480: Attribute Rust trait object escapes to the coercion

[AD-2260](ad-2260-doors-and-windows-the-one-model.md) separates doors from
runtime windows. A generic callback with no resolved instance leaves a gap at
the call. It does not prove a runtime window or a conforming door.

For a linked instance, rustc can give the function item that a generic
callback invokes. Record that door at the callback expression. Read it
through the same written inventory as the check receipt. Keep the gap for
instances that the build does not prove. A proven forbidden door still fails.
Metadata-only builds do not supply these instances. The link receipt does
not cover macro expansions or callbacks defined in another compiler unit.
The link and check builds each keep their own complete door list. A cycle
uses the edges of one build; `cfg(debug_assertions)` can change those edges.

Passing a function pointer or closure to an outside or unresolved callee
creates a window at the call. Rustc supplies the argument type after coercion.
This also covers the function pointers passed to a library vtable constructor.
The driver does not need to name that constructor or read its body.

An escaping trait object creates a window at the coercion. The driver uses
rustc adjustments to find the coercion. It records a window when a proven
argument route leads from that coercion to an outside or unresolved callee.
The inventory can then reject the window without guessing an implementation.

Do not attach a window to every use of a trait object. The receiver can arrive
already erased. Do not follow the body of the outside callee to find a vtable
call. The boundary that exposes the erased value is the evidence.

The route proof reads direct arguments, immutable formal parameters and tail
expressions of functions in the same compiler unit. It does not trace stores,
cross-unit returns or general value flow. This proof adds windows and does not
discharge existing gaps.

The generic callback probe checks that an open callee keeps the affected rule
UNKNOWN. The `dyn` caller probe checks that the window cites the coercion and
that `WINDOWS-ACCEPTED` fails. The closure probe checks an outside handover
and a local control. The pointer and vtable probes check the two handover
locations and execute the callbacks.
