# AD-3405: Contract v6: the marker-6 grammar, its reader and its freeze

**Status.** Accepted (owner mandate of 2026-12-06). It refines AD-3247 principle 3 and replaces no decision.

**Decision.** The directory contract has one grammar of marker `archkeel-contract-6`. Rust is the grammar authority:
the reader and the generated schema derive from the same types (`native/contract/src/node6*.rs`). The grammar was
reviewed on the branch `review/contract-minimal` and is frozen at its commit `068c980f8d9cf98c5080ebbc77f97bfdc19ed563`.

**What the grammar says.**
1. A node holds identity, duties, an optional layer and lifecycle, the provided interfaces (`provides`, `types`,
   `constants`, `modules`) and the grants (`requires`). The root also holds `scan`, `rules` and `declarations`.
   The rules and declarations are the typed definitions that the contract crate already owns (13 rule kinds, window
   approvals, premises, budgets).
2. Three statements stay apart (AD-3247 principle 3): **allowed access** is a grant; a **required use** is
   `obligation: required` on the grant; **observed use** is a fact that the reader derives and the contract never stores.
   This refines AD-3247: the "needs by design" statement lives on the grant, so no second list restates the provider
   and no need can exist without a grant.
3. `through` is required and has no default: `[]` allows no operation. A provider that gains an operation widens no grant.
4. `omittable` (the key may be absent) and `optional<T>` (the value may be null) are different. `errors` says that the
   operation raises or rejects. `result<T, E>` says that it returns a result.
5. `lifecycle: planned` marks a declaration that the code does not yet hold. A refinement of a source type is a
   separate planned declaration, and the reader reports it as a gap.
6. Layout lives in `.archkeel.layout.json`. It is outside the authorization identity and inside the document revision.
7. No containment, parent, path, public list, call graph, publication edge, observed consumer or count is stored.
8. Named coverage gaps that the grammar does not close: CG1 the tag key of a tagged sum, CG2 an untagged union of
   unlike types, CG3 value constraints, CG4 the name-to-reply dispatch.

**Marker.** `archkeel-contract-6`; no other marker is read by this reader. Core refuses marker 6 until the slice that
connects it. The flat contracts stay as bounded input until the differential test CT1 proves the replacement.

**Freeze.** A change to a frozen file needs a demonstrated semantic defect and a recorded decision with its evidence.
The grammar digest is the sha256 of the canonical JSON of `$defs` and `x-semantic` of the generated schema:
`48dfee249c87c6867a28b39a3e8b239c32b21862b13bfe2d9041ffd08fa1f17d`. The test `node6_tests::the_generated_schema_is_the_frozen_grammar`
holds it. The files and hashes of the review freeze (`068c980f8`):

| File (in `docs/review/contract-minimal/` of the review branch) | sha256 |
|---|---|
| `contract.schema.json` | `fbb5a0da37d0452c028c0deb3856c92c8f7a1df80680805ad1bce16915441dfb` |
| `evidence/grammar-v6/src/main.rs` | `e235d3c5cde1c25d847fb479d18635881dcbcb88b49bb667fd06ba2044b51380` |
| `evidence/grammar-v6/Cargo.toml` | `4d68959245aba09e5d22ceaab9dd0b921cc7dc24bb33043c55a96725957d94f0` |
| `evidence/generated-v6.json` | `6b4fdbc306941663e819f066144ac189baec00e0163c02346c634ddfd85e4298` |
| `evidence/node-existing.json` | `e9808da6aabd39cca705c18c858af7f4f45012a157abde7826cbf4d8ce592b14` |
| `evidence/parity.json` | `3bf95faebe7ea4f09ed4b2192e1b7241182288d049f32136f3a5bfce0d439dc6` |
| `evidence/parity-table.md` | `ce198d24f11ef27bae2782f142de78efb73ca27faf9737ca5868aca5e7eea9ba` |
| `evidence/parity-extra.json` | `9a69c6a333acd2b18c58641c87826a066d226ddcc47ec9b255233b0a312d16bb` |
| `evidence/public-forms.json` | `ecee2610f1e020b4964de6328b43c25c54a007cc60c4942ebf24a93d76f6149b` |
| `evidence/sigcheck.json` | `c60a3719d0d2f596fe5d50913f89f08380a747fc9defc6b31629f1ffb28ee9a9` |
| `evidence/layout-digest.json` | `820c7608cb93c9eeca73502037ee86ece5de633f142dc88edb7678eaa2da71b0` |
| `evidence/eval-methods.json` | `5d7b2ef8791f0c504a10076ebc3b0ca68113fa05ee90f4266594311848f8efab` |
| `evidence/compat-check.json` | `4564b7135eeafc01c921a80843606f4ede813a7695b192680138c3b0850a7c8f` |
| `evidence/spot-check.json` | `4033154a53c426252f01e574b34342d0fcba4b558afb045325ecafea816d5814` |
| `evidence/reachability.json` | `e61532c36ab8e84199b2724d111570f7c3a6400ceff7cbb6f7f8eebe78dd2f07` |
| `evidence/map-page-fields.json` | `4f374946a4cdcde6f221ffe74c74b32cf4083615f825274d7581f5ecd6f0465d` |
| `examples/map-page/RESULTS.json` | `f7e6c2cf22f499d9c5410fc0a496e19f6b6582a6b46d10458246982275c70823` |
| `examples/RESULTS.json` | `1c68087c2ca044c5d4f77bd5d25feb16d57c2246b9c708f85a86a17737847408` |
| `examples/CORE-PROOF.json` | `e8cefe1d3a9441cd475ecd429101ac9ef69e3ebb3b4330aeb1a43fb534506000` |
| `CONTRACT-MINIMAL.md` | `87b16396fe9de63a6e45e5d25c2b7e7753beff3ae82c5e0f5ba98a0bc6100a88` |
| `SCHEMA-AUTHORITY.md` | `5ff7721af9b39efa07df661c8a1fae501dd34e59f8e09a03a798e4a7cbaf22f8` |
| `examples/minimal/ (tree)` | `b3e4babf9af4c4853d43dfaab370e6a8bb0ccf2b010c121fdc6962ea0a6d5aaf` |
| `examples/studio/ (tree)` | `369187c9704734160f91bc00037ef017d8c3773afcd5daac00855b7351506075` |
| `examples/slice/ (tree)` | `10aaaa25c7b200ed8c4f9b8ac4484963ed3cd52ef380e94001bb18c5625c61c1` |
| `examples/slice-studio/ (tree)` | `669d864c9ae4890ca5866ea5b2e1ae37260fde575e3a5385740660673d6af2be` |
| `examples/map-page/ (tree)` | `7bda8429505a5db7d4d95f9e4f2eb5a9a85dc22b79ea3d383109d8eb40f8870b` |

## Which semantic rules each slice enforces

S1 enforces SM7 as one bounded scope change: SM7 looks at one operation only, so no assembly is needed. No other semantic rule is added to S1.

The generated schema carries the rules SM1 to SM19 as text (`x-semantic`). Text is not enforcement. This table says where code checks each rule.

| Rule | Enforced by |
|---|---|
| SM7 an operation has `errors` or a `result` return, not both | **S1** (`node6_parse.rs`, `local_semantics`) |
| SM13 a binding names an item (`module:Name`) | **S1** (the `ItemBinding` predicate) |
| SM1 unique names, SM2 grants name a declared component once, SM3 `through` names a declared operation | the stacked S2a and S3 change (not S1) |
| SM14 an operation in `through` needs a binding in M0 | the stacked S2a and S3 change (refusal); derivation is S7 |
| SM4, SM5 | retired |
| SM6, SM8, SM9, SM10, SM11, SM12, SM15, SM16, SM17, SM18, SM19 | **not enforced in M0**: S6, S7 and S8. A contract that depends on them is named in the Core result as a hold (the stacked change) |

## The M0 bridge (`node6_bridge.rs`)

The bridge turns a validated marker-6 node into the internal `Node` that Model and Eval read. It is not a second model.
The slice that restores each dropped field also deletes that part of the bridge.

| Marker-6 field | M0 bridge | Restored by |
|---|---|---|
| `obligation` on a grant | dropped | S6 (check X9) |
| `omittable`, `async`, `errors`, `signature` | dropped | S8 (member and signature conformity) |
| structure of types (`fields`, `values`, `methods`), `uses`, types of constants | dropped | S8 |
| `lifecycle` of an operation, type or grant | the binding is listed as `planned` | S6 |
| a grant with an empty `through` | dropped: it permits nothing | stays (the grammar says so) |
| an operation without a `binding` in a `through` | refused (SM14, M0) | S7 (derivation) |

## Every field is projected or held (S3)

`node6_bridge::FIELDS` maps each field of the marker-6 types, keyed `Type.field`, to `Projected` or `Held(<capability>)`. A hold is derived from this table, not written by hand. The test `every_field_of_the_types_is_projected_or_held` compares the table with the generated schema and fails for a field without an entry; `mutation_a_field_without_an_entry_fails_the_control` shows that it fails. A hold row names the capability, the component, the item and the `Type.field`.

The export (`documents`) is the typed document, serialized from the typed node. The `declared_node` table has a `marker` column. A reader returns a marker-5 body as `contract_node` and a marker-6 body as `contract_document`, with `contract_marker`. An unknown marker returns no body. The only readers are `explorer_queries.py` (overview) and the writer in `core_target.py`. Studio has no reader of `declared_node`; it reads `declared_uml` only.

## Ownership and holds in a run (S5a, S6a)

A marker-6 directory tree reaches Eval as one flat contract (`ContractTree::flat_contract`): every component, no mount, no domain. The v6 documents stay in the tree.

**Ownership (O4, crate level, M0).** `Model::of_directories` gives a component with a directory and no claim of its own the modules whose file lies below its directory and below no deeper component directory. The claim lists exactly those modules (a prefix would also claim a module of another directory or a module with no file). This reads the files of the reply. It does not read `Cargo.toml`: the self contract limits the TOML reader to the collectors. A component with a claim, and every marker-5 or flat contract, keeps its claim (`Model::of` is unchanged). A module with no file, or below no component directory, has no directory owner and stays visible to `complete_assignment`. A deeper component with its own claim keeps its directory out of its parent's claim; its claim alone decides what it owns, and the other modules below its directory have no owner. Two components on one directory are refused at assembly (SM20) and, if one reaches the model, by `of_directories` (never resolved by order).

**Holds.** `Usable` carries the holds of the tree. `hygiene::check` turns each distinct capability into one named UNKNOWN (`Reason::Unsupported`, key `hygiene:<capability>:<path>`). Nothing in the scan launch reads a directory contract yet, so `contract::directory_usable` has no production caller (its dead-code expectation names the next slice).

**Grants.** `through` maps to the provider's explicit bindings (item ports) and `modules` to module ports; an empty `through` without ports permits nothing. A provider whose items lack symbol evidence in the reply gives UNKNOWN, never PASS.

## The scan reads a directory contract (S9)

`archkeel.toml` names `contract = ".archkeel.json"`. The root file is read by the bounded reader of `archkeel-collect`. When its marker is `archkeel-contract-6`, `scan_contracts::prepared_tree` walks the tree with the bounded directory reader (`ContractFiles::directories`) and `contract::directory_tree` gives one `Usable` (`directories: true`): one flat contract, no mount. The engine builds `ModelTree::of_directories` for it, so modules are owned by directory. Capability admission, collection, Eval and the frame run as for a flat contract.

One authority: `archkeel.toml` names one contract path. A marker-6 contract must be the repository root `.archkeel.json`, because the directory tree starts there; at any other path the run is refused with a named reason. A file at another path is not an authority and is not read.

Public entries are judged by the owner source that the usable contract carries (`Owners::Model` for a directory contract, `Owners::Declared` for every other contract), so a directory contract does not report an entry as foreign because its components list no `packages`.

## The writer writes draft intent (S4)

`contract_edit` and the Contract Writer behind it write DRAFT INTENT into the working tree. The writer is not an authorization. Authorization is the protected Git review of the revision (O1, O2), a separate decision. A caller that sends an edit, an agent included, authorizes nothing, and `add_grant` writes intent only.

The writer edits marker-6 documents only. A marker-5 tree and a flat contract are refused, and nothing was added for them.

**Threat model of the write (for the owner to accept).** All ArchKeel writers (Studio, the command line, MCP) go through the one Contract Writer and take one advisory lock of the contract root from the first read to the last write. The lock is `flock` on the open root directory: no lock file exists and nothing is created in the repository. `flock` on a directory descriptor is verified on macOS (the tests `the_lock_is_exclusive_and_creates_no_file` and `two_edits_from_one_revision_apply_exactly_once_and_the_other_is_stale` pass there). **On Linux it is CI-only:** the same two tests run in the hosted native-test job, and no Linux claim is made before that run. Two edits from one revision cannot both apply: the second finds the new revision and is `stale`. A process that ignores the lock and can rename directories inside the repository already holds the file privileges of the user, so moving a directory gives it no capability that it lacks. The checks before the rename (root, each parent directory, target) protect against stale or hostile EDIT INPUT and against accidental moves. They do not protect against a local actor of the same privilege: POSIX has no primitive that makes the path check and the rename one step (macOS has no `RESOLVE_BENEATH`). After the rename the store checks that the file is reachable by its path from the root with the same identity (device and inode); when it is not, the edit fails with `unsafe after write` and is never reported as a success. A rewrite of the same inode that restores its size and modification time is caught only for writers that respect the lock. An edit changes exactly one file, so there is no partial write of several files; no claim of a crash-atomic change of several files is made. The lock is advisory: the writer claims no protection against a hostile process that ignores it. When a write may already have happened (`unsafe after write`, a temporary file that may remain, a failure to read the new revision), the error says so and never claims that nothing was written.

## The outcomes of an edit (one definition)

The Core enum `Outcome` in `native/core/src/contract_edit.rs` is the one definition: the exit class, the caller-side outcomes and the retry rule are its methods, and the generated `schema/archkeel-edit-outcomes-1.json` carries them to the shell, which keeps no table of its own (a Rust test fails when the file and the enum differ). The command line, MCP and Studio only show it; none interprets it.

| Outcome | Exit | Meaning |
|---|---|---|
| `applied` | 0 | the edit succeeded; one file was replaced |
| `refused` | 1 | no Contract content changed |
| `could_not_run` | 2 | the request was not executed (bad input, an edit over 512 KiB, no Core binary, a request that is not an edit) |
| `failed_after_write` | 3 | a write may or did happen; the answer names the file; read the current revision before retrying |
| `unknown_outcome` | 3 | the answer was lost or cannot be trusted (only a caller that lost the answer can state it); read the current revision before retrying |

The cause is a separate field: `stale`, `invalid`, `unsafe`, `store`, `exists`. A failure never reports "nothing changed" when a write may have happened. A successful edit writes draft intent and never authorizes.

## Creating a Contract

The edit `init_contract` (`id`, `responsibilities`) creates the root `.archkeel.json` through the same grammar, validation, lock and store, with the expected revision `none`. It never overwrites: a repository that holds a root document of any generation is refused with the cause `exists`. The scan configuration (`archkeel.toml`: languages, roots, namespaces, compiler permission) is a separate responsibility: it is not part of the Contract and the writer never writes it.

## The Core read takes the revision from the tree it assembled

`archkeel_contract::tree_revision` is the one source of the document revision for a Core read (decision of the architect). The Core assembles the tree once and asks this function for the revision of THAT tree, so the documents and the revision of one answer describe one snapshot. The component `COMP-NATIVE-CONTRACT` publishes it for `COMP-NATIVE-CORE-REQUESTS`, the component of `contract_operation.rs` and of `contract_edit.rs` (the `contract edit` request handler). The read takes the advisory lock where the store has one (Unix) and runs unguarded where it has none (writes are unsupported there): the lock is an optional guard of one code path, not a second assembly path. Writes keep the exclusive lock. **Limit on a platform without the lock (non-Unix):** the layout file is read a second time, after the assembly, and nothing excludes a hand edit during the read; the revision of that answer can then differ from its documents. A write needs the lock, so this limit touches a read only.

### The published symbols of the writer (architect decision; each has a production consumer in `COMP-NATIVE-CORE-REQUESTS`)

| Symbol | Consumer |
|---|---|
| `tree_revision` | `native/core/src/contract_operation.rs:57` (the revision of a Core read) |
| `edit_contract` | `native/core/src/contract_edit.rs:203` (the `contract_edit` request) |
| `ContractStore`, `WriteFailure` | `native/core/src/contract_edit.rs:19,20` (the store of the repository implements them) |
| `Receipt`, `WriteError` | `native/core/src/contract_edit.rs:213,219` (the answer of the request) |

Not published, and no longer public: `read_revision` (only tests used it: now `cfg(test)`), `LAYOUT_FILE` and `NO_CONTRACT_REVISION` (only the writer uses them: now `pub(crate)`). No blanket publication.

### `archkeel_collect::scan_namespace` (decision of the architect, with the parts)
`COMP-NATIVE-COLLECT` publishes `scan_namespace`: it reads `[scan] namespace` of a part's `archkeel.toml`, the one place that knows the configuration grammar. Its production consumer is `native/core/src/part.rs` (`parts_of`, component `COMP-NATIVE-CORE-REQUESTS`), which places each rule by the namespaces of the parts. The core does not read the configuration itself.

### Why `scan_namespace` is a supported Collect operation (owner question, answered with evidence)
**(a) Purpose and signature.** `scan_namespace(payload: &[u8]) -> Result<String, String>` (`native/collect/src/config.rs:432`). Input: the bytes of a part's `archkeel.toml`. Output: the text of `[scan] namespace` (the empty text is valid for a Python part). Error: the text is not TOML, or the key is no text. It reads one key and decides nothing.
**(b) Why Collect.** Collect owns the grammar of `[scan]` (`config.rs`: the required and optional keys, the checks of each). The namespace is measurement configuration (the prefix of the module names that the scan reports), not topology and not architecture intent: Model owns the topology of the contract tree and does not know namespaces; Core would have to parse the configuration itself and duplicate the grammar. Computing it from the Model topology is not possible: the tree holds components and directories, not scan prefixes (D1: scan roots and namespace stay only in the part's `archkeel.toml`).
**(c) Production consumers.** One: `native/core/src/part.rs:224` (`parts_of`, called by `contract::directory_tree` in `native/core/src/contract.rs`). Only `core` depends on `archkeel-collect` (`native/*/Cargo.toml`), so no other crate can call it. In the contract, only five components hold a grant to `collect`: `COMP-NATIVE-CORE`, `-CORE-ENGINE`, `-CORE-HYGIENE`, `-CORE-FRAME`, `-CORE-REQUESTS`; a call from Eval, Model, Report or a collector has no grant and is a `complete_requires` violation of the self-check.
**(d) The alternative: keep it private and let Core ask an existing Collect request** (`LanguagePrepared::prepare`). It is worse: `prepare` reads the root, the contract and plans the producer (toolchain discovery, tsconfig, compiler) for the part. To place the rules of part A the scan of A would have to prepare B, C and D: a missing compiler or a bad `tsconfig` in an unrelated part would refuse A's scan before any placement, with the wrong part named; and it costs a full preparation to read one string. A narrow read that fails only on its own file is the smaller, safer interface.
**(e) Tests.** Guarantee: `config::tests::scan_namespace_reads_the_text_and_accepts_the_empty_namespace_of_a_python_part` and `...refuses_a_configuration_that_names_no_namespace_text` (`native/collect/src/config_tests.rs`); its use in placement: `core/src/part_tests.rs` (namespaces, empty namespace, descendants). Violation: the rule that a component without a grant may not call it is the ordinary `complete_requires` check (`eval/src/directory_tree_tests.rs`, `s9a_unauthorized_access_fails_at_the_violation_site`: the failure names the rule and the import site). **Not yet shown:** a self-check run with a deliberate Eval to Collect call that fails with this symbol named. I run it with the end-to-end demonstration of 1c (one throwaway change, reverted, report attached) and do not claim it before.
