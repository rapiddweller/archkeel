# AD-3026: Eval applies the provider door and keeps rule findings

Status: accepted. Owner decision, 2026-12-04.

## Decision

Model owns graph structure, relationships, ownership, and graph algorithms.
Eval applies rule selectors and scopes. It owns conformance, pair drop decisions, rule holds, and verdicts.
Model gives Eval the evidence to decide without repeating the graph walk.

A `requires` entry permits only the provider's `public` interface (AD-2260, rule 4).
An explicit `through` restricts a grant further. It cannot publish a private name.
An unresolved binding gives a hold when it can change the decision.
A component grant alone cannot clear a gap that can hide an unpublished name.
An execution pair has no known effect. Publication and a `through` grant do not clear its
coverage gap or approve its window (AD-2260). The legacy drop category applies to other pairs.
A method can use a facade grant only when compiler evidence identifies the facade on its written route.
If the module exposes several names for one owner, their order cannot select a method grant.
A Rust field access has no written facade. Rustc must identify the field and its defining type.
In that configuration, the defining component must publish exactly one exposed binding of that type identity.
The caller must have a `uses` grant for that type and field. A module, a signature or a method with the same name cannot grant it.
A missing or conflicting binding keeps the decision open when it can change the result.
A binding in an unrelated facade gives no permission. A possible but unproved route gives a hold.
One assessment of `complete_requires` retains unresolved implementation publication and other
undecided permissions as separate holds. A proven violation still gives FAIL.
Eval assesses whether a use reaches a `public` or `planned` entry (AD-514). Core publishes the
finding with its existing ID, reason and action.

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
| Interface conformance | Move `Crossing`, `Publication` and interface assessment to Eval. Remove Model's `interface_crossings`, `interface_publications`, `unresolved_publications` and `publishes` exports. | Eval reads the same crossings, written publications, exposure and withheld routes. Core consumes Eval's lifecycle findings. |
| Written coverage | Remove Model's `unresolved_written_sites` receipt. | Eval reads unresolved site identity, cause and original evidence. The UML comparison also uses this evidence in its own scope. |
| Direction rules and allowances | Remove Model's dependency and layer selectors, symbol matching, and allowance checks. | Model finds shortest import paths within each observed configuration. Eval supplies edge and node filters, then applies exemptions and decides holds. Core uses allowance rows from the rule outcome. |
| Pair gaps | Remove Model's drop candidates and rule positions. | Model measures strongly connected members over observed and possible edges at both levels. The module graph is shared by the root and mounts. Eval applies selector names, rule scopes, profile policy, and grants. |
| Source scope and coverage | Remove Model's rule source selector, assignment filter, and page-load and UML import holds. | Model supplies modules, owners, page-load gaps, and compiler coverage. Eval selects rule subjects and decides which coverage gaps hold them. |

Model retains the evidence for an unresolved item route.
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
- Rust fields: compare a field with a method of the same name. Change the grant, the owner identity,
  the binding visibility and the configuration. A second public name or conflicting identity must prevent PASS.
- Interface: add an exact forbidden rule to the same Python scan. Both rules fail and cite the same original evidence.
- Interface lifecycle: compare the full hygiene rows for the Python lifecycle plants and the
  M-review-workflow variants. The assessment shares named route evidence with `unused_public`.
  The rule's item inventory cannot replace a lifecycle check on a contract entry.
- Construct: a proven violation survives the matching work limit. A missing construct receipt cannot give PASS.
  A scan counts one assessment per construct rule, including rules with hygiene findings.
- Mount: keep a symbol hold and a mount-chain hold alongside a proven crossing in one run.
  The contract still refuses a single rule that combines `target_symbol` and `indirect`.
- Cycles: scope a rule to a member that is not a gap endpoint. An unrelated scope stays PASS.
  Remove an endpoint or its unique owner and check that the cycle verdict does not become stronger.
- Pair gaps: a forbidden dependency selector can keep a pair that a grant alone would drop.
- Execution windows: the pair holds coverage and the affected requires rule whether the provider
  publishes the module or uses `public: []`. The layout rule stays clear.
- Forbidden symbols: an incomplete item route and an unresolved symbol both keep their holds.
  A proven forbidden import still gives FAIL and preserves both holds.
- Requires: an unresolved implementation publication and a separate undecided permission both
  hold the rule. A proven violation still gives FAIL and preserves both holds.

The decision does not change module object exceptions of `interface_boundary` or the rules for runtime window approval.
