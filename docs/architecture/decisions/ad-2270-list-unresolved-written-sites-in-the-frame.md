# AD-2270: List unresolved written sites in the frame

**Status.** Accepted, 2026-12-01.

## Decision

Keep each unresolved Rust written site and its evidence in the rule receipt. List the sites in the
frame audit. The evidence ID resolves to the source file and line in the frame locations. Keep the
verdict and the UNKNOWN kind unchanged.

A named entry without a matching compiler binding says that its binding is missing. Other unresolved
sites state that the collector did not retain the raw cause. They do not claim a runtime window or a
compiler defect without evidence.

## Limit

The current collector can replace a written use with `Use::Unresolved` after reading it. The compiler
driver also emits `null` for several different causes. The model cannot recover the written name or
the cause from those values. The audit must not invent either. The driver change that preserves
individual causes is separate work.
