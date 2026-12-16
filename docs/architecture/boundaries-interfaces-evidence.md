# Boundaries, interfaces and evidence

**What belongs here? Who may use it? What does the source show?**
The contract answers the first two questions. ArchKeel measures the third.
Only Eval decides whether the evidence satisfies a binding rule.

Use this page as the shared vocabulary for design, implementation and review.
The [authorized contract tree](../../.archkeel.json) owns the decisions. This guide grants no access.
The design recommendations below do not change the grammar or the verdicts.

## One campus, three views

Think of a campus with several buildings. Each building has a purpose and offers services at a public desk.
The campus plan specifies which teams may use which services. It need not describe every room.

| View | City planning | Campus | ArchKeel |
|---|---|---|---|
| Intent | Approved development plan | Site plan and building mandates | Contract: boundaries, responsibilities, interfaces and rules |
| Implementation | City as built | Buildings, desks and internal rooms | Source: modules, exports, types and actual dependencies |
| Evidence | Survey and inspection records | Inspected connections and areas the survey missed | Facts, source locations, compiler identities and coverage |

A floor plan alone explains containment but says little about responsibility. A team chart explains
responsibility but hides physical boundaries. Use the campus for both. Use city planning when discussing
system-wide effects such as concentrated traffic. Use technical terms in the contract and diagnostics.

## From the plan to the code

Read each row from left to right. The last column names who owns the decision or measurement.

| City / campus concept | Contract today | Implementation and evidence | Responsibility |
|---|---|---|---|
| District / building | Component `id`, node location and optional `owns` | [Ownership](../../src/native/model/src/ownership.rs) relates source modules to components. | The architect sets boundaries. Model derives the owner. |
| Land use / building mandate | `responsibilities`, `forbidden_responsibilities` | Compare the work in a module with its owner's mandate. A dependency alone does not prove its purpose. | The component owner explains the work. Reviewers challenge misplaced work. |
| Public service / service desk | Provider `provides`, interface `id`, operations and bindings | [Contract projection](../../src/native/contract/src/node6_grants.rs) connects names to source bindings. | The provider defines the service. An exported symbol alone grants no access. |
| Permitted route / right to use a desk | Consumer `requires.component`, `through`, `rationale` | [Eval](../../src/native/eval/src/requires.rs) compares observed crossings with effective grants. | The consumer justifies the dependency. The architect authorizes it. |
| Public documents / internal records | `types`, interface `uses` and explicit consumer `uses` | [Written sites](../../src/native/eval/src/requires_written.rs) and [symbol evidence](../../src/native/eval/src/requires_uses.rs) identify member access. | The provider defines the data. Carrying a type does not permit access to its fields. |
| Planning restrictions / connection rules | `layer`, `layer_order`, `no_component_cycles` and their scope | Model derives the graph. [Eval](../../src/native/eval/src/cycles.rs) checks the selected cycles. | The architect specifies prohibited relationships. Eval applies the rule as written. |
| Survey perimeter / inspected buildings | `scan` and the selected verification scope | [Collect](../../src/native/collect/.archkeel.json) selects production sources. Collectors record direct external bindings without surveying installed libraries. | Collect owns scope. Discovery can show tests without adding them to verification. |
| Survey record / inspection notes | No list of observed calls in the contract | [FACTS](../../src/native/facts/.archkeel.json) defines identities, sites, evidence and gaps. [Model](../../src/native/model/.archkeel.json) derives relationships. | Language collectors supply evidence. Missing coverage cannot prove absence. |
| Inspection decision / published result | Binding rules and approved premises | [Eval](../../src/native/eval/.archkeel.json) decides. [Report](../../src/native/report/.archkeel.json) publishes the result and supporting evidence. | Studio, CLI and MCP show the same decision. They do not decide again. |

## Walk one dependency: Eval uses Model

1. **Purpose.** Model determines which component owns a module. Eval checks rules. Eval must not implement a second ownership algorithm.
2. **Provider.** [Model](../../src/native/model/.archkeel.json) publishes `claims`, `in_scope` and `owner_of` through `ownership`.
3. **Consumer.** [Eval](../../src/native/eval/.archkeel.json) selects `ownership` as a whole. It selects only specific operations from `topology`.
4. **Source.** Follow `archkeel_model::owner_of` in [Eval's proof code](../../src/native/eval/src/proof.rs) to [Model's implementation](../../src/native/model/src/model.rs).
5. **Counterexample.** Model also publishes `topology.measure_facts`. Eval's current selection does not grant that operation. Publishing it and permitting Eval to use it are separate decisions.
6. **Correction.** If the work belongs in Model, keep it there. If Eval needs a new service, review the interface and the affected consumers. Keep the source site as evidence.

Adding an active, bound operation to `ownership` affects every consumer that selects the whole interface.
Adding one to `topology` does not expand Eval's explicit selection. Review that difference at the provider.
See [named interfaces](decisions/ad-4103-grant-a-named-provider-interface.md) and
[provider member grants](decisions/ad-4105-publish-member-grants-in-a-provider-interface.md).

## How high-level should the contract be?

**Put a fact in the contract when changing it should require an architecture decision.**
Keep enough detail to identify the protected boundary and check it.

| Change | Recommended treatment |
|---|---|
| Move a private helper within the same component, preserving its public commitments | Update the source. Refresh evidence. No architecture edit. |
| Change who owns a responsibility or allow a new dependency | Review the mandate, boundary and affected consumers. |
| Publish a stable data or compatibility guarantee | Specify it once at the provider. Keep a narrower consumer grant where the difference matters. |
| Observe many calls, high fan-in or broad data access | Show the affected components and all sites. A measurement is not a violation without a binding rule. |
| Lose evidence required to check a boundary | Name the gap. Eval cannot issue PASS from the missing evidence. |

**Where the analogy ends.** A road is often bidirectional. A dependency is directed.
Static source evidence does not count live traffic. A reference does not prove a read rather than a write.
A survey gap differs from a measured runtime choice. Neither the analogy nor a responsibility sentence
can replace a checkable rule. Existing explicit grants, conformity checks and runtime rules remain binding
until an authorized decision changes them.
