# PROPOSAL-FOR-APPROVAL: contract grammar `archkeel-contract-6` (revision 5)

REVIEW ONLY. Not for merge. No production code, grammar, Studio or setting changes. Details: `CONTRACT-MINIMAL.md`, `RECONCILIATION.md`, `REMAINING-DECISIONS.md`.
**Ask:** approve group A now. Groups B, C and D are separate and do not block A.

## 1. Final field inventory (marker 6, a breaking change)

- **All files:** `schema` `id` `responsibilities`. Optional: `forbidden_responsibilities` `layer` `lifecycle` `decided_by` `provides` `types` `constants` `modules` `requires` `required_interfaces`.
- **Root only:** `scan` (language, roots, `namespace` = any string), `rules` (13 kinds, typed), `declarations` (window approvals, premises, budgets).
- **Operation:** `name`, optional `signature {parameters, returns}` (both or none), `errors`, `binding`, `lifecycle`, `async`. **Type:** `record` | `enumeration` (variants carry typed fields) | `opaque`, each with optional `binding`, `lifecycle`, `methods`.
- **`lifecycle: planned`** on a declaration replaces the `planned` list: one declaration, one state. `layer` stays (`layer_order` reads it).
- **`binding`:** derived when name and language give one public item, else explicit `module.path:Name`; never a module path.
- **Grant** (one per provider): `through` narrows operations. `modules` opens module ports: **under `through` a port stays closed unless listed.** `uses` lists the members (method, field, variant) of a type: **default, no member.** A grant always lets the consumer name and pass the provider's types.
- **Layout** `.archkeel.layout.json`: outside both identities. **Authorization identity** (Git review): content + relative paths + directory ownership. A moved node or a renamed folder changes it; a box position does not. **Document revision** (writer): every byte.

## 2. Minimal validated JSON: Root, Core, Eval, Report (slice of `examples/minimal`)

Slice: one verdict flow and one shape flow. The full file has 8 current operations, 1 planned, 36 types, and a Report grant with 27 `uses` entries: the Eval-to-Report type list is **not** shortened, because the code still couples to it. All signatures here are **CURRENT** (checked against `a2deb2e0b`) except `verify`, which is **PROPOSED** (`planned`).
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
  {"kind": "opaque", "name": "Evaluated", "methods": ["into_parts"]},
  {"kind": "opaque", "name": "RunGap"}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "report",
 "responsibilities": ["Render the ruling."],
 "requires": [{"component": "eval", "rationale": "Draw the shape of a rule.", "through": ["rules.shape"], "uses": [{"type": "Shape", "members": ["kind", "direction", "source", "target"]}]}],
 "required_interfaces": [{"provider": "eval", "interface": "rules", "operations": ["shape"], "rationale": "The report draws the shape of a rule."}]}
```
(`contract` owner: opaque `Contract`, `Rule`, `RuleKind`, in `examples/slice`.) `core` may read only `Conformity.Unknown` and `SystemOutcome.status`; `report` only the four `Shape` fields; neither may call `Evaluated.into_parts` (no `uses`).

## 3. Studio example: Studio over HTTP to the Python shell

Three different things, named: **`studio-api`** = the browser client `studio/src/studio-api.ts`; **`shell-http`** = the Python server `src/archkeel/cli/core_explorer_http.py`; **`shared-query`** = `src/archkeel/explorer_queries.py`. The internal Studio folder `studio/src/shell` is a fourth: **`studio-shell`**. All **CURRENT**.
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
- **Async:** `async: true` = the reply arrives later. `returns` is the **reply value**, not the promise. `api_request` returns `result<Row, text>`: a 400 or 409 reply carries a text body (`core_explorer_http.py:262-299`), and the client throws `Error(text)` (`studio-api.ts:23`). `layout` returns `ElkNode` (`Promise<ElkNode>`, `whiteboard/layout.ts:9`).
- **Module port:** `studio-shell` has `through` to `design-interface` and lists the port in `modules`. Remove that list and the need fails (SU04).
- **Limits:** the HTTP route is no public Python item, so it has no binding (coverage gap, not PASS). `scan` has one language, so one run cannot measure both sides. The placement is reached through the global `window.ArchkeelReportPlacement` (`UmlBoard.tsx:241`): a window until approved or imported.

## 4. Validation (numbers)

| Check | Result |
|---|---|
| Structural: Rust reader and schema | 31 valid files, 0 errors; **47 of 47** violations refused for the stated field and keyword; `ajv` agrees |
| Semantic: reference model SM1 to SM17 | **31 of 31** violations found under the stated code (25 minimal, 6 studio); valid trees 0 errors, 1 coverage note |
| Parity with today's Core | 95 cases: **87 equal, 7 deliberate, 0 unexplained**; 1,398 real `public` entries fit |
| Example versus source (`evidence/sigcheck.md`) | 60 items: **43 match** the real source (16 operations, 27 types), 14 handles, 3 planned not compared; 3 mismatches found on the first run and fixed |
| Identity (`evidence/layout-digest.json`) | 10 of 10 checks: box and reformat leave the authorization identity unchanged; content, rename, move and swap change it |
| Not proved | Core refuses marker 6; Model and Eval read no tree: no verdict changes. SM14 needs Core. Members are not yet compared with observed use. |

## 5. Owner decisions left (each with my recommendation; full list in `REMAINING-DECISIONS.md`)

**A. Grammar.** A1 field inventory · A2 the 7 parity differences · A3 variants with fields · A4 `async` · A5 members, default none · A6 module ports under `through` · A7 `lifecycle` replaces `planned` · A8 layout file · A9 one marker-6 reader, no marker-5 path · A10 identity with paths. **Recommend: approve all ten.**
**B. Component.** `verify` (adopt stepwise) · Eval interfaces (2) · two unnamed items (re-export) · keep 18 read types declared (until a projection exists) · one scan language per root (defer a list of areas) · HTTP route has no binding (accept the gap) · module-path uses (published modules) · channels (declare) · Model owner query (before cutover) · `save_reply` (gate) · assembly owner (FACTS) · typed query · intra-crate checks (flat until CT1) · boundary order.
**C. Implementation and migration.** Ownership O1 · type comparison (build first) · `unused_public` for types · removals (review) · loader, harness, CT1, SM14 · canonical identity. The 49 internal parts and 147 grants stay in the flat contract until CT1 shows equal verdicts, equal violation identities and the same owner for 599 modules.
**D. Production authorization.** C1 to C7, repository settings, superseding AD-1810, AD-2405, AD-2665. **Recommend: decide after A.**
