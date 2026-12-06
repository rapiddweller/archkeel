# PROPOSAL-FOR-APPROVAL: contract grammar `archkeel-contract-6` (revision 6)

REVIEW ONLY. Not for merge. No production code, grammar, Studio or setting changes; production implementation needs your explicit approval and stays on hold. Details: `CONTRACT-MINIMAL.md`, `ENFORCEMENT-MATRIX.md`, `REMAINING-DECISIONS.md`.

## 1. Final field inventory (marker 6, a breaking change)

Enforcement: S structural (Rust reader, schema generated from it) · M semantic (SM1 to SM17, reference model; product: Core) · C Core with collected facts · E Eval (not built). Core reads none of it today.

| Field | Purpose | Owner | Consumer | Required | Enforcement |
|---|---|---|---|---|---|
| `schema` `id` `responsibilities` | marker, slug id (not tied to the folder), duties | author | Core, all references | required | S, M |
| `forbidden_responsibilities` `decided_by` | free-text limits; role word (a record, not proof) | author | display | optional | S; not enforced |
| `layer` | layer name | author | `layer_order` | optional | S, M |
| `lifecycle: planned` | declared, not yet in code; one declaration, one state | author | `component.rs:57-65` | optional | S, M |
| `provides[]` operation | `name`, `signature` (both keys or none), `errors`, `binding`, `lifecycle`, `async` | provider | consumers, Eval | `name` | S, M, C |
| `types[]` | `record` / `enumeration` (values may carry typed fields) / `opaque`; `binding`, `lifecycle` | provider | consumers | optional | S, M |
| `methods[]` of a type | **the operation model again** (same fields, `async` included) | provider | consumers named in `uses` | optional | S, M |
| `constants[]` `modules[]` | authorized values; whole-module ports | provider | consumers | optional | S, M, C |
| `requires[]` (one per provider) | `through` (operations; `[]` = type-only), `modules` (ports), `uses` (`{type, members}`), `rationale` | consumer | Eval, Studio | optional | S, M, E |
| `required_interfaces[]` | a need; grants nothing | consumer | SM5, SM16 | optional | S, M |
| `scan` | language, roots, namespace (any string), tsconfig. **Root only, one language** | author | collector | optional | S |
| `rules[]` `declarations` | 13 kinds, typed; window approvals, premises, budgets | author | Eval | optional (root) | S |
| `.archkeel.layout.json` | box positions | Studio | Studio | optional | S, M |

- **Access.** A grant lets a consumer name and pass the provider's types and authorizes **no member** unless `uses` lists it. `through` narrows operations only. **A port never bypasses a restricted `through`**: under `through`, a module port is open only if the grant lists it in `modules`.
- **Identities.** Authorization identity (Git review) = canonical content + relative paths + directory ownership; layout is **outside** it. Document revision (stale-edit check) = every byte, layout files **inside**. A moved node or a renamed folder changes the first; a box position changes only the second.

## 2. Minimal validated JSON: Root, Core, Eval, Report (slice of `examples/minimal`)

Slice of one verdict flow and one shape flow. The full file keeps all 27 Report-facing Eval types and 27 `uses` entries; no declaration is dropped because the code still couples to them. **CURRENT** (checked against `a2deb2e0b`) except `verify`: **PROPOSED** (`planned`). `decide_system` is generic in Rust: the declared form is one instantiation, so the comparison reports a **GAP** (UNKNOWN from Eval), not a match.
```json
{
 "schema": "archkeel-contract-6",
 "id": "archkeel",
 "responsibilities": ["Check the architecture of a repository."],
 "scan": {"language": "rust", "roots": ["native"], "namespace": "native"},
 "rules": [{
   "id": "REQ-COMPLETE",
   "kind": "complete_requires",
   "rationale": "A component uses another only where requires says so.",
   "provenance": ["docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md"],
   "decided_by": "architect"}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "core",
 "responsibilities": ["Run one request."],
 "requires": [{
   "component": "eval",
   "rationale": "Fold the part verdicts into the system verdict.",
   "through": ["verification.decide_system"],
   "uses": [{"type": "Conformity", "members": ["Unknown"]}, {"type": "SystemOutcome", "members": ["status"]}]}],
 "required_interfaces": [{"provider": "eval", "interface": "verification", "operations": ["decide_system"], "rationale": "The run needs the system verdict."}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "eval",
 "responsibilities": ["Decide the verdict of each rule and of the run."],
 "requires": [{"component": "contract", "rationale": "Read the typed rules."}],
 "provides": [{
   "id": "verification",
   "operations": [{
     "name": "decide_system",
     "signature": {"parameters": [{"name": "parts", "type": {"list": {"tuple": [{"optional": "Conformity"}, {"optional": {"result": ["unit", "text"]}}]}}}], "returns": "SystemOutcome"}},
    {"name": "verify", "lifecycle": "planned"}]},
  {"id": "rules", "operations": [{"name": "shape", "signature": {"parameters": [{"name": "contract", "type": "contract.Contract"}, {"name": "rule", "type": "contract.Rule"}], "returns": "Shape"}}]}],
 "types": [{"kind": "enumeration", "name": "Conformity", "values": ["Pass", "ConditionalPass", "Unknown", "Fail"]},
  {
   "kind": "record",
   "name": "SystemOutcome",
   "fields": [{"name": "status", "type": "Conformity"}, {"name": "parts", "type": {"list": "Conformity"}}, {"name": "scope", "type": {"optional": {"result": ["unit", "text"]}}}]},
  {
   "kind": "record",
   "name": "Shape",
   "fields": [{"name": "kind", "type": "contract.RuleKind"}, {"name": "direction", "type": "Direction"}, {"name": "source", "type": {"list": "text"}}, {"name": "target", "type": {"list": "text"}}]},
  {"kind": "opaque", "name": "Direction"},
  {"kind": "opaque", "name": "Evaluated"},
  {"kind": "opaque", "name": "RunGap"}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "report",
 "responsibilities": ["Render the ruling."],
 "requires": [{"component": "eval", "rationale": "Draw the shape of a rule.", "through": ["rules.shape"], "uses": [{"type": "Shape", "members": ["kind", "direction", "source", "target"]}]},
  {"component": "contract", "rationale": "Name the rule kind of a shape. A type-only grant: no operation is reachable.", "through": []}],
 "required_interfaces": [{"provider": "eval", "interface": "rules", "operations": ["shape"], "rationale": "The report draws the shape of a rule."}]}
```
- **Type-only grant:** `report` holds `contract` with `"through": []`: it can name `contract` types and reach no operation. Valid here; negative SV26: `through: []` on the `eval` grant while the need names `shape` → SM5.
- Neither consumer may call `Evaluated.into_parts` or any method not listed in `uses`.

## 3. Studio example: Studio over HTTP to the Python shell

Four named things: **`studio-api`** = browser client `studio/src/studio-api.ts`; **`shell-http`** = Python server `src/archkeel/cli/core_explorer_http.py`; **`shared-query`** = `src/archkeel/explorer_queries.py`; **`studio-shell`** = the internal Studio folder `studio/src/shell` (not the Python shell). In the composition, `studio` (TypeScript) and `shell` (Python) are two **parts** with their own `scan` (`architecture-system.json:5-75`); a node cannot mix languages. The edge is a system interface (`architecture-system.json:76-84`; Studio→shell is not declared today) and is **not measured as an import**: it stays a coverage gap. This tree is an illustrative union.
```json
{
 "schema": "archkeel-contract-6",
 "id": "studio-api",
 "responsibilities": ["Call the Python shell over HTTP (studio/src/studio-api.ts)."],
 "layer": "foundation",
 "requires": [{"component": "shell-http", "rationale": "Send each Studio query to the Python server.", "through": ["http.api_request"]}],
 "required_interfaces": [{"provider": "shell-http", "interface": "http", "operations": ["api_request"], "rationale": "Studio reads every page through GET /api/v1/{operation}."}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "shell-http",
 "responsibilities": ["Serve the published snapshot to Studio over HTTP (src/archkeel/cli/core_explorer_http.py)."],
 "layer": "presentation",
 "provides": [{
   "id": "http",
   "operations": [{
     "name": "api_request",
     "async": true,
     "signature": {"parameters": [{"name": "operation", "type": "text"}, {"name": "args", "type": {"map": ["text", {"optional": "text"}]}}], "returns": {"result": ["shared-query.Row", "text"]}}}]}],
 "requires": [{"component": "shared-query", "rationale": "Answer one bounded query.", "through": ["query.query"]}, {"component": "explorer-store", "rationale": "Name the snapshot identity."}],
 "required_interfaces": [{"provider": "shared-query", "interface": "query", "operations": ["query"], "rationale": "Each route calls the shared query."}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "shared-query",
 "responsibilities": ["Serve one bounded operation against a published database (src/archkeel/explorer_queries.py)."],
 "layer": "foundation",
 "provides": [{
   "id": "query",
   "operations": [{
     "name": "query",
     "binding": "archkeel.explorer_queries:query",
     "signature": {
      "parameters": [{"name": "path", "type": "text"},
       {"name": "root", "type": "text"},
       {"name": "operation", "type": "text"},
       {"name": "args", "type": "Row"},
       {"name": "current", "type": {"optional": "explorer-store.SnapshotIdentity"}},
       {"name": "map_pages", "type": {"optional": "MapScopePages"}}],
      "returns": "Row"}}]}],
 "types": [{"kind": "opaque", "name": "Row", "binding": "archkeel.explorer_queries:Row"}, {"kind": "opaque", "name": "MapScopePages", "binding": "archkeel.explorer_map:MapScopePages"}],
 "requires": [{"component": "explorer-store", "rationale": "Name the snapshot identity."}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "studio-shell",
 "responsibilities": ["Compose the architecture tree, the canvas, the inspector and the scope bar (studio/src/shell)."],
 "layer": "presentation",
 "modules": ["studio.studio.src.shell.ArchitectureTree_x2e_tsx", "studio.studio.src.shell.DesignCanvas_x2e_tsx"],
 "provides": [{
   "id": "scope",
   "operations": [{
     "name": "useDesignScope",
     "binding": "studio.studio.src.shell.use_x2d_design_x2d_scope_x2e_ts:useDesignScope",
     "signature": {"parameters": [{"name": "workspace", "type": "workspace.Workspace"}], "returns": "DesignScope"}}]}],
 "types": [{"kind": "opaque", "name": "DesignScope"}],
 "requires": [{
   "component": "design-interface",
   "rationale": "Derive the interface id of a provider.",
   "through": ["interface.derivedInterfaceId"],
   "modules": ["studio.studio.src.design.declared_x2d_interface_x2e_ts"]},
  {"component": "workspace", "rationale": "Read the workspace that the scope is built from."},
  {"component": "report-placement", "rationale": "Lay out the graph with the Report placement library.", "through": ["layout.layout"]}],
 "required_interfaces": [{"provider": "design-interface", "interface": "interface", "operations": ["derivedInterfaceId"], "rationale": "The canvas names the derived interface of a provider."},
  {"provider": "design-interface", "modules": ["studio.studio.src.design.declared_x2d_interface_x2e_ts"], "rationale": "The canvas imports the module object."},
  {"provider": "report-placement", "interface": "layout", "operations": ["layout"], "rationale": "The canvas lays out the graph with the shared placement."}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "report-placement",
 "responsibilities": ["Lay out a graph. Studio and the offline Report use this one library."],
 "layer": "foundation",
 "provides": [{
   "id": "layout",
   "operations": [{
     "name": "layout",
     "binding": "browser.native.report.assets.explorer.report_x2d_placement_x2e_js:layout",
     "async": true,
     "signature": {"parameters": [{"name": "graph", "type": "ElkNode"}], "returns": "ElkNode"}}]}],
 "types": [{"kind": "opaque", "name": "ElkNode"}]}
```
- **Async:** `async: true` = the reply arrives later; `returns` is the reply value. `api_request` returns `result<Row, text>`: a 400 or 409 reply carries a text body (`core_explorer_http.py:262-299`) and the client throws `Error(text)` (`studio-api.ts:23`).
- **Module port:** `studio-shell` has `through` to `design-interface` and lists the port in `modules`; without that list the need fails (SU04).
- Source check: the client and the route return types are not verified by the source (`Promise<unknown>`, a route): **GAP**.

## 4. Validation (numbers)

| Check | Result |
|---|---|
| Structural: Rust reader, schema, `ajv` | 31 valid files, 0 errors; **47 of 47** violations refused for the stated field and keyword |
| Semantic: reference model SM1 to SM17 | **34 of 34** violations found under the stated code (28 minimal, 6 studio); valid trees 0 errors; 3 coverage notes in `examples/minimal` |
| Parity with today's Core | **96 cases: 88 equal, 7 deliberate, 0 unexplained**; 1,398 real `public` entries fit |
| Example versus source (qualified identities) | 79 items: **52 exact match, 10 GAP, 0 mismatch**, 14 handles, 3 planned not compared; 5 of 5 negative controls give the expected MISMATCH or GAP |
| Identity | 10 of 10 checks (box, reformat: unchanged; content, rename, move, swap: changed) |

**Not proved (production gaps):** Core refuses marker 6; Model and Eval read no tree; SM14 and the cross-part check do not exist; members and signatures are not compared with observed use; the Rust written-site route (D06, D07) and the D52 and R02 measurements were not run; the canonical identity and C1 to C7 are not built or established.

## 5. Owner decisions left

**A. Grammar.** Recommended for approval (you recommended): **A3** variants carry typed fields · **A4** `async` · **A7** `lifecycle` replaces `planned` · **A8** layout file (outside the authorization identity, inside the document revision) · **A9** one marker-6 reader, no marker-5 path · **A10** identity with paths and ownership.
Resolved here, **recommend approval**: **A1** inventory (methods reuse the operation model; type-only grant) · **A2** the 7 parity differences · **A5** members, default none · **A6** ports under `through`.
**B. Component.** `verify` (adopt stepwise) · Eval interfaces (2) · two unnamed items (re-export) · keep 18 read types declared · cross-part edges (declare a system interface; no change to `scan`) · HTTP route without binding (accept the gap) · module-path uses · channels (declare) · Model owner query · `save_reply` (gate) · assembly owner · typed query · intra-crate checks (flat until CT1) · boundary order.
**C. Implementation and migration.** Ownership O1 · type comparison first · `unused_public` for types · removals (review) · loader, harness, CT1, SM14, cross-part check · canonical identity. The 49 internal parts and 147 grants stay in the flat contract until CT1 shows equal verdicts, equal violation identities and the same owner for 599 modules.
**D. Production authorization.** C1 to C7, repository settings, superseding AD-1810, AD-2405, AD-2665. **Recommend: decide after A.**
