# AD-2351: Publish the entries used across components

Status: accepted. Decided 2026-12-01.

## Decision

Publish 26 entries that written dependencies use across component boundaries.
AD-2260 makes the provider's public list the one door for these entries.
The entries are results, errors, fact data, a tree iterator, a macro and grammar data.
The callers already use these values to pass observations and results to the next component.
The contract lists the actual entries, not a second list of names here.

Publish the five TypeScript entries from lane B2 in the owning contract.
`FreeIndex` and `ModuleExports` are resolved declaration results used by the walk and sites.
`Concern` and `Publication` are parser results used by import collection and the dump.
`Config` is the resolved configuration used by collection.
The earlier `usage_unknown` blocker is fixed in integration, so the contract can state these doors.

Keep `script_records:ModuleScript` private.
Its callers change its internal maps through a mutable reference.
The smallest view is an operation that records a site and its evidence without exposing the maps.

The existing public entry `rule_kinds:undecided_rule` still has an interface violation.
Do not add it again. The door instrument must explain that result.

## Verification

The system self-check measures the interface violations before and after the change.
It must keep the violations for unpublished entries.
