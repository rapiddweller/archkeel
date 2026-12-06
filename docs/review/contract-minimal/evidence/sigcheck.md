| Tree | Component | Item | State | Result | Detail |
|---|---|---|---|---|---|
| minimal | eval | `verification.evaluate_verification` | CURRENT | match |  |
| minimal | eval | `verification.decide_run` | CURRENT | match |  |
| minimal | eval | `verification.decide_system` | CURRENT | match | match, with generic T, impl IntoIterator |
| minimal | eval | `verification.verify` | PROPOSED | not compared | no code yet; the signature is a proposal |
| minimal | eval | `premises.decide_reach` | CURRENT | match |  |
| minimal | eval | `premises.static_serving` | CURRENT | match |  |
| minimal | eval | `rules.contract_hygiene` | CURRENT | match | match, with parameter mounts_and_index is the destructuring pattern (mounts, index) in the source (alias), parameter namespace_and_sdk is the destructuring pattern (namespace, sdk) in the source (alias) |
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
| minimal | eval | `type SystemOutcome` | CURRENT | match |  |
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
| minimal | eval | `type Inventory` | CURRENT | match |  |
| minimal | eval | `type WindowDecision` | CURRENT | match | public fields not declared: approved_by, authored_by, decided_by |
| minimal | eval | `type Violation` | CURRENT | match |  |
| minimal | eval | `type Evaluated` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type Outcome` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type Decision` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RuleResult` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RunOutcome` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type WindowApprovals` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RunPass` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RejectedApproval` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type RunGap` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type Direction` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type ApprovalRejection` | CURRENT | handle | opaque: nothing to compare |
| minimal | eval | `type VerifyRequest` | PROPOSED | not compared |  |
| slice | eval | `verification.decide_system` | CURRENT | match | match, with generic T, impl IntoIterator |
| slice | eval | `verification.verify` | PROPOSED | not compared | no code yet; the signature is a proposal |
| slice | eval | `rules.shape` | CURRENT | match |  |
| slice | eval | `type Conformity` | CURRENT | match |  |
| slice | eval | `type SystemOutcome` | CURRENT | match |  |
| slice | eval | `type Shape` | CURRENT | match |  |
| slice | eval | `type Direction` | CURRENT | handle | opaque: nothing to compare |
| slice | eval | `type Evaluated` | CURRENT | handle | opaque: nothing to compare |
| slice | eval | `type RunGap` | CURRENT | handle | opaque: nothing to compare |
| studio | shared-query | `query.query (explorer_queries.py)` | CURRENT | match | Path→text, `X | None`→optional; keyword-only parameters kept in order |
| studio | studio-shell | `scope.useDesignScope` | CURRENT | match | parameter `workspace: Workspace` found; the return type is inferred in the source and cannot be compared (declared opaque DesignScope) |
| studio | design-interface | `interface.derivedInterfaceId` | CURRENT | match | `string` → text; `DerivedInterfaceId` is a template-literal string type → text |
| studio | report-placement | `layout.layout` | CURRENT | match | `Promise<ElkNode>` → `async: true`, returns ElkNode |
| studio | shell-http | `http.api_request (client side)` | CURRENT | match | `request(operation: string, args: Record<string, string|number|null|undefined>): Promise<unknown>` → operation text, args map<text, optional<text>> (values are sent with `String(value)`), async; the reply `unknown` is the JSON Row, an `Error(text)` on a non-ok reply → result<Row, text> |
| studio | shell-http | `http.api_request (server side)` | CURRENT | match | `_Browse._api(operation: str, query_string: str)` (core_explorer_http.py:262) serves `GET /api/v1/{operation}`; 400 and 409 replies carry a text body. The route is not a public Python item, so the operation has no binding (SM14 reports a coverage gap) |
