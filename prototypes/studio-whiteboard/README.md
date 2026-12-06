# ArchKeel Studio whiteboard — isolated prototype

PROTOTYPE. Not production code, not a contract decision, not an acceptance.
It exists to clarify the Studio requirements against the proposed `archkeel-contract-6` grammar.
It changes no production file. Contract v6 is still a review draft (branch `review/contract-minimal`, `068c980f8`).

## Run

```sh
cd prototypes/studio-whiteboard
npm ci
npm run dev      # http://localhost:5173
npm test         # vitest: inputs, type notation, views, writer
npm run build    # tsc + vite build
```

## What it shows

- Four UML views, all derived from the contract tree: **System**, **Components**, **Internal**, **Interface**.
- Containment from directories. Stable ids. Responsibilities, provided interfaces, typed operations,
  data types, grants (`through`, `obligation`, `lifecycle`).
- Interface view: interface cards with full signatures, linked data types (depth 1–4), consumers and providers.
- Editing in the Inspector: responsibilities, layer, lifecycle, interfaces, operations (parameters,
  return, errors, async), data types (record, enumeration, opaque), grants, new and removed components.
- One writer (`src/contract/authoring.ts`). The Inspector and the simulated agent call it.
  It refuses a stale revision and an edit that adds a schema or SM problem.
- Validation with the real review schema (`docs/review/contract-minimal/contract.schema.json`, ajv)
  and a part of the semantic list (SM1, SM2, SM3, SM6, SM8, SM9).
- Changes tab: the draft against the loaded revision (declarations only).
- Export and load of the contract tree as one JSON bundle (path → document).
- States: `declared` and `planned` come from the contract. `observed` and `verified` show "no data":
  the prototype loads no Discovery snapshot and no Eval result, and makes none up.

## Data flow

```mermaid
flowchart LR
  subgraph Inputs
    V6["v6 examples<br/>docs/review/contract-minimal/examples"]
    V5["contract-5 fixture<br/>converted by scripts/convert_v5_fixture.py"]
    Schema["contract.schema.json"]
  end
  V6 --> Files["ContractFiles<br/>(path → .archkeel.json)"]
  V5 --> Files
  Files --> Tree["buildTree<br/>containment derived"]
  Tree --> Project["project()<br/>System · Components · Internal · Interface"]
  Project --> ELK["ELK layout"] --> RF["React Flow board"]
  Tree --> Inspector
  Inspector -- "typed Edit + revision" --> Writer["authoring.apply"]
  Agent["Agent panel (simulated MCP)"] -- "typed Edit + revision" --> Writer
  Writer -- "validate" --> Schema
  Writer --> Files
  Layout[".archkeel.layout.json"] -. "positions only" .-> ELK
  Files --> Bundle["Export / Load bundle"]
```

## Inputs

| Workspace | Source | Status |
|---|---|---|
| ArchKeel system | `fixtures/archkeel-target` @ `28f1e5f10` (PR #2470), converted to v6 | Illustrative. `public` names became operations without signatures. The Eval interface is typed after the example in the 5.0 goal document. |
| MapPage | `examples/map-page/valid` @ `068c980f8` | Real v6 example, read in place |
| Minimal Core | `examples/minimal/valid` @ `068c980f8` | Real v6 example, read in place |

## Library decision (AD-3245 questions)

- React Flow 12.10.0 and elkjs 0.12.0: the versions of the Studio PR. They place and draw the cards. No own layout code.
- ajv 8: validates against the generated review schema. No own structural validator.
- Vite and Vitest: dev server and tests for the prototype only. Production Studio uses esbuild.

## Not done, open points

- No Discovery or Eval data, so no as-is versus to-be diff of observed facts. The Changes tab compares declarations only.
  An observed overlay needs the Shared Query snapshot (PR #2476).
- MCP is simulated in the browser. A real MCP client would call the same typed edits on the shared writer (5.0 goal, AC-02).
- Layout location is ambiguous in the review: the example puts sibling positions in `native/core/.archkeel.layout.json`.
  The prototype reads all layout files and writes positions to the layout file of the view scope.
  Only top-level component cards of System and Components keep their position.
- The semantic checks are a prototype aid, not Core. SM7, SM10–SM19 are not checked.
- The four concept images were not available in this session; the views follow the HTML mockup and the 5.0 goal.
- `uses` (members of a provider type) is shown, not edited. Enumeration variants with fields are shown, not edited.
