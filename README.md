# Studio shown in Studio

The real Studio source (`studio/src`, TypeScript) is the scanned system. Explore mode, a real measured snapshot. No fixture, no mock.
Read-only. Facts only: this is not an acceptance. Pinned evidence store for PR #2470, issue #2474 item 2 (AD-282: not a PR, do not merge).

## Identity (every image carries these in its caption bar)

| Item | Value |
|---|---|
| Source tree | `82ecaadf1d0b06ca123da38f93ef687ad750a913` = `release/5.0` `6e8881267` + Data `df07a77a5` + Studio `a42df19c0` (local merge, no conflict). `origin/studio/react-studio` was at `a42df19c0` when I started and when I finished. |
| Studio head | `a42df19c04ce450333c29748fbcace522f82f6e9` |
| Snapshot | `0489d242…` (Verification) of `studio/archkeel.toml`: `language = "typescript"`, `roots = ["studio/src"]`, contract `studio/architecture-contract.json` (12 components). One part, 66 files. |
| Core | `archkeel-core` sha256 `50b3aec98c82f175e00bdbc6a151b6f1603a1d22a824b0ea0fba922b557dcc24`, engine `archkeel-core 1b668a86c5f1…`. `--check-build-tree native` exits 0 in the worktree. The `publish/t3` core of the earlier run no longer exists. I used the core of the integration worktree through a read-only link. No Rust build. `ARCHKEEL_ALLOW_BUILD` not set (a TypeScript scan needs none). |
| Browser | Chrome, headless, 1440 × 900, dark. The 46 px caption bar is under the 900 px page. Label on every image: **REAL**. |

## Launch times (TypeScript scan, `archkeel studio --config studio/archkeel.toml`)

| Launch | Time |
|---|---|
| Cold (empty cache directory) | **1.56 s** to the JSON line |
| Second launch (cache of the first) | **1.19 s** |
| Phases (from `archkeel validate --timings`, empty cache) | prepare 0.041 s · collect 0.081 s · validate 0.0004 s · evaluate 0.0018 s · render 0.0013 s · **core 0.139 s**; wall 0.38 s for the command |

The remaining part of a Studio launch (about 1.4 s cold) is Python start, snapshot build and publication, and server start. I could not separate it: `studio` refuses `--timings` (`unknown arguments: --timings`; the flag exists for `validate`). The cold and second launch differ by 0.37 s. I did not find which phase saves it.

## Views, what is published, what is missing, who would supply it

| # | View (images) | What it shows (published) | What is MISSING at this boundary | Owner |
|---|---|---|---|---|
| 1 | **System and components** [declared](screenshots/REAL-01-system-and-components.png), [imports](screenshots/REAL-01-system-imports.png), [calls](screenshots/REAL-01-system-calls.png), [interfaces](screenshots/REAL-01-system-interfaces.png) | 12 components in 3 layers (startup 1, presentation 6, foundation 5); 35 declared permitted dependencies drawn (Declared facet: 35 drawn, 113 outside the facet); Imports facet: 70 drawn, 43 not drawn by the publisher, 35 outside the facet; "Outside scope · 117"; "545 underlying relations not drawn by the publisher"; "Incomplete scope" | **Calls:** 0 (the part has `facts.calls = null`; the snapshot holds no `call` relation). **Interfaces:** 0 (the Studio contract declares none). **117 relations** to unresolved imports (react, elkjs, @xyflow, CSS files) are outside the map. There are no system parts: the snapshot has one part. | Collector (calls, import resolution); contract (interfaces) |
| 2 | **Internal structure of `api`** [modules](screenshots/REAL-02-api-internal-modules.png), [imports facet](screenshots/REAL-02b-api-scope-imports-facet.png) | Scope `System / api`: its 3 modules (`studio-api.ts`, `studio-api-source.ts`, `contract-overview.ts`), the 3 layers as outside context, the import relations between them (44 relations in the facet, 18 lines) | Nothing inside a module: **no function, class, type, constant or error element**. The snapshot has 12 component and 66 module elements only (`select kind,count(*) from element group by 1`). | Collector (TypeScript symbols) |
| 3 | **Public surface of `api`** [Inspector](screenshots/REAL-03a-api-inspector-top.png), [declared surface](screenshots/REAL-03b-api-public-surface.png), [modules](screenshots/REAL-03c-api-modules-no-definitions.png) | "Declared public surface (2)": the module names of the `public` list in `studio/architecture-contract.json` (component `STUDIO-API`: `studio-api.ts`, `app/contract-overview.ts`). Source: the contract, not the code. Each name is shown twice, as display name and as raw identity (`…studio-api.ts` and `…studio_x2d_api_x2e_ts`). "Load surface" lists the 3 modules. | "The kind of an exported symbol is not published." After "Load surface" a module reads "Unknown: Coverage is incomplete or not published. Last page loaded." There is **no observed public surface**: no exported symbols, no written visibility. "Declared interfaces provided": empty. **No operation signature** for the component, because it declares no interface. | Collector (symbols, visibility); Publisher (kind of a symbol); contract (interface declarations); Studio presentation (the double name) |
| 4 | **Consumers and dependencies of `api`** [imports](screenshots/REAL-04a-api-observed-imports.png), [import group](screenshots/REAL-04b-api-imports-group.png), [importers](screenshots/REAL-04c-api-observed-importers.png), [declared consumers](screenshots/REAL-04d-api-declared-consumers.png), [evidence](screenshots/REAL-04e-api-evidence-section.png), [relation selected](screenshots/REAL-04f-relation-evidence.png) | Permitted dependencies 2; observed imports 6 on this map (20 sites, listed as `local` and as `resolved`); permitted consumers 4; observed importers 10 (27 sites). Each line names the module pair (`studio-api.ts → studio-model.ts`). The Shared Query API holds the site: `GET /api/v1/relations?element=module:…studio_x2d_api_x2e_ts&direction=out` returns `evidence: studio/src/studio-api.ts:1` and `:3`. | The Inspector rows show the module pair, **not the source location** of the site. Observed calls and callers: none. Every list says "Unknown: Coverage is incomplete or not published." Component-level `import` rows and module-level `import_site` rows both appear (counts double). | Studio presentation (location in the row); Collector (calls); Publisher (coverage) |
| 5 | **Operation signatures and exchanged types** [search `fetchSearch`: no result](screenshots/REAL-07-search-fetchSearch-no-result.png), [module Inspector](screenshots/REAL-05a-module-studio-api-inspector.png) | Search for `fetchSearch`, `StudioItem` and `studio-api` returns "No results" (API: `GET /api/v1/search?text=…` returns no item). The module Inspector says "Exchanged types: Unknown: Member types are not published." | **Everything:** no signature, parameter, return type, error type, type definition or type link (the Rust type links of #2476 have no TypeScript counterpart). The Studio code that draws signatures and links has no data here. | Collector (TypeScript symbols, signatures, types); Publisher (publish them); Shared Query (definition ids and links) |
| 6 | **Source evidence** [Open source](screenshots/REAL-06-open-source-studio-api-ts.png) | "Open source" on a module shows the excerpt of `studio/src/studio-api.ts` inside the Inspector (lines from the indexed source reference). | "Declaration evidence is not published" (no declaration site for a symbol); "0 of 0 indexed call sites have no linked target" (no call facts). | Collector (declaration sites) |
| 7 | **Verification findings** [Rules panel](screenshots/REAL-08-findings-rules.png), [`archkeel validate` result](screenshots/REAL-09-validate-result.png), [data](data/validate-summary.txt) | Verdict **FAIL**. `WINDOWS-ACCEPTED` FAIL with **1** unapproved window: `UNKNOWN-9c9b87c1fa8e4375` "Global write in a scanned module" at `studio/src/app/App.tsx:152`. `STUDIO-FILE-SIZE` PASS. | **Six** rules read UNKNOWN, not four: `FIXED-RUNTIME-LOAD`, `STUDIO-ASSIGNMENT-COMPLETE`, `STUDIO-COMPLETE-REQUIRES`, `STUDIO-INTERFACE-BOUNDARY`, `STUDIO-LAYER-ORDER`, `STUDIO-NO-COMPONENT-CYCLES`. All six: `scope_incomplete`: 58 collection gaps (57 `source_resolution_gap`, 1 `collection_gap`), 117 unresolved imports, "56 gaps leave unknown what the rule reads: the code of every module". The Rules panel shows rule and status only: **no window site, no gap, no link from a rule to its cause**. The site (`App.tsx:152`) is only in the `validate` output. | Studio (show the site and the gaps); Collector (the 57 resolution gaps: packages and CSS) |

Gap causes (57 of 58): `Unresolved module: react` 33, `elkjs` 6, `@xyflow/react` 6, `@xyflow/react/dist/style.css` 3, six local `.css` files. The other: "global access not decided" (the window at `App.tsx:152`).
The gap count does not depend on my read-only `node_modules` link: without `studio/node_modules` the scan reports 57 gaps and the same verdict (`FAIL`, 1 window).

## Problems met

1. `archkeel studio` refuses `--timings`. Phases come from `validate`.
2. The core of the earlier run (`publish/t3`) was gone. I used the integration core after `--check-build-tree` passed.
3. I measured 6 UNKNOWN rules where the order says four.
4. Search finds nothing in a TypeScript snapshot (views 5 and 6 show the absence, not a defect of the page).
5. I could not select a relation by clicking its count label; I selected it by clicking the line (REAL-04f).

## Files

[screenshots/](screenshots/) (21 images) · [data/validate.json](data/validate.json) · [data/validate-summary.txt](data/validate-summary.txt) · [data/timings-validate.json](data/timings-validate.json)

## How this was produced

`git worktree add --detach` of `6e8881267`, merge `df07a77a5`, merge `a42df19c0`; read-only links for `studio/node_modules`, `tools/browser-runtime/node_modules`, `native/target`; `uv run --locked python tools/studio_ui.py`; `archkeel studio --config studio/archkeel.toml --no-open --json --port 18861`; Chrome over the DevTools protocol (`tests/explorer_support.py` helpers); real mouse events; no response changed. My servers were stopped by PID at the end.
