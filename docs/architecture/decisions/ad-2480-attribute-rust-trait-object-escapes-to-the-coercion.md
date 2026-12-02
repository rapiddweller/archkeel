# AD-2480: Attribute Rust trait object escapes to the coercion

[AD-2260](ad-2260-doors-and-windows-the-one-model.md) separates doors from
runtime windows. A generic callback with no resolved instance leaves a gap at
the call. It does not prove a runtime window or a conforming door.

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
that `WINDOWS-ACCEPTED` fails.
