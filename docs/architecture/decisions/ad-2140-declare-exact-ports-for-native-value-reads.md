# AD-2140: Declare exact ports for native value reads

**Status.** Accepted. `decided_by: agent`, `approved_by: lead` for each grant.

## Decision

Add these 13 exact grants for the 15 selected calls. Keep the existing `requires`
entries and rules. The contract stores `decided_by`; this decision records the
approval. Paths in the last column are relative to `native/`.

| Caller component | Publisher | Exact port | Selected calls |
|---|---|---|---|
| `core-baseline` | `model` | `native.archkeel_model:Import` | `core/src/baseline_frame.rs:131` — `Import::symbol` |
| `core-frame` | `report` | `native.archkeel_report:RuleReasons` | `core/src/dual_run.rs:326` — `RuleReasons::is_empty` |
| `core-frame` | `report` | `native.archkeel_report:Ruling` | `core/src/frame_parts.rs:357` — `Ruling::frame` |
| `core-frame` | `report` | `native.archkeel_report:EngineFrame` | `core/src/frame_parts.rs:359` — `EngineFrame::into_bytes` |
| `core-hygiene` | `model` | `native.archkeel_model:Module` | `core/src/hygiene.rs:358` — `Module::name` |
| `core-engine` | `model` | `native.archkeel_model:Module` | `core/src/topology_projection.rs:288` — `Module::name` |
| `eval-rules` | `model` | `native.archkeel_model:ComponentCycle` | `eval/src/cycles.rs:30` — `ComponentCycle::members` |
| `eval-rules` | `model` | `native.archkeel_model:Module` | `eval/src/external.rs:79` — `Module::name` |
| `model-run` | `model-graph` | `native.archkeel_model.modules:Module` | `model/src/model.rs:256` — `Module::blank`; `model/src/proof.rs:184` and `model/src/tree.rs:186` — `Module::name` |
| `model-selection` | `model-graph` | `native.archkeel_model.modules:Module` | `model/src/pair_gaps.rs:193` — `Module::name` |
| `report-ruling` | `model` | `native.archkeel_model:Scoped` | `report/src/explain.rs:171` — `Scoped::ids` |
| `report-ruling` | `model` | `native.archkeel_model:Direction` | `report/src/explain.rs:239` — `Direction::word` |
| `report-ruling` | `model` | `native.archkeel_model:UmlDeclared` | `report/src/ruling_rows.rs:351` — `UmlDeclared::counts` |

The calls read a type returned by an approved facade. `ComponentCycle` is the
matcher's result. `EngineFrame` is the handoff in AD-388: only the ruling makes
the frame, and the core writes its bytes.

Re-export `ComponentCycle`, `Direction`, and `Scoped` at the model root.
Re-export `EngineFrame` at the report root. Each name has one cross-crate
publication under AD-608.

| Exact internal public entry | Rationale |
|---|---|
| `native.archkeel_model.component_cycles:ComponentCycle` | The crate-root re-export crosses into `model-match`, which owns the cycle result. |
| `native.archkeel_model.sides:Direction` | The crate-root re-export crosses into `model-selection`, which owns the rule direction. |
| `native.archkeel_model.gap_class:Scoped` | The model root uses this exact existing entry in `model-terms` to publish `Scoped` directly. |

Keep the existing internal public entries for `gap_class:Scoped` and
`engine_frame:EngineFrame`. The owner approved the direct `Scoped` route.
The defining modules stay private to their Rust crates.

## Evidence

The [#2425 frame](https://github.com/rapiddweller/archkeel/actions/runs/46512331983)
has the physical edges at these call sites. AD-2080 still requires an exact
written route before a compiler-selected dot call can close its named hold.
This decision grants only the listed types and keeps the call and execution rules.

A scoped replay on `c9ebb560e` writes the exact type paths at the 15 existing
calls in a scratch copy. `cargo check` accepts the calls. Removing the 13
grants gives 15 requires violations. With the grants, there are zero violations
and requires stays `UNKNOWN`. The 4,283 linked window IDs are identical.
The production calls keep their dot form.
