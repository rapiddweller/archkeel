# AD-2480: Read the Rust callback target at the handover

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

A closure or function item with a compiler identity supplies a door at the
handover. The closure body also supplies its own written doors. A function
item remains known when the handover coerces it to a pointer. This covers
named functions passed to a library vtable constructor.

Rustc adjustments identify a concrete type coerced to a trait object. The
coercion supplies a type door and the selected implementation when rustc
identifies it. A pointer or trait object with no target at the handover is
a window when it goes to an outside or unresolved callee. The window cites
the handover, where the target is unknown.

The driver reads the type and adjustments of the expression at its site.
It does not trace stores, parameters or return bodies to recover a target.
An independent indirect call in project code still has its own window.

The compiler tests check a local and an outside closure handover, a concrete
coercion, an erased parameter, a returned function pointer and a vtable of
named items. The generic callback probe still checks the unresolved instance.
