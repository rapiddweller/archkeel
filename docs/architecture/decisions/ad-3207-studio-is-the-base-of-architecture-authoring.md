# AD-3207 Studio is the base of Architecture Authoring (design note, not built)

**Decision.** Authoring grows from the existing Studio. It adds no second
viewer, no second layout and no second architecture semantic. Studio presents.
The authoring operations of Slice 3 validate and write. Studio sends a typed
request with the expected revision and shows the reply. It never decides.

**Minimal interactions and what each one reuses.**

| Interaction | Studio part that it reuses | Missing |
|---|---|---|
| Add component | Tile (`planned` style), band layout, structure tree, inspector | Create button, name field, write operation, new tile appears after reply |
| Edit responsibilities and forbidden responsibilities | Selection (`select`), inspector (`details`) | Text fields in the inspector, per-field refusal text |
| Define public interfaces | Port group on the tile, ports list in the inspector | Add and remove a name, check against the declared module |
| Connect a dependency | Facet Declared, edge layer, `showEvidence` | Connect gesture (drag or two clicks), keyboard path, cycle refusal text |
| Validate | Counter line, relation list, notice row | Typed `validate` operation, list of refusals with a path to the element |
| Apply | Banner with the contract revision | Apply button, stale-revision refusal, new revision after reply |

**Shared with the Report.** The page tokens (`/report.css`), the readable
names (`core_words.readable`) and the Shared Query operations. The ELK bundle,
`report-layout.js` and `report-placement.js` are served to Studio but the band
layout does not call them. Authoring does not need them either.

**What stays out.** Layout preference is presentation data and is never policy.
Move and delete wait for the write protection of the Slice 3 plan. The HTTP
API of Studio is read only. Authoring adds typed write operations to the same
server and to MCP. It adds no generic dispatcher.

**Missing in Studio before authoring starts.** An edit mode that can be left.
A draft state with the base revision. A refusal view. A test that Studio and MCP
show the same revision after one write.

**Reason.** Selection, inspector, layout, facets and the artifact banner
already carry a Target without a scan. Authoring adds input to them and keeps
one source of truth for meaning.
