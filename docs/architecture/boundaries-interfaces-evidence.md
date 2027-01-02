# Boundaries, interfaces and evidence

**What belongs here? Who may use it? What does the source show?**
The contract answers the first two questions. ArchKeel measures the third.
Only Eval decides whether the evidence satisfies a binding rule.

Evidence completeness and architecture conformity are independent. Collectors are not limited by
contract rules. [AD-4406](decisions/ad-4406-measure-deeply-govern-structurally-prove-selectively.md)
permits observation beyond the contract. [AD-4454](decisions/ad-4454-budget-evidence-collection-by-consumer-and-cost.md)
requires a current consumer, a measured cost and a collection stage. Eval uses only
the precision each decision needs.

For implementation and review, start with the [product examples](../../PRODUCT.md)
and [component responsibilities](../../ARCHITECTURE.md). Check the current rule before
using a proposed design as an acceptance criterion.

Use this page as the shared vocabulary for design, implementation and review.
The [authorized contract tree](../../.archkeel.json) owns the decisions. This guide grants no access.
The design recommendations below do not change the grammar or the verdicts.

## One ship, one change

The keel runs along the bottom of a ship and forms part of its structural backbone.
ArchKeel takes its name from that idea: teams need a common structure even when they work on separate parts.

![A ship in section with highlighted connections between the deck and the machinery below.](../assets/archkeel-vessel.webp)

The engine room team replaces a cooling pump. The new pump fits the same connections and meets the
agreed flow and pressure requirements. The team updates the equipment records. The ship’s general
arrangement plan stays the same.

Now suppose the new pump needs a pipe through a watertight bulkhead. The pump may work perfectly.
The new opening still needs review. It changes a boundary that protects another compartment.

That distinction guides an architecture review. A private implementation can change behind a stable
interface. A new dependency across a protected boundary needs a decision. A working system alone
does not prove that the connection was authorized.

| View | Shipbuilding | ArchKeel |
|---|---|---|
| Design | General arrangement plan and specifications for critical connections | The contract states who owns each part and which connections are allowed. |
| Construction | The ship as built, including the actual pipe route | Source code defines the implementation. Model derives relationships from collected facts. |
| Inspection | Survey records, measurements and inaccessible areas | Evidence identifies source sites and coverage gaps. Eval checks the applicable rules. |

Use shipbuilding for the design of one system. Use city planning for a landscape of systems:
districts have different purposes, share infrastructure and depend on routes between them.
Keep technical names in the contract, APIs and diagnostics.

## From the plan to the code

Read each row from left to right. The last column names who owns the decision or measurement.

| Shipbuilding concept | Contract today | Implementation and evidence | Responsibility |
|---|---|---|---|
| Compartment and its bulkheads | Component `id`, node location and optional `owns` | [Ownership](../../src/engine/model/src/ownership.rs) relates source modules to components. | The architect sets boundaries. Model derives the owner. |
| Purpose of a compartment | `responsibilities`, `forbidden_responsibilities` | Compare the work in a module with its owner's mandate. A dependency alone does not prove its purpose. | The component owner explains the work. Reviewers challenge misplaced work. |
| Pump connections | Provider `provides`, interface `id`, operations and bindings | [Contract projection](../../src/engine/contract/src/grammar/grants.rs) connects names to source bindings. | The provider defines the service. An exported symbol alone grants no access. |
| Approved pipe route | Consumer `requires.component`, `through`, `rationale` | [Eval](../../src/engine/eval/src/requires.rs) compares observed crossings with effective grants. | The consumer justifies the dependency. The architect authorizes it. |
| Instrument readings versus internal controls | `types`, interface `uses` and explicit consumer `uses` | [Written sites](../../src/engine/eval/src/requires_written.rs) and [symbol evidence](../../src/engine/eval/src/requires_uses.rs) identify member access. | The provider defines the data. Carrying a type does not permit access to its fields. |
| Decks and routing restrictions | `layer`, `layer_order`, `no_component_cycles` and their scope | Model derives the graph. [Eval](../../src/engine/eval/src/cycles.rs) checks the selected cycles. | The architect specifies prohibited relationships. Eval applies the rule as written. |
| Scope of the survey | `scan` and the selected verification scope | [Collect](../../src/engine/collection/runner/.archkeel.json) selects production sources. Collectors record direct external bindings without surveying installed libraries. | Collect owns scope. Discovery can show tests without adding them to verification. |
| Survey record / inspection notes | No list of observed calls in the contract | [FACTS](../../src/engine/facts/.archkeel.json) defines identities, sites, evidence and gaps. [Model](../../src/engine/model/.archkeel.json) derives relationships. | Language collectors supply evidence. Missing coverage cannot prove absence. |
| Retained survey record | No new permission | [Store](../../src/engine/store/src/schema.rs) persists the Base snapshot and optional Code index. | A saved decision describes the contract and evidence at that time. |
| Inspection decision / published result | Binding rules and approved premises | [Eval](../../src/engine/eval/.archkeel.json) decides. [Report](../../src/engine/report/.archkeel.json) publishes the result and supporting evidence. | Studio, CLI and MCP show the same decision. They do not decide again. |

## What can the inspector conclude?

Consider one rule: a pipe may cross this bulkhead only at an approved connection.

| Verdict | Inspection result |
|---|---|
| **PASS** | The survey covers the required area. Every crossing uses an approved connection. |
| **CONDITIONAL PASS** | The conclusion depends on a specific approved premise. The report identifies it. |
| **FAIL** | The survey shows an unauthorized crossing. One such crossing proves the violation even if other areas remain inaccessible. |
| **UNKNOWN** | No violation is established, but the survey cannot account for part of the route. |

Ten photos of the same opening provide ten pieces of evidence. A second opening is a separate concern.
Keep every source site. Eval determines what the rule counts.

## Walk one dependency: Eval uses Model

1. **Purpose.** Model determines which component owns a module. Eval checks rules. Eval must not implement a second ownership algorithm.
2. **Provider.** [Model](../../src/engine/model/.archkeel.json) publishes `claims`, `in_scope` and `owner_of` through `ownership`.
3. **Consumer.** [Eval](../../src/engine/eval/.archkeel.json) selects `ownership` as a whole. It selects only specific operations from `topology`.
4. **Source.** Follow `archkeel_model::owner_of` in [Eval's proof code](../../src/engine/eval/src/proof.rs) to [Model's implementation](../../src/engine/model/src/model.rs).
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

**Where the analogy ends.** A cooling circuit needs a return pipe. A software dependency cycle may violate a rule.
Static source evidence does not measure live flow. A reference alone does not prove a read rather than a write.
A survey gap differs from a measured runtime choice. Neither the analogy nor a responsibility sentence
can replace a checkable rule. Existing explicit grants, conformity checks and runtime rules remain binding
until an authorized decision changes them.
