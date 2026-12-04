# AD-3035: Independent Eval holds survive together

Status: accepted. Implements D2 and [AD-2260](ad-2260-doors-and-windows-the-one-model.md).

## Decision

Keep the crossing assessment and the scope receipt for a non-written `complete_requires` rule.
Keep each receipt check that has its own evidence. Read component coverage only when the scan supplies bound roots.
Keep coverage, profile limits, missing inputs, and unsupported premises alongside proven violations.

The first hold can name the primary reason. It cannot stop other applicable checks.
Do not treat a missing prerequisite as evidence of a second failure. For example, missing roots do not prove that a component lies outside those roots.

## Check

Combine unresolved crossings, missing roots, and a proven violation.
Combine missing roots with a planned component and ambiguous ownership.
Check that work-tree and producer holds, separate premise kinds, and a test-scope hold beside a missing model all survive.
