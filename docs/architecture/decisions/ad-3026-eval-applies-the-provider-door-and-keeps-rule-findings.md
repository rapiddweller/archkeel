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
An operation can use a facade grant only when compiler evidence identifies the facade on its written route.
A binding in an unrelated facade gives no permission. A possible but unproved route gives a hold.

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
| Construct assessment | Remove Model's `construct_matches`, `construct_receipt`, `contract_word` and inventory `Work` exports. | Eval reads `Constructs` and `ConstructSite` once per rule and contract part. Core hygiene uses the unused allowances from the same outcome as the findings and holds. |
| Interface conformance | Move `Crossing`, `Publication` and interface assessment to Eval. Remove Model's `interface_crossings`, `interface_publications`, `unresolved_publications` and `publishes` exports. | Eval reads the same crossings, written publications, exposure and withheld routes. Core hygiene asks Eval whether a use reaches a publication. |
| Written coverage | Remove Model's `unresolved_written_sites` receipt. | Eval reads unresolved site identity, cause and original evidence. The UML comparison also uses this evidence in its own scope. |
| Forbidden dependency coverage | Remove Model's symbol and chain holds. | Eval reads import binding evidence and mount scope. A hold remains visible when a violation decides the rule. |
| Pair gaps | Remove Model's grant-based pair categories. | Model assigns the possible edges and return paths. Eval uses the grant matcher for the legacy dropped category and checks separately whether a gap holds each rule. |

Model retains the other allowance checks and the evidence for an unresolved item route.
Model retains the ownership lookup and source domain for root and mounted contracts.
It does not decide which of these rules applies or what passes.

## Checks and limit

The Native contract can enforce module ownership, dependency direction and the published ports.
It cannot establish that a rule interprets a publication, hold or exemption correctly.
These controls check that behavior:

- Requires: a private TypeScript module fails with or without the interface rule or an exact `through`.
  A published module passes through a matching grant. An unresolved target holds the rule.
- Rust operations: compare a facade on the actual receiver path with an unrelated re-export.
  An unproved receiver route stays UNKNOWN if another facade can supply permission.
- Interface: add an exact forbidden rule to the same Python scan. Both rules fail and cite the same original evidence.
- Construct: a proven violation survives the matching work limit. A missing construct receipt cannot give PASS.
  A scan counts one assessment per construct rule, including rules with hygiene findings.
- Mount: keep a symbol hold and a mount-chain hold alongside a proven crossing in one run.
  The contract still refuses a single rule that combines `target_symbol` and `indirect`.

The decision does not change module object exceptions of `interface_boundary` or the rules for runtime window approval.
