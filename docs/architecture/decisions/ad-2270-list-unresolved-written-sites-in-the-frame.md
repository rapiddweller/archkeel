# AD-2270: List unresolved written sites in the frame

**Status.** Accepted, 2026-12-01.

## Decision

Keep each unresolved Rust written site and its evidence in the rule receipt. List the sites in
`explain.blockers` (with `kind: "written_site"` and sorted `rules`). The evidence ID resolves to
the source file and line in the frame locations. Keep the verdict and the UNKNOWN kind unchanged.

A named entry without a matching compiler binding says that its binding is missing. Other unresolved
sites carry the driver's typed cause through the worker to the frame. They do not claim a runtime
window or a compiler defect without evidence.

## Limit

An older driver receipt can omit the cause. The collector records that case as `unavailable`.
`explain.blockers` must not invent a name or cause that the receipt does not provide.
An unlocated span withholds coverage without a fabricated site. Block-local enum aliases remain
unresolved when their lexical scope is not proved.
