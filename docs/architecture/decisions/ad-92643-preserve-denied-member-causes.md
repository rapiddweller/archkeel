# AD-92643: Preserve denied member causes

## Decision

Eval retains a member denial on the requires violation. Report publishes the cause as
`dependency member access not granted`. The existing finding binding names the type and member.
A missing port keeps the cause `missing dependency port`. [AD-3943](ad-3943-publish-the-typed-requires-cause.md) publishes the typed cause.
Explorer uses a verified Eval decision for an unresolved site only when the fact ID matches.
Without that match, the site stays undecided.

## Reason

A granted type does not grant every member. A missing port and a denied member need different
contract changes. The generic cause hides that difference from CLI, Explorer and MCP.

## Alternatives and limit

Report must not infer the cause from a symbol string. The raw section row carries the typed cause since AD-3943.
Eval also retains member denials from resolved symbol edges. Planned and opaque boundaries keep
their existing causes.

## Checks

Eval tests cover nested type transport and denied members. Report tests cover both causes.
Explorer tests check exact fact IDs, unrelated sites and discovery without verification.
