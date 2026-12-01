# AD-2230: Publish used native values

**Status.** Accepted. `decided_by: agent`, `approved_by: lead` for each entry, 2026-12-01.

## Decision

Publish the following exact entries. Each has an observed user. Keep the provider as the owner. This does not grant a component dependency.

| Entry | Provider | Rationale |
|---|---|---|
| `native.archkeel_contract.model:Requirement` | `contract` | A component requirement is a contract value used by multiple consumers. |
| `native.archkeel_contract.model:RuleHead` | `contract` | A rule head is shared contract vocabulary for rule identity and provenance. |
| `native.archkeel_contract.model_declarations:Declarations` | `contract` | Declarations are contract data consumed by the contract and model. |
| `native.archkeel_contract.model:AllowedDependency` | `contract` | An allowed dependency is a typed contract rule. |
| `native.archkeel_contract.model_uml:Parameter` | `contract` | A UML parameter is contract data used in comparison. |
| `native.archkeel_contract.model_constructs:TypeIgnore` | `contract` | A type-ignore declaration is a typed contract value. |
| `native.archkeel_contract.model_uml:Visibility` | `contract` | UML visibility is contract vocabulary used in comparisons. |
| `native.archkeel_contract.model_declarations:MeasurementBudget` | `contract` | A measurement budget is a typed contract declaration. |
| `native.archkeel_contract.trojan_horse_reach:ConstantLoad` | `contract` | A constant-load bound is contract reach vocabulary. |
| `native.archkeel_contract.model:ContractDigest` | `contract` | A contract digest is a typed identity value. |
| `native.archkeel_contract.model:ModuleObjectGrant` | `contract` | A module-object grant is typed contract policy. |
| `native.archkeel_contract.model:RuleKind` | `contract` | Rule kind is the enum that identifies contract rules. |
| `native.archkeel_contract.policy.baseline_value:BaselineFingerprint` | `contract` | A baseline fingerprint is a typed comparison value. |
| `native.archkeel_contract.policy.clip:Clipped` | `contract` | The clipped contract and outside scope form a policy result. |
| `native.archkeel_contract.unused_public:ExternalUser` | `contract` | An external-user declaration is typed contract data. |
| `native.archkeel_dart_collector.syntax:Concern` | `dart-parse` | A parse concern is a diagnostic value consumed by records. |
| `native.archkeel_dart_collector.collection.types:ResultBinding` | `dart-records` | A result binding is typed symbol evidence used by the survey. |
| `native.archkeel_dart_collector.collection.types:SiteData` | `dart-records` | Site data is a typed fact payload that contains result bindings. |
| `native.archkeel_facts.request:Snapshot` | `facts` | The snapshot is the shared scan-request identity and root. |
| `native.archkeel_facts.request:Scope` | `facts` | The request scope is shared scan-root and namespace data. |
| `native.archkeel_facts.envelope:ConstructCapability` | `facts` | A construct capability is a typed fact-envelope result. |
| `native.archkeel_facts.data:GapData` | `facts` | A gap is shared fact data emitted and consumed across components. |
| `native.archkeel_facts.request:TypeScriptSettings` | `facts` | TypeScript settings are typed scan-request data. |
| `native.archkeel_facts.data.constructs:NumericOperandData` | `facts` | A numeric operand is a typed construct fact payload. |
| `native.archkeel_facts.envelope.validation:RegisteredConstruct` | `facts` | The registered construct is validation vocabulary for supported fact forms. |
| `native.archkeel_facts.nested:PropertyBinding` | `facts` | A property binding is typed nested fact data. |
| `native.archkeel_model.symbols:Edge` | `model-graph` | A symbol relationship edge is observed UML comparison data. |
| `native.archkeel_model.symbols:Param` | `model-graph` | An observed parameter is symbol comparison data. |
| `native.archkeel_model.symbols:Visibility` | `model-graph` | Observed visibility is typed symbol comparison data. |
| `native.archkeel_model.direction_types:Crossing` | `model-match` | A crossing is a boundary assessment result used by the evaluator. |
| `native.archkeel_model.direction_types:Publication` | `model-match` | A publication judgment is an interface assessment result. |
| `native.archkeel_model.rule_kinds:undecided_rule` | `model-selection` | The rule-pattern macro names rule cases needed by the rule consumer; publish that exact macro only. |
| `native.archkeel_rust_collector.modules:Frame` | `rs-modules` | A module frame is the provider's context value consumed during edge resolution. |
| `native.archkeel_rust_collector.definitions:OnSelf` | `rs-text` | A self-call form is typed definition evidence used in resolution. |
| `native.archkeel_rust_collector.definitions:SelfMethod` | `rs-text` | A self-method is typed definition evidence used in call resolution. |
| `native.archkeel_rust_collector.definitions:BlockItem` | `rs-text` | A block item is definition evidence used in orphan-impl resolution. |
| `native.archkeel_rust_collector.scan:Site` | `rs-text` | A source site is a typed location used to construct facts and edges. |
| `native.archkeel_rust_collector.manifest:Declared` | `rs-workspace` | A declared dependency is manifest result data consumed by workspace and edge analysis. |
| `native.archkeel_typescript_collector.definitions:ScopeDescription` | `ts-declarations` | A scope description is result data for records and diagnostics. |
| `native.archkeel_typescript_collector.kinds:Info` | `ts-input` | Node kind information is a typed parser result used by the walker. |
| `native.archkeel_typescript_collector.umd:Captures` | `ts-scripts` | UMD captures are a typed parse result returned for publication analysis. |
| `native.archkeel_typescript_collector.sites:Extension` | `ts-sites` | An extension is a typed site result used to update traversal state. |
| `native.archkeel_typescript_collector.references:Extracted` | `ts-walk` | The extracted references and directives are parser result data. |
| `native.archkeel_wire.typed:TypedSections` | `wire` | TypedSections is the wire writer port used to emit typed sections. |

The macro `native.archkeel_model.rule_kinds:undecided_rule` is already public. The other 43 entries are new. Defer 22 entries because the public-user check cannot prove their users. The source is the lead-approved PUBLISH list in `PUBLISH-OR-VIEW-87.md`. The 21 VIEW entries are not part of this decision.
