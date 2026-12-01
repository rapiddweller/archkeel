# AD-2250: Grant observed dependencies

**Status.** Accepted. `decided_by: agent`, `approved_by: lead`, 2026-12-01.

## Decision

Grant these component dependencies. Each grant uses the provider public interface. It does not publish an internal name.

| Caller → provider | Reason |
|---|---|
| `core-engine → eval-violation` | Read the typed violation rows to construct the engine frame. |
| `core-hygiene → model-selection` | Read unused allowance rows to report contract hygiene. |
| `eval-rules → model-match` | Read matching and boundary assessment results to build violations. |
| `eval-rules → model-proof` | Read protocol assessment results to build violations. |
| `report-ruling → eval-violation` | Read typed violation details for report explanations. |
| `report-ruling → model-terms` | Read held import reasons and interface gaps for explanations. |

Publish `native.archkeel_rust_collector.modules:Index` for `rs-modules`. Seventeen modules use it for resolution, workspace and frame operations. It is the provider's interface. A replacement view requires more than two hours of caller changes.

The lead approved these seven permissions. The four remaining F1 pairs need code changes and are not part of this decision.
