# AD-2110: A Rust pair keeps the evidence of its unresolved calls

Status: accepted. Amends AD-1550.

## Why

A compiler receipt can settle a written call while its execution effect stays open.
An unresolved call on the same pair still holds the interface rule.
The first candidate supplied the only citation, so the interface audit could point to an implementation.
It also lost the locations of later calls.

## Decision

Keep one coverage gap for the pair.
For a written hold, cite the unresolved calls that reach the pair.
If an implementation supplied the first citation, promote the first unresolved call to primary evidence.
Keep the compiler's implementation witness separate from the caller.
Keep separate named sites beside a known written edge, as before.

The collector retains the same reach and classification decisions.
A runtime-only gap still cites its implementation.
An unresolved written call keeps its hold.

## Alternatives

- One coverage gap per call repeats the same pair and changes the inventory.
- A source file or a line alone cannot distinguish two calls on the same line.

## Checks and limit

The Rust collector test puts an execution candidate before two unresolved calls on one line.
The compiler fixture executes two calls and one callback and checks their separate evidence.
This decision supplies exact locations. It does not settle a missing compiler receipt or a publication route.
