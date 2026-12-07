# AD-2403: Rust call doors follow resolved owners

## Context

A Rust call can name a trait item before the compiler selects an implementation.
[AD-2260](ad-2260-doors-and-windows-the-one-model.md) rules 1, 2, 3 and 5 use the
resolved owner, not inferred runtime reach.

## Decision

Use the resolved owner for a call door. For open `T` or `impl Trait`, use the trait-item door
and the carrying workspace type. Generic instantiation belongs to the type door.
An inherent method belongs to the module of its `impl` block.
Calls through `dyn` and function pointers are windows.
A written gap drops only when a MIR window has the same site key.

## Consequences

An implementation in a third module is not a caller door. Its own implementation must have the
grants for its trait and type. Caller reach into that implementation is not checked.
This choice supersedes [AD-516](ad-516-a-trait-impl-in-a-third-module-gives-a-pair-gap-in-rust.md).
Inferring implementation reach from values would add a second, speculative resolver.
The inherent-owner and same-site rules are decisions, not a claim that every instrument fix has landed.

**A facade that does not bind the owner.** The facade of a written operation is the module that the
receiver was written through. When that module binds none of the owner's names (a returned `impl
Trait`, or a returned type that the module does not re-export), it published nothing of the owner.
The owner's own module then decides, with its own grant. A facade that binds the owner still decides
alone. The probe is `tests/test_cli_native_rust_rebuild_doors.py` (`opaque().run()` with a grant).
