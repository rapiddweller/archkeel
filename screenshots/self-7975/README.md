# Studio on ArchKeel's own architecture

These screenshots show Studio on a real Verification artifact of ArchKeel itself.
They are not a Target contract. They are not architecture acceptance or release approval.

## Artifact

| Item | Value |
| --- | --- |
| Command | `archkeel studio --config docs/architecture/architecture-system.json --no-open` |
| Source | `release/5.0` `7975e3fcd` plus two client commits `b042b610f` and `2f0551235`. The images were taken at `b042b610f`. `2f0551235` only narrows the check. Every live reply of this artifact was checked again and still passes. |
| Snapshot | `3e3dabd5…66d2d16-64e7f718…` |
| Kind | Verification of the system contract `archkeel-system-contract-1` |
| Verdict | `FAIL` (the verdict comes from Core; Studio only shows it) |
| Coverage | incomplete and truncated: 4 gaps |
| Scope | 113 components, 725 modules, 563 edges, 455 `requires` |
| Parts | shell (python, 59 files), core (rust, 624), studio (ts, 22), report-explorer (ts, 20) |
| Renderer | the legacy DOM/SVG renderer. The React Flow renderer draws a Target only. |

Browser: Chromium of the OpenCode desktop app, 2000×1400. The images are not edited.

## What the images show

| Level | Image | Result |
| --- | --- | --- |
| 0 | `00-before-fix…` | FAIL. Studio refused ArchKeel's own system map: "Invalid map reply". |
| 1 System | `01-…` | Works. Four parts and the declared Core frame interface. |
| 2 Components | `02-…`, `03-…` | Works. Rust core: 10 layers, 75 components. A card shows a count ("86 public"), not a name list. |
| 2 Observed | `05-…` | Works. The Calls facet shows observed calls apart from declared `requires`. |
| 3 Internals | `06-…`, `07-…`, `08-…` | Works by drill-down: component, module, class. |
| 4 Operations | `09-…` | Partly. The real signature is shown. No callers are linked. |

## Findings from this run

1. **Fixed here.** The client accepted only `"observed"` as edge provenance. A declared interface edge carries a provenance record. The system map failed on it. Fix: `b042b610f`. The review then narrowed it to declared interface edges: `2f0551235`. Both have tests.
2. **Open: the Inspector prints the public surface as one flat list** (`04-…`). `model` shows 86 names, `core-*` and others show more. The list has no search, no kind, no signature, no consumers and no grouping. This is the main gap for the question "can an architect simplify Core's interfaces".
3. **Open: no published fact links a declared public name to its definition.** `native.archkeel_model:Cause` is a re-export. The definition is `native.archkeel_model.causes.Cause`. Matching them by name would be string guessing. Core or FACTS must publish the link first.
4. **Open: callers of a public operation are not available.** `Held.collect` shows "No indexed connections". Rust call resolution covers direct calls to local functions only.
5. **Open: the `model` component is only the crate root** (`06-…`: `lib.rs` and `Cargo.toml`). Its internals live in sibling components such as `model-terms`.
6. **Not shown:** the React Flow renderer on this artifact, directory Contract authoring, MCP and human editing of one Contract, observed-versus-intended Diff.

## Not done

- No full self-check on the exact commit.
- No directory Contract for ArchKeel. The native Contract `native/architecture-contract.json` (75 components, 1,204 public names, 353 `requires`) is still a single file that the directory reader cannot read.
