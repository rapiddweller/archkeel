# ENFORCEMENT-MATRIX: what the code does with each contract property (revised)

Revision 7: A12 corrected (allowed access, required use and observed use are separate; the sentence "a need is observed use" is withdrawn); `through` is required; `obligation` is added; the named coverage gaps CG1 to CG4 are in section 8. Revision 6: the need list is removed; `omittable` is a new field flag; the error model separates `errors` from `result`. Revision 5 (second pass) adds the rows for signature conformity (a gap is never a pass), the type-only grant and methods that reuse the operation model, and section 7 (production enforcement gaps). Revision 5 adds the rows for type members, module ports, lifecycle and asynchronous operations and corrects the identity step. Revision 4 (marker `archkeel-contract-6`, a breaking change): semantic checks are named SM1 to SM17 (the old battery ids S1 to S23 and T1 to T9 are NOT used here); the type rows follow the declared type form of `contract.schema.json`; there is no `UNSUPPORTED` result class (AD-3247: an unsupported rule is refused, missing evidence is UNKNOWN and only Eval produces a verdict). Statements that the independent review listed as stale (comment 7453576593, section 3) are corrected below. The core finding of section 1 is unchanged.

REVIEW ONLY. Review artifact, not for merge.
Method: code reading (`grep` of non-test Rust under `native/{contract,core,model,eval,report}/src`, Python and TypeScript under `src/archkeel` and `studio/src`) and commands run with the prebuilt Core. Not from documents. File:line refer to integration commit `a2deb2e0b`.
Tags: FACT / HYPOTHESIS / NOT VERIFIED.

## 1. The core finding (keep this visible)

**FACT: Model and Eval do not read directory nodes today. Only the Core operation `contract_v2` reads them.**

Evidence:

| Evidence | Where |
|---|---|
| `assemble_directory_tree` has exactly one non-test caller | `native/core/src/contract_operation.rs:50`. `grep -rn "assemble_directory_tree\|parse_node(" native --include=*.rs` finds no other non-test use. |
| The scan path loads the **flat** contract (`scan.contract` in `archkeel.toml`) and its inside mounts | `native/core/src/contract.rs:195-209` (`scan_tree` → `archkeel_contract::parse` → `assemble_tree_from`) |
| Model and Eval consume the `ContractTree` that the flat loader builds | `native/core/src/engine.rs:290-329` (`ModelTree::tree(tree, …)`, `archkeel_eval::decide_reach(contract, …)`) |
| The Python caller of `contract_v2` is Studio's `read_contract` | `src/archkeel/cli/core_explorer.py:284` → `core_target.py:249-258`. Result goes to the published snapshot and to the UI. |
| The merge gate scans four **flat** contracts | `docs/architecture/architecture-system.json` → `native/archkeel.toml`, `docs/architecture/shell.toml`, `studio/archkeel.toml`, `docs/architecture/browser.toml`, each with `contract = "…-contract.json"` |
| The real repository has **no** `.archkeel.json` outside `fixtures/` | `git ls-files | grep '\.archkeel\.json'`: 27 files, all under `fixtures/` |
| A directory node binds to **no** code | `native/contract/src/node_parse.rs:50-51` sets `packages: Vec::new(), exact_modules: Vec::new()`. Model assigns an owner only through those lists (`native/model/src/ownership.rs:29-35`). |

**Parsing or rendering is not enforcement.** A directory node that Core accepts changes no verdict today. A verdict changes only if Model assigns code to the component and Eval reads the rule or grant.

## 2. The matrix

Legend: ✓ yes, ✗ no, ◐ partly (see note), n.a. not applicable. "Tree" = directory nodes via `contract_v2`. "Flat" = the flat contract that the self-check uses. Merge gate = the required `PR gate` runs `make self-check` (CONTRIBUTING.md, merge rule 3), which scans the four flat contracts.

| Property | Parsed (tree) | Structural check (tree) | Semantic check (tree) | Read by Eval | Read by Model | Merge gate (flat only) | Shown in Studio | Notes |
|---|---|---|---|---|---|---|---|---|
| **Identity** `id` | ✓ | ✓ slug (`node_parse.rs:40-43`) | ✓ unique (`directory_tree.rs:177-221`); not tied to the folder (battery 1 accepted) | Flat ✓ (ids in every rule). Tree ✗ | Flat ✓ (`ComponentId` table). Tree ✗ | ✓ flat | ✓ | |
| **Responsibilities** | ✓ | ✓ non-blank, unique | ✗ | Flat ◐: hygiene only (`hygiene_refs.rs:296`: an architect-decided component needs a substantive text) | ✗ | ◐ via hygiene | ✓ | free text |
| **Forbidden responsibilities** | ✓ | ✓ required key | ✗ | **✗** (no read in `native/eval/src`) | ✗ | **✗** | ✓ (`view-model.ts:250`) | Shown in Report and Core frames only. **Free text is not enforced.** |
| **Provided interface** (`public`, UML interface, `publishes`) | ✓ | ✓ name form (`component.rs:123-127`) | ✗ `public` is not matched against a UML operation (old battery items; see SCHEMA-AUTHORITY.md) | Flat ✓ `interface_boundary`, `unused_public`, lifecycle | Flat ◐ publication facts come from the collector. NOT VERIFIED that Model reads `public` | ✓ flat | ✓ | Tree: Eval ✗. [proposal] `provides`, `types`, `constants`, `modules` replace the flat `public` list; `planned` stays |
| **Need** (`required_interfaces`) | **removed**: it restated the grant (provider, interface, operations) | – | – | – | – | – | – | allowed access = the grant; required use = `obligation` (next row); observed use = a fact. A need is **not** observed use |
| **Operations** (UML `method`) | ✓ root only | ✓ entity shape | ◐ parent must exist, classifier parent (`graph_check.rs:167`); not forced to an interface (U10) | ◐ Eval compares **declared UML of a flat contract** with source (`uml.rs`, `uml_assessment.rs`; `contract.rs:212,268`). Tree ✗ | ◐ same | ✗ (real contracts declare no UML) | ✓ | The real flat contracts have no `declarations.uml` (only premises). So no UML check runs in the gate. |
| **Parameters** | [today] text annotation in a UML entity (root only). [proposal] `signature.parameters[{name, type}]`: key refused by Core today | [proposal] generated schema (type form: builtin name, `Name`, `component.Name`, `optional`, `list`, `map`, `result`, `tuple`) | [proposal] SM6 every type name resolves, SM8 a type of another component needs a grant | ✗ | ✗ | ✗ | ✓ as text | The collector records the **observed** shape (`Parameter.shape` in FACTS); nothing compares it with a declared type. Needs the type comparison (step 6b) |
| **Return types** | same, `signature.returns` | same | same | ✗ | ✗ | ✗ | ✓ as text | An error that the function returns inside a `Result` is the second element of `{"result": [T, E]}` |
| **Nullable versus absent** (`optional<T>`, `omittable`) | ✗ | n.a. | [proposal] S: a boolean flag on a field and a parameter | ✗ | ✗ | ✗ | ✗ | the four source states (required; required, nullable; omittable; omittable, nullable) are kept (`MAP-PAGE.md` section 3). S8 can compare optionality exactly once the collector reports it (NOT VERIFIED for TypeScript) |
| **Error model** (`errors` versus `result`) | ✗ | n.a. | SM7: `errors` only when `returns` is not a `result` | ✗ | ✗ | ✗ | ✗ | `errors` = raised or rejected (with `async`: the promise rejects); `result<T,E>` = a returned Rust-style result. The source type of a TypeScript function states no error: a declared `errors` is a GAP |
| **Exported symbols versus the provided interface** | – | n.a. | [proposal] SM14 (Core): a binding names an exported item | Eval compares the observed surface with `provides`: export not provided = **observed, unauthorized**; provided without a symbol = FAIL (built) or UNKNOWN (no evidence) | ✗ | ✗ | ✗ | the export list is an inventory and is never copied into the contract. On Eval: 2 functions and 2 types exported, not provided; 2 types provided, not exported at the root (`evidence/spot-check.md`) |
| **Signature conformity** (declared versus source) | ✗ | n.a. | [proposal] SM6 resolves names; **qualified identities**: `model.Reason` must be the type of `archkeel-model` | ✗ Eval reads no tree | ✗ | ✗ | ✗ | `evidence/sigcheck.md`: 52 exact matches, 10 **GAP**, 0 mismatch. A generic wildcard (`T`, `impl IntoIterator`), an `impl Iterator` result, an inferred or unverifiable type and an undeclared signature are **not exact matches**: they are coverage gaps and Eval would report UNKNOWN, never PASS. 5 of 5 negative controls behave so |
| **Asynchronous operations** (`async`) | ✗ | [proposal] schema (boolean) | – | ✗ | ✗ | ✗ | ✗ | states that the reply comes later; `returns` is the reply value; a failure is the second element of `result` (CONTRACT-MINIMAL.md section 4) |
| **Errors** | [proposal] optional `errors` list, allowed only when `returns` is not a `result` (SM7); the grammar has the key (`evidence/grammar-v6/src/main.rs`, `Operation.errors`) | schema accepts `errors` (minItems 1) | SM7 refuses `errors` together with a `result` return type | ✗ | ✗ | ✗ | ✗ | In the Eval example no operation uses `errors`: 3 Eval functions return a `Result` |
| **Data types** (`types[]`) | [proposal] key refused by Core | schema: `record` (fields), `enumeration` (values, a value may carry fields), `opaque` | SM1 unique names, SM6 type names resolve, SM11 no builtin name | ✗ | ✗ | ✗ | ✗ | In the Eval example: 7 enumerations, 17 records, 12 opaque types (INTERFACE-INVENTORY.md section 4 says why each one has its form) |
| **Fields** (`record.fields`, fields of an enumeration value) | [proposal] required for a type whose structure a consumer reads | schema | SM1 unique names, SM6 | ✗ | ✗ | ✗ | ✗ | The Eval example declares 17 records, e.g. `RunRows` (4 fields), `Shape` (4), `Cyclic` (7) |
| **Type semantics** (optional, `Result` error, cardinality, nesting) | carried by the declared type form | schema (the closed set of forms) | SM6; an unproven part is a coverage gap, never PASS (SM10); only Eval turns it into UNKNOWN | ✗ for a tree | ✗ | ✗ | ✗ | The collected Rust shapes carry `Option`, `Result`, `Vec` as `Applied`; slices lose cardinality; `impl Trait` is not in the declared form (INTERFACE-INVENTORY.md 1.3) |
| **Binding to code** | [today] `binding` on UML entities (root only). [proposal] optional `binding` on operations, types and constants: `module.path:Name`; absent where the declared name and the language rules give one unique binding | schema (`ItemBinding` pattern: a bare module path is refused) | SM13 no two declarations share a binding; SM14 (Core, needs the collected facts) derived binding unique, explicit binding not equal to the derived one, binding names a public item the collector sees | ✗ | ✗ (ownership is flat) | ✗ | ✓ | the only link from design to code; no path |
| **Lifecycle** (`planned`) | ✓ today as a list of `public` names and as a component state (`component.rs:57-65`) | ✓ | [proposal] SM17: a planned component declares only planned items | Flat ✓ `interface_lifecycle.rs` | ✗ | ✓ flat | ✓ | [proposal] one `lifecycle: planned` on the declaration replaces the list; an interface is declared once |
| **Allowed dependencies** `requires` | ✓ | ✓ | ✓ target exists, not self; cycles, ancestors and duplicates accepted (battery 6 and 7, evidence/battery6.out, battery7.out) | Flat ✓ `complete_requires`, direction, cycles (`requires.rs`, `direction.rs`). Tree ✗ | Flat ✓ observed edges | ✓ flat | ✓ | |
| **Allowed operations** `through` | ✓ | ✓ non-blank, unique | [proposal] SM3 resolves; **required, no default**: an absent `through` is refused (structural) | Flat ◐ reads `through` as module ports (`requires.rs:29,48`); absent means every port. Tree ✗ | ✗ | ◐ flat only (8 of 353 `requires` use it) | ✓ | a provider that gains an operation never widens a grant (`evidence/reachability.json`). Migration: 345 flat grants have no list and need an explicit one |
| **Obligation** (`obligation: required` on a grant) | ✗ key refused today | [proposal] schema | [proposal] SM18: the grant must reach something | ✗ | ✗ | ✗ | ✗ | the consumer must use the provider by design. Unmet: **FAIL**; **UNKNOWN** when evidence is missing; never PASS. **No rule kind of the 13 checks it today**: X9 (a new clause of `complete_requires`, needs approval); S6. Allowed-but-unused is fine (an `unused` finding at most); observed use without a grant is `Unrequired` (exists today at component level) |
| **Type members** `uses`, `methods` | ✗ key refused today | [proposal] schema; `methods` use the operation model | [proposal] SM15 (`uses` names declared members), SM1 (unique methods), SM6 (method signatures) | ✗ no read of observed member use yet | ✗ | ✗ | ✗ | the grant authorizes **no member** by default; `uses` lists the members a consumer may use. **A type-only grant** is `through: []`: it reaches no operation (an acceptance case of `MAP-PAGE.md` section 8, measured by Eval in S6). Eval would compare `uses` with the observed use: needs the type comparison (step 6b) |
| **Module ports** `modules` | ✓ `declarations.module_object_grants` today (root only) | ✓ | [proposal] SM16: a port stays closed under a restricted `through` unless the grant lists it | Flat ◐ module ports as `through` | ✗ | ◐ | ✓ | a port is never a way around `through` |
| **Architecture rules** `rules` | ✓ root only | ✓ | ✓ component names resolve (`directory_tree.rs:227`) | Flat ✓ all rules. Tree ✗ | Flat ✓ | ✓ flat (31 rules in native) | ✓ | |
| **Presentation** | **✗ key refused** | ✗ | ✗ | n.a. | n.a. | n.a. | ✗ | [proposal] a separate file `.archkeel.layout.json` beside the node (`LayoutFile`), outside the authorization identity, inside the document revision; SM9 each position names a component. Never read by Eval or Model |
| **Ownership** (code ↔ component) | ✗ **no binding**: `packages` and `exact_modules` are empty for a node | ◐ `scan.roots` safe paths | ✗ no overlap check (T8) | Flat ✓ `complete_assignment`, owners | **Flat ✓ only** (`ownership.rs:29-35`) | ✓ flat (`NATIVE-ASSIGNMENT-COMPLETE`) | ✗ | Under decision A this is the part that has **no code at all** |
| **Authorization** (`decided_by`, approvals) | ✓ text | ✓ role value | ✗ | ◐ Eval **never applies** a window approval: `match_window` always returns `HumanAuthorizationMissing` (`window_approval.rs:104-140`) | ✗ | ✗ no comparison with a trusted base (AD-1260; CONTRIBUTING line 126) | ◐ | See AUTHORIZATION.md |

Counts behind the notes (FACT, measured): flat `native` contract: 75 components, 353 `requires` (8 with `through`), 31 rules, `declarations` = premises only. Directory trees exist only in `fixtures/` (27 files) and in the tests of Studio (`tests/test_explorer_target*.py`).

## 3. What must change so Model and Eval read directory nodes

HYPOTHESIS (design, not built; each step cites the code that blocks it today):

| # | Change | Blocked today by | Needed for |
|---|---|---|---|
| 1 | Load the directory tree in the **scan** path, not only in `contract_v2`. Choose the loader by the presence of the root `.archkeel.json`. `assemble_directory_tree` already returns a `ContractTree`, the type that `ModelTree::tree` consumes. | `core/src/contract.rs:195-209` only calls `assemble_tree_from` for the flat form | any verdict |
| 2 | **Ownership**: derive `component → modules` from the directory rule (nearest parent, child limits parent, unassigned explicit) and from `Cargo.toml` / `pyproject.toml` / `package.json`. Fill the owner table that Model reads. | `node_parse.rs:50-51` (empty lists); `model/src/ownership.rs:29-35` (`claims` uses only those lists); a file name does not give a Rust module (`#[path]`: OWNERSHIP.md section 4) | `complete_assignment`, every rule that needs an owner |
| 3 | **`through` and `provides` in Eval**: resolve `through` to declared operations; derive `public` and the published names from `provides` and `types`. Replace the module-port reading. | `eval/src/requires.rs:29,48` reads `through` as module ports; `eval/src/interface_lifecycle.rs`, `provider_door.rs`, `published.rs` read `component.public()` | `interface_boundary`, `unused_public` |
| 4 | **Observed use versus grant, and obligation**: `complete_requires` and `interface_boundary` read operations, ports and `uses` from the tree; an unmet `obligation` is a violation of intent (X9). A grant with `lifecycle: planned` is not an error. | Eval reads no tree | S6 |
| 5 | **Semantic checks SM1 to SM17** in Core (`contract.schema.json` `x-semantic`; SM14 needs the collected facts). | JSON Schema cannot state them (SCHEMA-AUTHORITY.md) | trust in the tree |
| 6 | **Gate**: point the four self-check parts at the tree, or add the tree beside the flat files until the move is complete. 120 flat components map to directories only partly (17 of 120): OWNERSHIP.md. | `architecture-system.json` parts name flat contracts | merge gate |
| 6b | **Type comparison**: let Model compare a declared type (compact form) with the observed `TypeShape`, and finish `NATIVE-PUBLIC-HAS-A-USER` for types by reach. The contract does **not** import FACTS: Model already depends on both. | no code exists; Model must first read directory nodes (step 2) | decision 1 |
| 6c | **Public surface**: derive `public` from bindings; check each measured public item of a component against its authorized bindings and `types[]`; report an item without an authorized name (2 today: `HygieneRows`, `FixedRuntimeLoadRule`) | Eval reads the flat `public` list only | decision 5 |
| 7 | **Presentation** stays outside the node (layout file). A test must prove that changing the layout file changes no verdict and not the authorization identity (it does change the document revision, which the stale-edit check uses). | not built | decision B |
| 8 | **Two identities** (AUTHORIZATION.md section 4b): the authorization identity (canonical content of the `.archkeel.json` files **and their relative paths, so the directory ownership**; no layout) that the Git review binds, and the document revision (every byte of every file, layout included) that the writer checks. Today's Core digest hashes the raw bytes of the `.archkeel.json` files: a reformat changes it and the path is not part of a canonical form (`evidence/layout-digest.json`). | not built | decision D (AUTHORIZATION.md) |

Order that keeps each step provable: 1 (loader, behind the same output) → 2 (ownership; compare with the flat result on the real repo: every module must have the same owner at crate level) → 3 → 4, 5 → 6 → 7, 8.
Risk (HYPOTHESIS): step 2 is the hard one. It needs the owner's decision on option O1 or O2 (OWNERSHIP.md section 7). Without it, 61 of 75 native components have no directory. No mapping is proposed.

## 4. How to read the matrix

- A ✗ in "Read by Eval" for the tree means: **no rule can pass or fail because of that property**. It is a drawing.
- A ✓ in "Shown in Studio" with ✗ in Eval means: Studio shows a statement that nothing checks.
- Structural and semantic checks in `contract_v2` stop a malformed tree from being shown. They do not protect the architecture.

## 5. Not verified

- NOT VERIFIED: whether Model reads `component.public()`. `grep` finds the accessor in Eval, Report and Core, not in `native/model/src`; Model may use another accessor.
- NOT VERIFIED: MCP (`src/archkeel/explorer_mcp.py`): which node fields it exposes. I did not trace it.
- NOT VERIFIED: that the ◐ cells of the UML rows behave the same for a UML declared in a flat contract (read from `contract.rs:212,268` and `eval/src/uml*.rs`, not run).
- NOT VERIFIED: `scopes[]` readers.

## 6. Status of each property (revision 4)

Status words: **implemented / verified / proposed / blocked**.

| Property | implemented | verified | proposed | blocked |
|---|---|---|---|---|
| identity, responsibilities, `requires`, `rules` | in Core for a tree; in Model and Eval for the flat contract | Core `contract_v2` (batteries 1 to 7) | – | Eval and Model read no directory node |
| `through` resolves to an operation | flat: as module ports (`requires.rs:29,48`) | the reference model SM3 (`examples/RESULTS.json`, SV04) | SM3 in Core | Core check not built |
| interfaces, operations, typed signatures | UML text in a flat contract (Eval compares declared UML with source) | schema, reference model and the Rust reader read the examples (`examples/RESULTS.json`) | `provides`, the declared type form | Core grammar (key refused) |
| authorized public names, types, constants, module ports | flat `public` lists | the examples declare operations, types, constants and module ports with bindings | derive `public`; explicit authorization of every kind of export | public-surface check in Eval not built |
| need list | – | removed (it restated the grant); obligation separate | – | – |
| missing evidence about a signature | `UNKNOWN` for missing evidence exists in Eval (`Reason`, gap kinds) | SV16: an operation without signature is a coverage gap, not a verdict | Eval turns the gap into UNKNOWN (AD-3247) | Eval does not read the tree |
| presentation | – | refused by Core in the node | layout file | approved extension held |
| authorization | `HumanAuthorizationMissing` always (`window_approval.rs`) | AUTHORIZATION.md | base comparison, C1 to C7 | C1 to C7 not established |

Never PASS on missing evidence: **implemented** for measured evidence (UNKNOWN, AD-2260), **proposed** for the contract checks (a missing signature or a missing authorization is a gap that Eval reports).

## 7. Production enforcement gaps (explicit; nothing here is closed by this proposal)

| Gap | State |
|---|---|
| Core does not read marker 6 | it refuses it (`examples/CORE-PROOF.json`); no verdict changes |
| Model and Eval read no directory node | only `contract_v2` reads nodes today (section 1) |
| SM14: bindings and module ports against the collected facts | not built; needs Core and the collector facts |
| SM1 to SM13, SM15 to SM17 in Core | exist only in the reference model |
| Declared members and signatures against observed use | not compared; needs the type comparison (step 6b); Eval would turn a gap into UNKNOWN |
| Cross-part references (Studio to the Python shell) | resolved at system level by a check that does not exist; the HTTP edge is not an import |
| The Rust written-site route (D06, D07) | not run (needs the pinned nightly facts) |
| D52 and D21/D39/R02 measurements | not run: the named measurements are in `FINDINGS-RECONCILED.md` |
| Canonical authorization identity | not built; today's digest hashes raw bytes of the node files |
| Production authorization (C1 to C7) | not established; entries on the tree stay "proposed" |

## 8. Named coverage gaps (A16: accepted by the owner, not fixed)

| Gap | Not expressible | Evidence | Reported as |
|---|---|---|---|
| **CG1 tag key** | the key that tags a sum on the wire (`kind`, `shape`) | `studio-model.ts` (`MapEdge.provenance`, `source_file`), `type-shape.ts:2-47` | coverage gap |
| **CG2 untagged union** | a union of unlike types (`StudioItem.planned`) | `studio-model.ts:17`, `explorer_map_nodes.py:27` | opaque type, coverage gap |
| **CG3 value constraints** | numeric range, length, pattern, cross-field invariants | `explorer_source.py:35-41,99-103`, `studio-api.ts:355,369-378` | stay in code; not claimed |
| **CG4 name-to-reply dispatch** | the link from an operation name string to its reply type | `studio-api.ts:382`, `explorer_queries.py:305` | a window, never a type |
Also GAP (not coverage gaps of the grammar): a planned refinement (A14), a declared rejection that the source type does not state, an inferred or unverifiable TypeScript type, a generic or `impl Trait` signature.
