# ENFORCEMENT-MATRIX: what the code does with each contract property (revised)

Revision 3: the type rows follow the compact declared type form (the FACTS dependency is gone); status words are **implemented / verified / proposed / blocked** (section 2b); UNSUPPORTED and UNKNOWN are kept apart; the change list no longer needs an edge from `contract` to `facts`. The core finding is unchanged and holds at the head of this file.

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
| **Identity** `id` | ✓ | ✓ slug (`node_parse.rs:40-43`) | ✓ unique (`directory_tree.rs:177-221`); not tied to the folder (T1 accepted) | Flat ✓ (ids in every rule). Tree ✗ | Flat ✓ (`ComponentId` table). Tree ✗ | ✓ flat | ✓ | |
| **Responsibilities** | ✓ | ✓ non-blank, unique | ✗ | Flat ◐: hygiene only (`hygiene_refs.rs:296`: an architect-decided component needs a substantive text) | ✗ | ◐ via hygiene | ✓ | free text |
| **Forbidden responsibilities** | ✓ | ✓ required key | ✗ | **✗** (no read in `native/eval/src`) | ✗ | **✗** | ✓ (`view-model.ts:250`) | Shown in Report and Core frames only. **Free text is not enforced.** |
| **Provided interface** (`public`, UML interface, `publishes`) | ✓ | ✓ name form (`component.rs:123-127`) | ✗ `public` vs UML operation not matched (S2, S3) | Flat ✓ `interface_boundary`, `unused_public`, lifecycle | Flat ◐ publication facts come from the collector. NOT VERIFIED that Model reads `public` | ✓ flat | ✓ | Tree: Eval ✗ |
| **Required interface** | **✗ key refused** (`node fields mismatch`) | ✗ | ✗ | ✗ | ✗ | ✗ | ✗ | [A] approved, not built |
| **Operations** (UML `method`) | ✓ root only | ✓ entity shape | ◐ parent must exist, classifier parent (`graph_check.rs:167`); not forced to an interface (U10) | ◐ Eval compares **declared UML of a flat contract** with source (`uml.rs`, `uml_assessment.rs`; `contract.rs:212,268`). Tree ✗ | ◐ same | ✗ (real contracts declare no UML) | ✓ | The real flat contracts have no `declarations.uml` (only premises). So no UML check runs in the gate. |
| **Parameters** | [today] text annotation in a UML entity (root only). [proposal] `parameters[{name, type}]`: key refused by Core | [proposal] generated schema (compact type form) | [proposal] S6 target resolves, S7 no `definition_id`, S8 grant | ✗ | ✗ | ✗ | ✓ as text | FACTS holds the **observed** shape (`Parameter.shape`); nothing compares it with a declared type |
| **Return types** | same, `returns` | same | same | ✗ | ✗ | ✗ | ✓ as text | `returns_error_index` already marks a declared error in FACTS |
| **Errors** | [proposal] no field: the error is argument 1 of a `Result` return shape | schema rejects an `errors` key (S13) | n.a. | ✗ | ✗ | ✗ | ✗ | no operation needs a second list (3 Eval functions use `Result`) |
| **Data types** (`types[]`) | [proposal] key refused by Core | schema (kind conditions) | S1, S6 | ✗ | ✗ | ✗ | ✗ | `Conformity` needs `values`; 7 other Eval types are opaque |
| **Fields** (`record.fields`) | [proposal] only where a consumer reads them | schema | S6 | ✗ | ✗ | ✗ | ✗ | 0 records in the Eval example |
| **Type semantics** (optional, `Result` error, cardinality, nesting) | carried by the compact form [proposal] | schema (shape tags) | S7: an unproven part is UNKNOWN | ✗ for a tree | ✗ | ✗ | ✗ | Rust shapes carry `Option`, `Result`, `Vec` as `Applied`; slices lose cardinality; tuples, `impl Trait` are unsupported (INTERFACE-INVENTORY.md 1.3) |
| **Binding to code** (`binding.qualified_name`) | [today] on UML entities (root only). [proposal] on operations and types | schema (pattern) | S9: inside the identity of the owning directory | ✗ | ✗ (ownership is flat) | ✗ | ✓ | the only link from design to code; no path |
| **Allowed dependencies** `requires` | ✓ | ✓ | ✓ target exists, not self; cycles, ancestors, duplicates accepted (S21-S23) | Flat ✓ `complete_requires`, direction, cycles (`requires.rs`, `direction.rs`). Tree ✗ | Flat ✓ observed edges | ✓ flat | ✓ | |
| **Allowed operations** `through` | ✓ | ✓ non-blank, unique | **✗ resolves to nothing** (S4, T9: `completed`) | Flat ◐ reads `through` as module / `module:Name` ports (`requires.rs:29,48`). Tree ✗ | ✗ | ◐ flat only (8 of 353 `requires` use it) | ✓ matches last dot segment (`declared-interface.ts:138-160`) | Two meanings of one word: flat = module port, tree = free text |
| **Architecture rules** `rules` | ✓ root only | ✓ | ✓ component names resolve (`directory_tree.rs:227`) | Flat ✓ all rules. Tree ✗ | Flat ✓ | ✓ flat (31 rules in native) | ✓ | |
| **Presentation** | **✗ key refused** | ✗ | ✗ | n.a. | n.a. | n.a. | ✗ | [A] approved, not built. Must never reach Eval or Model. |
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
| 4 | **Need versus grant**: report a `required_interfaces` entry without a matching `requires` grant. Draft: visible. Admitted contract: refusal. | key not parsed (`node fields mismatch`) | decision B |
| 5 | **Semantic checks S1 to S11** in Core (`contract.schema.json` `x-semantic`). | JSON Schema cannot state them (SCHEMA-AUTHORITY.md) | trust in the tree |
| 6 | **Gate**: point the four self-check parts at the tree, or add the tree beside the flat files until the move is complete. 120 flat components map to directories only partly (17 of 120): OWNERSHIP.md. | `architecture-system.json` parts name flat contracts | merge gate |
| 6b | **Type comparison**: let Model compare a declared type (compact form) with the observed `TypeShape`, and finish `NATIVE-PUBLIC-HAS-A-USER` for types by reach. The contract does **not** import FACTS: Model already depends on both. | no code exists; Model must first read directory nodes (step 2) | decision 1 |
| 6c | **Public surface**: derive `public` from bindings; check each measured public item of a component against its authorized bindings and `types[]`; report an item without an authorized name (2 today: `HygieneRows`, `FixedRuntimeLoadRule`) | Eval reads the flat `public` list only | decision 5 |
| 7 | **Presentation** stays a Core-parsed, Model- and Eval-ignored field. A test must prove that changing `presentation` changes no verdict. | not built | decision B |
| 8 | **Revision binding** for authorization (Git tree hash of the contract tree). | not built | decision D (AUTHORIZATION.md) |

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

## 2b. Status of each property (revision 3)

| Property | implemented | verified | proposed | blocked |
|---|---|---|---|---|
| identity, responsibilities, `requires`, `rules` | in Core for a tree; in Model and Eval for the flat contract | Core `contract_v2` (batteries 1 to 7) | – | Eval and Model read no directory node |
| `through` resolves to an operation | flat: as module ports (`requires.rs:29,48`) | S4 of the 79 variants: Core accepts an unresolved `through` | S3 in the semantic model | Core check not built |
| interfaces, operations, typed signatures | UML text in a flat contract (Eval compares declared UML with source) | schema, semantic model and serde read the example | `provides`, compact type form | Core grammar (key refused) |
| authorized public names (`binding`), `types[]` | flat `public` lists | the example takes every name from the flat lists; 2 items have none | derive `public`; explicit authorization of non-callable exports | public-surface check in Eval not built |
| required interface (need) | – | – | S4, S5 in the model | key refused by Core; approved extension held |
| unsupported vs unknown | `UNKNOWN` for missing evidence exists in Eval (`Reason`, gap kinds) | S11: `decide-system` gives UNSUPPORTED in the model | an UNSUPPORTED result kind for rules the grammar cannot check | needs the owner to accept a new result class or to reuse `Unsupported` (`Reason::Unsupported` exists in Model) |
| presentation | – | refused by Core | layout only | approved extension held |
| authorization | `HumanAuthorizationMissing` always (`window_approval.rs`) | AUTHORIZATION.md | base comparison, C1 to C7 | C1 to C7 not established |

Never PASS on missing evidence: **implemented** for measured evidence (UNKNOWN, AD-2260), **proposed** for the new contract checks (S11 UNSUPPORTED, missing authorization).
