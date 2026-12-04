# AD-3026: Eval applies the provider door and keeps rule findings

Status: accepted. Owner decision, 2026-12-04.

## Decision

Eval decides `complete_requires` and the selected construct receipt.
Model exposes owned crossings, bindings, construct sites, and the producer's coverage.
These are separate responsibilities in Eval.

A `requires` entry permits only the provider's `public` interface (AD-2260, rule 4).
An explicit `through` restricts a grant further. It cannot publish a private name.
An unresolved binding gives a hold when it can change the decision.
A component grant alone cannot clear a gap that can hide an unpublished name.

`interface_boundary` checks each applicable crossing even if `forbidden_dependency` fails on it.
Each rule keeps its own finding ID and cites the original evidence.

## Why

The old rule split let `complete_requires` pass an import of a private module when the contract omitted `interface_boundary`.
The interface check also hid its own violation when another rule banned the same import.
Neither result follows from the rule under check.

## Boundary

| Responsibility | Changes to the old Model ports | Remaining input and consumer |
|---|---|---|
| Requires permission | Remove Model's `crossings`, `grant_covers`, `port_matches` and `published_impl` exports. Remove written `Policy` and move grant checks out of ownership. | Eval reads `OwnedImport`, `WrittenCrossing`, `WrittenRoute`, the selected domain and producer coverage. |
| Construct receipt | Remove Model's `construct_matches`, `construct_receipt` and `contract_word` exports. Move construct matching and unused allowances to Eval. | Eval reads `Constructs` and `ConstructSite`. Core hygiene reads only the resulting unused construct allowances. |
| Interface conformance | Move `Crossing`, `Publication` and interface assessment to Eval. Remove Model's `interface_crossings`, `interface_publications`, `unresolved_publications` and `publishes` exports. | Eval reads the same crossings, written publications, exposure and withheld routes. Core hygiene asks Eval whether a use reaches a publication. |
| Written coverage | Remove Model's `unresolved_written_sites` receipt. | Eval reads unresolved site identity, cause and original evidence. The UML comparison also uses this evidence in its own scope. |

Model's other allowance checks and the item-route hold still have callers outside this change.
Model retains the ownership lookup and source domain for root and mounted contracts.
It does not decide which of these rules applies or what passes.

## Checks and limit

The Native contract can enforce module ownership, dependency direction and the published ports.
It cannot establish that a rule interprets a publication, hold or exemption correctly.
These controls check that behavior:

- Requires: a private TypeScript module fails with or without the interface rule or an exact `through`.
  A published module passes through a matching grant. An unresolved target holds the rule.
- Interface: add an exact forbidden rule to the same Python scan. Both rules fail and cite the same original evidence.
- Construct: a proven violation survives the matching work limit. A missing construct receipt cannot give PASS.

The decision does not change module object exceptions of `interface_boundary` or the rules for runtime window approval.
