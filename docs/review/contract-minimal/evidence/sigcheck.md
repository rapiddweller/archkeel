Identities are qualified. `GAP` = not an exact match (generic, `impl Trait`, inferred or unverifiable type): Eval would report UNKNOWN, never PASS.

| Tree | Component | Item | State | Result | Detail |
|---|---|---|---|---|---|
| minimal | eval | `verification.evaluate_verification` | CURRENT | match |  |
| minimal | eval | `verification.decide_run` | CURRENT | match |  |
| minimal | eval | `verification.decide_system` | CURRENT | GAP | not an exact match: generic T, impl IntoIterator in the source; the declared form is one instantiation |
| minimal | eval | `verification.verify` | PROPOSED | not compared | no code yet |
| minimal | eval | `premises.decide_reach` | CURRENT | match |  |
| minimal | eval | `premises.static_serving` | CURRENT | match |  |
| minimal | eval | `rules.contract_hygiene` | CURRENT | match | mounts_and_index is the destructuring pattern (mounts, index) in the source (alias); namespace_and_sdk is the destructuring pattern (namespace, sdk) in the source (alias) |
| minimal | eval | `rules.shape` | CURRENT | match |  |
| minimal | eval | `rules.rule_window_kinds` | CURRENT | match |  |
| minimal | eval | `type Conformity` | CURRENT | match |  |
| minimal | eval | `type EvidenceOrigin` | CURRENT | match |  |
| minimal | eval | `type WindowKind` | CURRENT | match |  |
| minimal | eval | `type RunScope` | CURRENT | match |  |
| minimal | eval | `type RulePremise` | CURRENT | match |  |
| minimal | eval | `type UmlOutcome` | CURRENT | match |  |
| minimal | eval | `type RunRows` | CURRENT | match |  |
| minimal | eval | `type HygieneRows` | CURRENT | match |  |
| minimal | eval | `type SystemOutcome` | CURRENT | GAP | not an exact match: generic parameter in scope; the declared form is one instantiation |
| minimal | eval | `type Shape` | CURRENT | match |  |
| minimal | eval | `type Cited` | CURRENT | match |  |
| minimal | eval | `type CycleStep` | CURRENT | match |  |
| minimal | eval | `type Cyclic` | CURRENT | match |  |
| minimal | eval | `type Layered` | CURRENT | match |  |
| minimal | eval | `type Published` | CURRENT | match |  |
| minimal | eval | `type ConstructViolation` | CURRENT | match |  |
| minimal | eval | `type OversizedFile` | CURRENT | match |  |
| minimal | eval | `type UnusedItem` | CURRENT | match |  |
| minimal | eval | `type UmlDiff` | CURRENT | match |  |
| minimal | eval | `type UmlResult` | CURRENT | match |  |
| minimal | eval | `type RuntimeLoad` | CURRENT | match |  |
| minimal | eval | `method Inventory.violations` | CURRENT | GAP | no signature written (undeclared) |
| minimal | eval | `type Inventory` | CURRENT | match |  |
| minimal | eval | `type WindowDecision` | CURRENT | match |  |
| minimal | eval | `method Violation.id` | CURRENT | match |  |
| minimal | eval | `type Violation` | CURRENT | match |  |
| minimal | eval | `method Evaluated.into_parts` | CURRENT | match |  |
| minimal | eval | `type Evaluated` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `method Outcome.rule` | CURRENT | match |  |
| minimal | eval | `method Outcome.result` | CURRENT | match |  |
| minimal | eval | `method Outcome.gap` | CURRENT | match |  |
| minimal | eval | `method Outcome.decision` | CURRENT | match |  |
| minimal | eval | `method Outcome.violations` | CURRENT | match |  |
| minimal | eval | `method Outcome.declared_reach` | CURRENT | match |  |
| minimal | eval | `method Outcome.kind` | CURRENT | match |  |
| minimal | eval | `method Outcome.unused_allowances` | CURRENT | GAP | no signature written (undeclared) |
| minimal | eval | `type Outcome` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `method Decision.reason` | CURRENT | match |  |
| minimal | eval | `type Decision` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `method RuleResult.conformity` | CURRENT | match |  |
| minimal | eval | `type RuleResult` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `method RunOutcome.status` | CURRENT | match |  |
| minimal | eval | `method RunOutcome.pass` | CURRENT | match |  |
| minimal | eval | `method RunOutcome.scope` | CURRENT | match |  |
| minimal | eval | `method RunOutcome.scope_holds` | CURRENT | match |  |
| minimal | eval | `type RunOutcome` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `method WindowApprovals.get` | CURRENT | match |  |
| minimal | eval | `method WindowApprovals.rejected` | CURRENT | match |  |
| minimal | eval | `type WindowApprovals` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RunPass` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RejectedApproval` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RunGap` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type Direction` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type ApprovalRejection` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type VerifyRequest` | PROPOSED | not compared |  |
| slice | eval | `verification.decide_system` | CURRENT | GAP | not an exact match: generic T, impl IntoIterator in the source; the declared form is one instantiation |
| slice | eval | `verification.verify` | PROPOSED | not compared | no code yet |
| slice | eval | `rules.shape` | CURRENT | match |  |
| slice | eval | `type Conformity` | CURRENT | match |  |
| slice | eval | `type SystemOutcome` | CURRENT | GAP | not an exact match: generic parameter in scope; the declared form is one instantiation |
| slice | eval | `type Shape` | CURRENT | match |  |
| slice | eval | `type Direction` | CURRENT | handle | opaque: nothing to compare |
| slice | eval | `type Evaluated` | CURRENT | handle | opaque: nothing to compare |
| slice | eval | `type RunGap` | CURRENT | handle | opaque: nothing to compare |
| studio | shared-query | `query.query (explorer_queries.py)` | CURRENT | match | Path→text, `X | None`→optional; keyword-only parameters kept in order; `SnapshotIdentity` is imported from the store (`explorer-store`) |
| studio | studio-shell | `scope.useDesignScope` | CURRENT | GAP | the parameter `workspace: Workspace` matches; the return type is **inferred** in the source, so the declared `DesignScope` is not verified |
| studio | design-interface | `interface.derivedInterfaceId` | CURRENT | GAP | the parameter matches (`string` → text); the result `DerivedInterfaceId` is a template-literal string type: declared `text` is not exact |
| studio | report-placement | `layout.layout` | CURRENT | match | `Promise<ElkNode>` → `async: true`, returns ElkNode (declared in a `Window` interface, not in the library file) |
| studio | shell-http | `http.api_request (client side)` | CURRENT | GAP | the client returns `Promise<unknown>`: the declared reply `Row` and the rejection `text` (`errors`) are not verified by the source; the client throws `Error(await response.text())` |
| studio | shell-http | `http.api_request (server side)` | CURRENT | GAP | `_Browse._api(operation: str, query_string: str)` (core_explorer_http.py:262) serves `GET /api/v1/{operation}`; the route is not a public Python item: no binding, and the reply type is not in a signature |

## Negative controls (the comparison must not pass these)

| Control | Result | Expected | Ok |
|---|---|---|---|
| shape: `rule` declared as RuleKind (the known error) | MISMATCH | MISMATCH | yes |
| decide_reach: `settings` declared in the wrong component (contract.Settings, source: model.Settings) | MISMATCH | MISMATCH | yes |
| decide_reach: `contract` declared unqualified (a type of eval, source: contract.Contract) | MISMATCH | MISMATCH | yes |
| decide_system: generic `T` and `impl IntoIterator` (declared with one instantiation) | GAP | GAP | yes |
| a signature left out | GAP | GAP | yes |
