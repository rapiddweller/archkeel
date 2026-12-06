# PROPOSAL-FOR-APPROVAL: contract grammar `archkeel-contract-6`

REVIEW ONLY. Not for merge. No production code, grammar, Studio or setting changes. Details: `CONTRACT-MINIMAL.md`, `RECONCILIATION.md`.
**Ask:** approve group A (the grammar) now. Groups B, C and D are separate lists and do not block A.

## 1. Final field inventory (marker 6, a breaking change)

- **All files:** `schema` `id` `responsibilities`. Optional: `forbidden_responsibilities` `layer` `planned` `decided_by` `provides` `types` `constants` `modules` `requires` `required_interfaces`.
- **Root only:** `scan`, `rules` (the 13 existing kinds, typed), `declarations` (window approvals, premises, budgets: as today).
- **Layout file** `.archkeel.layout.json`: `positions`. It is outside the authorization identity.
- **Derived, never written:** `path` `parent` `public` `packages`. **Removed:** child `scan`, interface `name`, operation and type `id`, `presentation` in the node.
- **`binding`:** derived when name and language give one public item; explicit (`module.path:Name`) otherwise; never a module path.
- **A grant** (one per provider) gives: its operations (narrowed by `through`) and all its types, constants and module ports. `through` never narrows types.
- **Identities:** the Git review binds the *authorization identity* (canonical content, no layout). The writer checks the *document revision* (every byte).

## 2. Minimal validated JSON: Root, Core, Eval, Report (a slice of `examples/minimal`)

Slice: one verdict flow and one shape flow. The full current API is `examples/minimal`: 9 operations, 36 types, one undeclared signature. The proposal removes no declaration, because the code still couples to the types: `core` touches 8 Eval types, `report` touches 29 (21 read fields or variants, 6 call accessors, 2 only pass on); table with code lines in `INTERFACE-INVENTORY.md` section 7.

`/.archkeel.json`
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
`native/core/.archkeel.json`
```json
{
 "schema": "archkeel-contract-6",
 "id": "core",
 "responsibilities": ["Run one request."],
 "requires": [{"component": "eval", "rationale": "Fold the part verdicts into the system verdict.", "through": ["verification.decide_system"]}],
 "required_interfaces": [{"provider": "eval", "interface": "verification", "operations": ["decide_system"], "rationale": "The run needs the system verdict."}]}
```
`native/eval/.archkeel.json` (needs an owner of `contract.RuleKind`: one opaque type, `examples/slice`)
```json
{
 "schema": "archkeel-contract-6",
 "id": "eval",
 "responsibilities": ["Decide the verdict of each rule and of the run."],
 "requires": [{"component": "contract", "rationale": "Read the kind of a rule."}],
 "provides": [{
   "id": "verification",
   "operations": [{
     "name": "decide_system",
     "signature": {"parameters": [{"name": "parts", "type": {"list": {"tuple": [{"optional": "Conformity"}, {"optional": {"result": ["unit", "text"]}}]}}}], "returns": "SystemOutcome"}}]},
  {"id": "rules", "operations": [{"name": "shape", "signature": {"parameters": [{"name": "rule", "type": "contract.RuleKind"}], "returns": "Shape"}}]}],
 "types": [{"kind": "enumeration", "name": "Conformity", "values": ["Pass", "ConditionalPass", "Unknown", "Fail"]},
  {
   "kind": "record",
   "name": "SystemOutcome",
   "fields": [{"name": "status", "type": "Conformity"}, {"name": "parts", "type": {"list": "Conformity"}}, {"name": "scope", "type": {"optional": {"result": ["unit", "text"]}}}]},
  {
   "kind": "record",
   "name": "Shape",
   "fields": [{"name": "kind", "type": "contract.RuleKind"}, {"name": "direction", "type": "Direction"}, {"name": "source", "type": {"list": "text"}}, {"name": "target", "type": {"list": "text"}}]},
  {"kind": "opaque", "name": "Direction"}]}
```
`native/report/.archkeel.json`
```json
{
 "schema": "archkeel-contract-6",
 "id": "report",
 "responsibilities": ["Render the ruling."],
 "requires": [{"component": "eval", "rationale": "Draw the shape of a rule.", "through": ["rules.shape"]}],
 "required_interfaces": [{"provider": "eval", "interface": "rules", "operations": ["shape"], "rationale": "The report draws the shape of a rule."}]}
```
An operation without `signature` is a coverage gap (`examples/minimal`: `report.ruling.render_ruling`). Only Eval turns it into UNKNOWN. There is no `UNSUPPORTED` class.

## 3. Studio example: Studio, its interface, the shared placement

The root of the Studio example, then `studio/src/shell`, `studio/src/design` and the placement library of the Report (`native/report/assets/explorer`):
```json
{
 "schema": "archkeel-contract-6",
 "id": "studio",
 "responsibilities": ["Show the architecture in the browser."],
 "scan": {"language": "typescript", "roots": ["studio/src", "native/report/assets/explorer"], "namespace": "studio"},
 "rules": [{
   "id": "STUDIO-REQ",
   "kind": "complete_requires",
   "rationale": "A component uses another only where requires says so.",
   "provenance": ["docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md"],
   "decided_by": "architect"}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "studio-shell",
 "responsibilities": ["Compose the tree, the canvas and the scope bar."],
 "modules": ["studio.studio.src.shell.DesignCanvas_x2e_tsx"],
 "provides": [{
   "id": "scope",
   "operations": [{
     "name": "useDesignScope",
     "binding": "studio.studio.src.shell.use_x2d_design_x2d_scope_x2e_ts:useDesignScope",
     "signature": {"parameters": [{"name": "workspace", "type": "design-model.Workspace"}], "returns": "DesignScope"}}]}],
 "types": [{"kind": "opaque", "name": "DesignScope"}],
 "requires": [{"component": "design-model", "rationale": "Read the declared contracts."}, {"component": "report-placement", "rationale": "Lay out the graph.", "through": ["layout.layout"]}],
 "required_interfaces": [{"provider": "report-placement", "interface": "layout", "operations": ["layout"], "rationale": "The canvas lays out the graph."}]}
```
```json
{"schema": "archkeel-contract-6", "id": "design-model", "responsibilities": ["Hold the declared contracts."], "types": [{"kind": "opaque", "name": "Workspace"}]}
```
```json
{
 "schema": "archkeel-contract-6",
 "id": "report-placement",
 "responsibilities": ["Lay out a graph; Studio and the offline Report share it."],
 "provides": [{
   "id": "layout",
   "operations": [{
     "name": "layout",
     "binding": "browser.native.report.assets.explorer.report_x2d_placement_x2e_js:layout",
     "signature": {"parameters": [{"name": "graph", "type": "ElkNode"}], "returns": "ElkNode"}}]}],
 "types": [{"kind": "opaque", "name": "ElkNode"}]}
```
- Studio calls the placement through `window.ArchkeelReportPlacement.layout` (`studio/src/design/UmlBoard.tsx:241`, `whiteboard/MapDiagram.tsx:167`). A global is not an import: Core measures it, and it is a window until a person approves it or the code imports it.
- The binding of `layout` names the module that registers the global (`report-placement.js:307`). `Promise` has no form: the return type is `ElkNode`.
- I read "the shell" as `studio/src/shell`. If you meant the Python CLI shell, tell me.

## 4. What validation and enforcement give

| | Proved today | Not yet |
|---|---|---|
| Structure | the Rust reader refuses 38 of 38 structural violations; the generated schema and `ajv` agree | – |
| Meaning | 23 of 23 semantic violations found by the reference model (SM1 to SM13) | SM14 (bindings against collected facts) needs Core |
| Parity | 95 cases against today's Core: 87 equal, 7 deliberate, 0 unexplained | – |
| Examples | 4 trees and 4 slices pass three readers (schema, reference model, Rust reader) | – |
| Verdicts | – | Core refuses marker 6. Model and Eval read no directory node. No verdict changes. |

Limits: free-text duties (`forbidden_responsibilities`) are not enforced. A generic signature is declared for its one instantiation. Declared fields are not compared with the fields a consumer reads. Nothing ran on `release/5.0`. Patterns are hints for the two engines I ran.

## 5. Decisions

**A. Grammar (approve now).** G1 new marker · G2 one Rust definition per constraint, parity table · G3 bindings: derive or explicit · G4 grant and `through` semantics · G5 constants and module ports modeled · G6 undeclared signature is a gap, no generics, half signature refused · G7 full rule catalog and declarations kept · G8 layout outside the identity · G9 field inventory (cut: child `scan`, interface `name`; kept: `layer`, `planned`). Open inside A: a blank `scan.namespace`; enumeration values that carry fields.

**B. Component architecture.** Eval API (`verify`) · Eval interfaces 2, 4 or 1 · two unnamed public items · module-path uses · level-1 channels · boundary order · policy after observation · one Model owner query · `save_reply` · assembly owner · typed query · intra-crate checks · whether Report keeps reading 18 Eval types.

**C. Implementation and migration.** Ownership of internal parts · type comparison · `unused_public` for types · removal candidates · loader, harness, SM1 to SM14 in Core, canonical authorization identity. The 49 internal parts and 147 grants stay in the flat contract until cutover test CT1 shows equal verdicts, equal violation identities and the same owner for 599 modules.

**D. Production authorization.** Establish C1 to C7 and the repository settings; supersede AD-1810, AD-2405, AD-2665 where they conflict.
