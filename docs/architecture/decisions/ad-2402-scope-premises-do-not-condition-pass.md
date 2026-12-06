# AD-2402: Scope premises do not condition PASS

## Context

A collector's `scope_premise` describes what a scan can cover. An approved window describes a
runtime choice. These are different kinds of statement under
[AD-2260](ad-2260-doors-and-windows-the-one-model.md), rules 3, 9 and 12.

## Decision

Show the checked scope with every result. A `scope_premise` does not make a PASS conditional.
Only approved windows give CONDITIONAL PASS. Keep the collector scope statement separate from
the window approvals in the frame.

## Consequences

PASS means conformity within the checked scope, not a claim about code outside it.
Calling every scope limit a condition would confuse coverage with window approval.
The decision is the target for report and verdict work; it does not assert that every current
result already implements it.
