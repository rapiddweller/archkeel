# Rust boundary Core → Eval in Studio, checked against the nine criteria

Real ArchKeel, measured snapshot, Explore mode. No fixture, no mock. Facts only; this is not an acceptance. Pinned evidence store for issue #2474 (AD-282: not a PR).

## Identity (also in the caption bar of each image)

| Item | Value |
|---|---|
| Source tree | `9d17fe989b98a3d7bbf3d0225f1f28d4a3e83051` = `release/5.0` `65896d117` + Data `22f9ef493` + Studio `28f1e5f10` (local merge, no conflict). The Studio head was `28f1e5f10` as ordered; Data and release did not move. |
| Snapshot | `00696e81…` (Verification) of `docs/architecture/architecture-system.json`; coverage incomplete (1,491 + 58 collection gaps) |
| Contract revision | **not published** for a Verification snapshot. The frame holds the contract digest `fddfac7d…` only. |
| Source commit | **not provable from the snapshot**: `analysis` holds the root path; `coverage.parts[]` has no `git_head`. The commit above is from my worktree, not from Studio. |
| Core | `archkeel-core` sha256 `dc920fc2cd3329dc7a08259d0ddeaf08b319b1662f87b13b9beba39a8af3420d` (tree `22f9ef493`); `--check-build-tree native` exits 0 here; no Rust build |
| Browser | Chrome 1440 × 900, dark, 66 px caption bar under the page |

## Cold scan time

**14,624 s (4 h 04 min)** from the command to the JSON line, with `ARCHKEEL_ALLOW_BUILD=1`, `SLOT_CLASS=diagnostic`. Phases: about 3 h 35 min waiting for a diagnostic build slot (11:45 → 15:20, machine load about 20); then **29 min** of compiler work (15:20 → 15:49: `cargo check` of the workspace with the facts driver). The ordered 20 min matches the compiler phase only.

## Chosen function and why

**`archkeel_eval::decide_run`** (`native/eval/src/run.rs:173`). Core calls it at `native/core/src/rules.rs:109`. It has only a lifetime parameter (`'m`), no type parameter. Published record: 5 parameters, a return type and an error type (`Option<RunGap>`), `Signature complete: yes`, 7 type links, 0 "no compiler evidence".
Other Eval operations that Core calls, measured the same way:

| Function | Core call site | Links / unproven | Note |
|---|---|---|---|
| `decide_run` | `rules.rs:109` | 7 / 0 | **chosen** |
| `evaluate_verification` | `rules.rs:81` | 6 / 1 | |
| `decide_reach` | `engine.rs:297` | 2 / 2 | `Contract` and `Facts` read "definition not in scan" (they live in other crates) |
| `evaluate_tree` | none found in Core | 2 / 0 | |
| `static_serving` | `engine.rs:324,329` | 0 / 1 | |
| `decide_system` (generic `T`) | `native/core/src/system.rs:58` | 1 / 2 | the generic case |

Note on the hint: in this build `decide_system` shows "(hidden generic binder)" for `T` and `impl IntoIterator<…>`, not "(no compiler evidence)"; `SystemOutcome` is a link. See [R04b](screenshots/R04b-decide_system-generic-no-compiler-evidence.png). The text "no compiler evidence" is the one of the Studio owner's record (control 4 below).

## Checklist (the nine criteria)

| # | Criterion | Verdict | Evidence and reason |
|---|---|---|---|
| 1 | Current integrated commit and snapshot visible | **partly met** | Snapshot id is in the Studio header ("Verification · snapshot 00696e81", [R04a](screenshots/R04a-decide_run-signature.png)); "Incomplete scope" is visible. The **source commit and the contract revision are not visible in Studio and not in the snapshot.** The commit in this gallery is my caption, not Studio output. |
| 2 | Real implementation, no fixture or mock | **met** | Measured snapshot of this tree; every record has a source line (`run.rs:173`). The fixture is not used. |
| 3 | Readable component names, sensible use of space | **not met** | Rust core map: card text is about 8 px and the layer frames overlap ([R08 declared](screenshots/R08-rust-core-declared.png), [imports](screenshots/R08-rust-core-imports.png)); the system view fills about a third of the canvas ([R01](screenshots/R01-system.png)); after a search, the map stays at System while the Inspector shows `decide_run` ([R04a](screenshots/R04a-decide_run-signature.png)). Names in the tree and Inspector are readable. |
| 4 | UML-conformant provided and required interfaces | **not met (cannot be met with real data)** | The real contract declares no interface (system document: one interface, `core-frame-protocol` shell → core; no `declared_uml`). Design mode is disabled for a measured snapshot: "Design edits a Target contract tree. Start Studio with --target." ([R09](screenshots/R09-design-mode-disabled-reason.png)). I draw **no** ball-and-socket and do not use the fixture. What exists: the Interfaces facet at system scope draws the one declared interface as a dashed line ([R01 interfaces](screenshots/R01-system-interfaces.png)); at `Rust core` it reads "0 relations in this facet … 1 not drawn" ([R08 interfaces](screenshots/R08-rust-core-interfaces.png)). |
| 5 | Complete operation signatures | **partly met** | `decide_run`: all 5 parameters, return, error type, "Signature complete: yes" ([R04a](screenshots/R04a-decide_run-signature.png)). Standard-library types (`Result`, `Option`, `BTreeMap`, `String`, `bool`) read "external, no source in scan" without link. `decide_reach`: `Contract`, `Facts` "definition not in scan" ([R04c](screenshots/R04c-decide_reach-partial-links.png)). `decide_system`: generic binder ([R04b](screenshots/R04b-decide_system-generic-no-compiler-evidence.png)). The signature is measured; no declared signature exists to compare. |
| 6 | Linked data types with inspectable fields | **partly met** | Links work and open the definition: enum [`RunGap`](screenshots/R05a-RunGap-enum-variants.png) (variants Scope, Rule, NotPass), enum [`Reason`](screenshots/R05b-Reason-enum-variants.png) (12 variants), struct [`ModelTree`](screenshots/R05c-ModelTree-class-no-fields.png) and struct [`Evaluated`](screenshots/R05d-Evaluated-class-no-fields.png). **Struct fields are not published** (`property_names` absent), and Studio does not say so; "Used by" reads "Unknown: type uses are not published". |
| 7 | Provider, consumers and source evidence reachable | **partly met** | Provider: component `eval` ([R02b](screenshots/R02b-component-eval-inspector.png)), its declared public surface of 45 names ([R03b](screenshots/R03b-eval-declared-surface.png)) and modules ([R03a](screenshots/R03a-eval-observed-surface.png)). Source: "Open source" on `decide_run` opens the excerpt ([R07](screenshots/R07-decide_run-open-source.png)). **Consumers are not reachable:** "Observed callers" of `decide_run` is empty ([R06a](screenshots/R06a-decide_run-observed-callers.png)). The collector did record the Core call: relation `call`, expression `archkeel_eval::decide_run`, `unresolved`, evidence `native/core/src/rules.rs:109` (API `relations?element=…ruling&direction=out`). The Inspector of the caller `ruling` shows 45 rows "→ unresolved target · Call" **without expression and without location** ([R06b](screenshots/R06b-core-ruling-observed-calls-unresolved.png)) and says "Rust call resolution covers direct calls to local functions only." |
| 8 | Declared and observed architecture distinguishable | **partly met** | Facets Declared (permitted dependencies, dashed) and Imports/Calls (observed) are separate, with the legend and "declared" / "observed, static" labels ([R08 declared](screenshots/R08-rust-core-declared.png), [imports](screenshots/R08-rust-core-imports.png), [calls](screenshots/R08-rust-core-calls.png)). The interface level cannot be shown: nothing is declared (criterion 4). |
| 9 | PASS, FAIL and UNKNOWN with real evidence | **partly met** | The Rules panel lists PASS, UNKNOWN and FAIL per rule with reasons ([R10](screenshots/R10-findings-rules.png); 63 rules; verdict FAIL). It shows **no violation site or evidence**, and it labels the result "stale" without a reason. The four Studio-owner controls pass (below). |

Four controls of `tests/test_explorer_rust_boundary_controls.py` at Studio head `28f1e5f10`: **4 passed in 20 s** on this tree (`ARCHKEEL_REQUIRE_PREBUILT=1 … pytest tests/test_explorer_rust_boundary_controls.py`).
1. Valid signature links its types and gives no verdict — uses a **synthetic** record with evidence that the test builds; it is not a real scan result.
2. Unauthorized access reads UNKNOWN while no call graph is published — real record; "Unknown: Rust call resolution covers direct calls to local functions only."
3. Signature drift cannot show while only the measured signature exists — real record.
4. Missing compiler evidence is shown and never passed — real record of `decide_system`. In my scan the same function reads "(hidden generic binder)" (see above).
These controls support criterion 9 (no PASS appears without evidence). They do not show a declared-vs-measured comparison; none exists.

## Differences against the target pictures

| Target | In Studio now | Difference |
|---|---|---|
| `4.png` UML: «component» boxes with large names, ball-and-socket, «interface» box with the full signature, «datatype» box with fields, dashed dependency | Component cards (about 8 px text on the Rust core map), dashed dependency lines, an Inspector with the signature as text and links | No socket/ball and no interface box (no declared interface). No datatype box and no fields. Card size and label size are far below the target; the system view is small and empty; edges are dashed with a label (target: label above the ball). Direction: the one declared interface edge points shell → core with an arrow; the target uses ball (provider) and socket (consumer). Drilldown: links open a definition page with "Back to decide_run"; the target note "6 of 20 fields, more by drilldown" has no counterpart because no field is published. |
| `2.png` minimal contract: Component (identity, responsibilities, forbidden), Interfaces (provided, required, operations and bindings), Constraints (allowed dependencies/operations, rules), Contract types (type references, fields, results and errors) | Inspector: responsibilities and forbidden responsibilities, permitted dependencies, declared public surface (names only), observed imports/calls | Present: component part, allowed dependencies, rules (Rules panel). Missing: interfaces with operations and bindings, allowed operations, contract types with fields and constraints. Results and errors exist only as the measured error type of one signature. |
| `1.png` Studio target: Discovery / Contract / Verification → Architecture Client → Workspace → typed view model → Whiteboard + Inspector | One React application with those parts (`studio/architecture.md`) | In this run only the Verification artifact is open; Contract (Design) is disabled for a measured snapshot. |
| Mock `ArchKeel_Studio_UML_Whiteboard.html` | Design tools disabled; no ball-and-socket for a measured snapshot | The mock draws a declared interface for a Target; the real snapshot has none. |

## Correction requests

**Studio owner (no workaround; file, behaviour, expected)**

| # | File | Behaviour now | Expected |
|---|---|---|---|
| S1 | `studio/src/inspector/Relations.tsx` (relation rows) | An unresolved call row reads "ruling → unresolved target · Call", 45 times, with no expression and no location. | Show the published `expression` (`archkeel_eval::decide_run`) and the evidence `native/core/src/rules.rs:109` on each row. The API reply already holds both. |
| S2 | `studio/src/app/workspace.ts` / `Search.tsx` | Selecting a search result keeps the map at System. | Move the scope to the owner of the result, or mark it on the map. |
| S3 | `studio/src/whiteboard/layout.ts`, `nodes.tsx` | Card text is about 8 px on the Rust core map; layer frames overlap; the system view uses about a third of the canvas. | Readable names (target: label size of `4.png`), no overlap, fit to the canvas. |
| S4 | `studio/src/inspector/Surface.tsx` / type page | A struct page lists no fields and does not say fields are missing. | Show "Fields: not published" (as the enum shows "Variants"). |
| S5 | `studio/src/app/RulesPanel.tsx` | Rule and status only; "stale" with no reason. | Show the violation site and gap per rule, and the reason for "stale". |
| S6 | Header / Workspace | No source commit or contract revision. | Show "Source commit: not published" and "Contract revision: not published" until the publisher supplies them. |

**Collector (Rust):** resolve a call by path to a definition in another workspace crate (`archkeel_eval::decide_run`), or publish the candidate; publish struct fields; handle generic parameters.
**Publisher / Shared Query:** publish the source commit and a contract revision in the snapshot identity; link an unresolved call to its candidate definition; publish struct fields and type uses ("Used by").
**Contract (slices S1–S3) and `declared_uml`:** declare Eval's interfaces (provided and required, with operations and types). Without them criteria 4 and 8 cannot be met with real data.

## Not met with real data, and the missing capability

- **Criterion 4 (and the interface half of 8):** a declared interface (`declared_uml` and an interface declaration in the contract). Owner: Contract slices S1–S3.
- **Criterion 6 (fields):** published struct fields. Owner: Collector and Publisher.
- **Criterion 7 (consumers):** a resolved cross-crate call or a candidate link from `rules.rs:109` to `decide_run`. Owner: Collector and Shared Query.

## Files

[screenshots/](screenshots/) (25 images, all REAL) · [data/scan.log](data/scan.log)

## How this was produced

`git worktree add --detach` of `65896d117`, merge `22f9ef493`, merge `28f1e5f10`; read-only links for `node_modules` (studio, browser-runtime) and `native/target` (core of `publish/t1`); `uv run --locked python tools/studio_ui.py`; `archkeel studio --config docs/architecture/architecture-system.json --no-open --json --port 18871` with `ARCHKEEL_ALLOW_BUILD=1` through `with-build-slot.sh`; Chrome over the DevTools protocol; no response changed. Earlier worktrees were not deleted.
