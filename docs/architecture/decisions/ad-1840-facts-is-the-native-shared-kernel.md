# AD-1840: FACTS is the native shared kernel

Status: accepted (architect decision, 2026-11-30).

## Decision

FACTS owns the typed vocabulary that native components share. Its foundation layer has no outgoing
requirement. A component that needs the vocabulary declares a requirement on FACTS.

Use one `through` port for each FACTS requirement: `native.archkeel_facts`. For
`NATIVE-REQUIRES-COMPLETE`, it matches the crate root and its dotted descendants owned by FACTS.
This includes the implementation modules of types that the crate re-exports.
`NATIVE-INTERFACE-BOUNDARY` still checks each written name and its publication route. The FACTS
`public` list defines the published vocabulary. The root port does not publish a private name
or permit a deeper path to a name published at the root. The neutral `Profile` rules still apply.

This is a FACTS exception to the exact-port decision in
[AD-616](ad-616-exact-ports-and-one-system-run.md). Keep exact ports for other components. Add the
agent decisions for the existing model graph, contract, TypeScript site and collection refusal
requirements. The FACTS root port covers the proposed `Record` port.

## Alternatives and limits

A separate implementation port for each FACTS type would duplicate the vocabulary boundary across
its users. A root port for every crate would give components access outside their responsibilities.
Keep the shared kernel in FACTS.

The port permits a dependency endpoint. It does not prove which implementation runs or whether a
window supplies a new public user. Keep the runtime windows and their rule links visible. This
decision does not approve a runtime window or change a rule.

Check the before and after system frames with `make self-check`. Check that a public root name
passes, a name outside the published vocabulary fails, and an endpoint outside the port still
needs its own requirement.
