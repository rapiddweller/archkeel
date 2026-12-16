# Rust engine

The Cargo workspace lives at `src/engine/`. Its directory contracts keep the
existing `native-*` component identities and the `native` scan namespace.

| Directory under `src/engine/` | Responsibility |
| --- | --- |
| `core/` | Run the request and coordinate the engine |
| `collection/runner/` | Prepare collection and dispatch to a language collector |
| `collection/collectors/{dart,python,rust,typescript}/` | Measure language evidence |
| `facts/`, `contract/` | Define evidence and architectural commitments respectively |
| `model/` | Relate evidence to declared ownership |
| `eval/` | Decide rule outcomes |
| `report/` | Publish those decisions |
| `storage/snapshot/`, `storage/store/` | Read a snapshot and validate collected facts |
| `wire/`, `build-support/`, `pytext/`, `dart-grammar/` | Transport and supporting libraries |

Run `make self-check` at the repository root. Each crate has a local
`.archkeel.json`. The grouping directories give the contract tree its
hierarchy. Their presence grants no dependency. The root `LAYERS` rule
orders the 17 crates. `REQUIRES` checks declared access and
`NATIVE-ASSIGNMENT-COMPLETE` checks module ownership.

## Earlier architecture records

Paths and rule names below refer to the revisions described in each record.

The contract states the order first ([AD-588](decisions/ad-588-the-self-contract-states-layers-parts-and-crossings.md)).
Each component has a `layer`, and rule `NATIVE-LAYER-ORDER` gives the layers from the inside to the outside:
`foundation` (`facts`, `build`, `pytext`, `dart-grammar`), `transport` (`snapshot`, `wire`, `store`),
`collector` (the parts of the four collectors), `collector-entry` (their entries), `collection` (`collect`),
`contract`, `model`, `evaluation`, `report` and `core`.
A declared `requires` points down or stays in its layer. A component without a layer holds every rule UNKNOWN.

Below the order the contract has two levels. The crates are the base (`facts`, `wire`, `snapshot`, `store`, `contract`, `build`, `pytext`) and the core after the collector (`model`, `report`, `core`, AD-359). Each
collector crate is split into components by responsibility, and an arrow points down only:
the entry calls the flow, the flow calls the parts (discover, parse, resolve, records), and
the records component builds the records of the collector. Rule `NATIVE-REQUIRES-COMPLETE` allows only the
arrows in the contract, and rule `NATIVE-NO-MODULE-CYCLES` forbids a module cycle. No module is out of scope: the macro cycle of `archkeel-facts` ([#954](https://github.com/rapiddweller/archkeel/issues/954)) is gone since #961.
The old layer file and its test are removed (AD-327): a declared
Cargo dependency that no module uses is a crate edge, and the contract rejects it.

Four crates of the decision side have parts by responsibility too (AD-588). No code moved for this:
- `model`: `model-terms`, `model-graph`, `model-selection`, `model-run`, `model-match`, `model-proof`, `model-uml`.
- `eval`: `eval-violation`, `eval-rules`, `eval-decide`.
- `report`: `report-payload`, `report-check`, `report-build`, `report-page`, `report-frame`, `report-ruling`.
- `core`: `core-contract`, `core-decode`, `core-engine`, `core-baseline`, `core-hygiene`, `core-frame`, `core-requests`.

The component with the name of the crate is the root part. It owns the root file and the manifest, and it
publishes the parts. A part claims its modules by name and stays in the layer of its crate. A new module of
these crates has no owner until a part claims it, and `NATIVE-ASSIGNMENT-COMPLETE` fails. The parts of one
crate make no cycle (`NATIVE-NO-COMPONENT-CYCLES`). A method call into a part of another crate is a use of
that part (#953), so the contract states it: for example `eval-rules` requires `model-run`.

Each `requires` names its ports in `through`: the modules of the target that the source enters (AD-588).
`NATIVE-REQUIRES-COMPLETE` fails for an import through a module that is no port. A port is a module prefix,
so a port on the root of a crate without parts permits the whole crate.

FACTS is the shared kernel for the typed vocabulary
([AD-1840](decisions/ad-1840-facts-is-the-native-shared-kernel.md)). Each FACTS requirement uses the
crate root port. The `public` list still controls which names callers can use.

Each component lists in `public` the names that other components use, as `module:Name`, and rule
`NATIVE-INTERFACE-BOUNDARY` fails for a use of any other name
([AD-604](decisions/ad-604-the-rust-collector-states-the-item-and-route-of-each-import.md)). A use
passes when one hop of the publication route of its name is listed: a re-export at a crate root, or
the module that defines the name. A crate root is the one public path of each name that it
publishes ([AD-608](decisions/ad-608-a-crate-root-is-the-one-public-path-of-each-name-it-publishes.md)):
a component that owns a crate root lists such a name only at the root, so another crate that takes a
deeper path fails. A method call passes through a root entry of its type.
`core` lists no name because no other component uses it.

An unresolved named receiver holds the interface even beside a known module edge
([AD-898](decisions/ad-898-a-known-module-edge-does-not-prove-a-second-named-use.md)).
A pair that leaves only impl execution unknown still holds dependency checks, but not the
named interface ([AD-900](decisions/ad-900-a-proven-execution-pair-does-not-hide-a-named-use.md)).

The core chain is core -> report -> eval -> model -> contract, store and facts
([AD-382](decisions/ad-382-the-self-contract-pins-the-crate-chain-and-the-external-homes.md)).
The `NATIVE-NO-*-TO-*` rules forbid each upward direction also when a `requires` entry allows it.
`NATIVE-EXTERNAL-COMPLETE` gives each external crate a stated home. The text scans of AD-382 (system
access and language names on the core side, the order of the `requires`) are retired: the contract does
not say them and no test checks them (owner decision 2026-11-27). #1075 lists what the scan of a Rust workspace misses.

| Crate | Role | Uses |
|---|---|---|
| `archkeel-wire` | The collector wire: requests, replies and source identities. | `archkeel-facts` |
| `archkeel-snapshot` | Owns contained reads, path and symlink rules, parse-work checks, and input digests (AD-420). Collectors turn read results into fact records (AD-926). | No workspace crate |
| `archkeel-facts` | The one typed definition of each collector fact (AD-345). | no crate of the workspace |
| `archkeel-store` | Validates a reply once and keeps the facts for the model; holds the pinned standard library (AD-346). | `archkeel-facts` |
| `archkeel-contract` | Parses contract, amendment and baseline bytes into typed values, as Python does (AD-359, AD-375, AD-386). It reads no file. | no crate of the workspace |
| `archkeel-model` | The typed model of one run: ids, tables, the components, the modules, packages and owners of slice S1, the imports and the module and package edges of slice S2, what the reply proves not seen, the cycles and ranks of slice S3, and the scope proof that a PASS needs: slice S4 checks each cause that makes the scope incomplete one time per model, the import matchers of the direction kinds of slice S5 that the evaluator and the scope proof share, and the scan roots, the component cycles, the cycle receipts and the rules that each pair gap can change of slice S7 (AD-363, AD-370, AD-372, AD-374, AD-378, AD-380, AD-384). | `archkeel-contract`, `archkeel-store`, `archkeel-facts` |
| `archkeel-eval` | Decides each rule over the model: an outcome with a decision and its violations. Slice S1 decides `complete_assignment` and `root_layout`, slice S2 `external_dependency_scope` and `complete_external_scope`, slice S5 the direction kinds (`forbidden_dependency`, `allowed_dependency` as a declaration, `sibling_isolation`, `layer_order`, `complete_requires`), slice S7 `no_component_cycles`; each other kind names its slice (AD-370, AD-372, AD-380, AD-384). | `archkeel-model`, `archkeel-contract`, `archkeel-facts` |
| `archkeel-report` | The engine ruling, its frame and the HTML presentation. The core writes its status and rule verdicts only through its `Ruling` (AD-388). A PASS needs the model and the run proof. The unused report v2 builder and checker are removed (AD-612). | `archkeel-eval`, `archkeel-model`, `archkeel-contract` |
| `archkeel-core` | Handles the engine command, check request and scan request (AD-363, AD-390, AD-399). It delegates collection to `archkeel-collect` and reads the frame status from the report (AD-388). | `archkeel-collect`, `archkeel-report`, `archkeel-eval`, `archkeel-model`, `archkeel-contract`, `archkeel-store`, `archkeel-build-support` |
| `archkeel-collect` | Reads the repository configuration. Passes a typed request to the selected collector and gives its reply to the store (AD-406). | `archkeel-store`, `archkeel-facts`, `archkeel-snapshot`, `archkeel-pytext`, the four collector libraries |
| `archkeel-build-support` | The helper that the `build.rs` of each collector calls: the digest of the sources. | no crate of the workspace |
| `archkeel-pytext` | The text rules of Python `str` that more than one collector repeats, such as `str.splitlines` (AD-327). | no crate of the workspace |
| `archkeel-dart-grammar` | Gives the Dart grammar: the vendored C parser of tree-sitter-dart 0.1.0, the grammar of the Python collector (AD-342). It does not parse; only the Dart collector uses it (`deny.toml`). | no crate of the workspace |
| `archkeel-dart-collector` | Reads Dart source. It holds discovery (AD-365), request decoding (AD-368), syntax and sites (AD-369, AD-376), SDK checks (AD-387), declarations (AD-392) and complete collection assembly from typed resolver answers (AD-400) and the typed import survey of one package with its own resolver (AD-454). `archkeel-collect` links its library. | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-pytext`, `archkeel-dart-grammar`, `archkeel-build-support` |
| `archkeel-typescript-collector` | Reads TypeScript source and returns typed facts in the core (AD-406). | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-build-support` |
| `archkeel-rust-collector` | Reads Rust source and verifies external compiler receipts in the core (AD-406). | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-build-support` |
| `archkeel-python-collector` | Reads Python source with `ruff_python_parser`, pinned exactly ([AD-334](decisions/ad-334-the-native-python-collector-reads-the-interpreter-from-the-request.md)). Slice 1c-2d: the reply of the import survey, which the host does not read yet. | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-build-support` |

A collector crate never uses another collector crate. Only a collector crate uses a parser crate.
Only `archkeel-collect` uses a collector crate, and only `archkeel-core` uses `archkeel-collect`.
`archkeel-collect` uses `facts`, `store`, `snapshot`, `pytext` and the collectors. A collector uses no
`store` and no crate of the core side (`NATIVE-NO-*-TO-TYPESCRIPT`, `NATIVE-NO-*-TO-COLLECT`,
`NATIVE-NO-COLLECT-TO-*`, `NATIVE-NO-<collector>-TO-*`, AD-406).

The Python collection spine has three layers ([AD-389](decisions/ad-389-the-native-python-collector-checks-compiler-refusals-before-facts.md)):
`py-survey` -> `py-unparse` -> `py-module`, `py-tree` and `py-parse`; `py-survey` also reads `py-declare`, which reads `py-module` and `facts` (AD-518).
The arrows state the allowed direction, not a required call. Twelve `NATIVE-PY-*-NO-*` rules
forbid each upward pair, even with a matching `requires` entry. The entry, dump and reply are
adapters above this spine. Scope, input, source and work helpers are below it; their declared
`requires` stay in the complete-requires gate. `Module` and `EvidenceMap` have one home below
both consumers. The request carries a checked `PyMinor`; an unknown minor never selects a table.
The parse checks compiler refusals before the survey can write facts. Each refusal is a named
file gap with incomplete scope. The host codec and store still refuse the native Python reply.
**Python reply acceptance — entry condition:** the store must not accept the native Python reply
before #1072 is closed. [AD-402](decisions/ad-402-the-python-raise-site-inventory-keeps-unproved-paths-open.md)
refuses the 100 reviewed sources and checks the H1–H5 scope/name families, but keeps #1072 open.
The pinned CPython inventory has 1,334 calls,
257 message witnesses and 1,077 unproved rows. All current witnesses get native gaps; this is not
a completeness proof. The compile oracle uses the default recursion limit of 1,000.
A grammar crate links a vendored C parser and gives its language; only a grammar crate depends on
`tree-sitter-language` (rule `NATIVE-EXTERNAL-TREE-SITTER-LANGUAGE`).
Clippy and `cargo deny` run outside the contract
([AD-327](decisions/ad-327-rust-architecture-rules-are-measured-in-the-gate.md)).
The three self-contracts use `limit` rules to measure the 500-line limit.
The self-check reports the rule's counts ([AD-1870](decisions/ad-1870-file-size-is-a-contract-rule.md)).

## The dual run

The linked collector states its profile limits in the typed in-process reply
([AD-426](decisions/ad-426-the-linked-collector-states-profile-limits-before-the-scope-proof.md)).
The model reads these statements before the existing scope proof. They remove no actual source gap.
A stated unsupported feature holds only the rules that read it, not the run
([AD-500](decisions/ad-500-a-stated-profile-limit-holds-only-the-rules-that-read-it.md)).
Each other profile limit also holds only what reads it: an unexamined construct or an undecided kind
holds its own rule, and a declaration that no rule reads holds the run
([AD-644](decisions/ad-644-a-profile-limit-holds-only-what-reads-it.md)).
The public wire reply omits these statements. Each live reply keeps them in typed memory (AD-406).

Slice S11 decides `forbidden_construct` from construct and typing-signal facts (AD-408).
A known occurrence can FAIL with incomplete coverage. Absence needs the existing scope proof,
a matching receipt and a complete construct capability. A partial capability remains UNKNOWN.
The store validates the linked Python reply through the same typed boundary as the other
collectors (`src/native/collect/src/run.rs:58–62,79–91,145–163`).

> **History.** The Python engine, `make dual-run` and the harness `tools/dual_run*.py` are deleted
> ([AD-432](decisions/ad-432-the-rust-core-is-the-only-decision-path.md)). The text about them below is the record of how the
> core was compared with that engine. The request kinds `archkeel-core dual-run` and `check`
> stay for the Rust tests (`tools/dual_run_schema.json` is deleted, AD-1264). A release binary has neither kind: they
> are compiled in test builds and with the cargo feature `harness` only (#1095).

The Rust model and evaluator (WP6 of #880) had to give the verdicts and rows of the Python engine.
`make dual-run` compared a candidate engine with the recorded oracles in `tests/dual_run/`
([AD-360](decisions/ad-360-a-second-engine-is-compared-with-recorded-oracles-per-section-and-rule-family.md)).
A slice names what it owns:

```bash
make dual-run DUAL_RUN_ARGS="--sections modules,packages --families direction \
  --engine-command 'src/native/target/debug/archkeel-core dual-run'"
```

The engine command reads one JSON request on standard input: `protocol`, `case`, `root`,
`config`, `baseline`, `contracts`, `collector_argv`, `pinned`, `reply`, `sections`, and, from
`archkeel-dual-run-2`, `namespace` and `standard_library` (the shell reads both; AD-372), and, from
`archkeel-dual-run-3`, `insides` (AD-379), and, from `archkeel-dual-run-4`, `roots` (AD-384). It writes
one frame on standard output: `rules` (rule id to kind and status) and the columnar
`architecture` or the canonical `sections`. A failed or slow engine is a difference
(`--engine-timeout`, default 600 s). The sections and rule families were in
`tools/dual_run_schema.json` (deleted, AD-1264).
`python -m tools.dual_run serve-python` is the reference: it serves the Python engine.

`archkeel-core dual-run` is the Rust engine ([AD-363](decisions/ad-363-a-pass-needs-a-scope-proof-that-only-the-model-can-make.md)).
With a command engine, the harness runs the collector and sends its reply as hex in `reply`.
The core decides `complete_assignment` and `root_layout` and writes their `violations` rows
([AD-370](decisions/ad-370-the-core-decides-the-rule-kinds-of-modules-and-ownership.md)); a rule
of these kinds that only the scope proof of S4 can pass is a named gap. Each other rule and each
other requested section has an `unsupported` reason, and a slice that names no part fails
(`--sections none --families none`). The S1 run:

```bash
make dual-run DUAL_RUN_ARGS="--sections violations --families complete_assignment,root_layout \
  --engine-command 'src/native/target/debug/archkeel-core dual-run'"
```

The core also decides `external_dependency_scope` and `complete_external_scope`
([AD-372](decisions/ad-372-the-core-projects-the-edges-and-decides-the-external-rule-kinds.md)).
When the request names `dependency_edges`, the frame holds the edge rows without the ranks of S3
in `edges`, and the harness compares them with the Python engine on every case. The S2 run:

```bash
make dual-run DUAL_RUN_ARGS="--sections violations,dependency_edges \
  --families external_dependency_scope,complete_external_scope \
  --engine-command 'src/native/target/debug/archkeel-core dual-run'"
```

A root that mounts inside contracts names the paths that it needs in `self_test.contract.missing`.
The `scan` request reads them itself, in one core process for the whole tree (`core/src/scan.rs`,
AD-438); the old harness `tools/dual_run_tree.py` is deleted. It reads each path through its
resolved name: a mount with a backslash, a drive letter, a link or a spelling in another case than
its file is refused (UNKNOWN), never mounted. The core assembles the tree, or a named error stays
([AD-379](decisions/ad-379-the-core-asks-the-shell-for-the-inside-contracts-and-decides-the-root-rules-of-a-tree.md)).
The model makes one model for each contract of the tree, with the source domain of its mount and
one scope state for the whole tree, so each rule of the tree has its verdict
([AD-385](decisions/ad-385-the-core-decides-the-rules-of-a-contract-tree-with-one-model-per-mount.md)).

The core decides `no_component_cycles` at component and module level, and the receipts of the
cycle rules and of `complete_requires` read the scan roots that the model binds to the reply. A
kept pair gap holds only the rules whose reading it can change; each PASS beyond the Python engine
is in `beyond`, and the harness shows it as `core decides, Python does not`
([AD-384](decisions/ad-384-the-core-decides-the-cycle-rules-and-scopes-each-pair-gap-to-the-rules-it-can-change.md)).

## The check request

`archkeel-core check` was the request kind of the shell. The shell sends only `scan` now, and the
kind exists in test builds and with the feature `harness` only (#1095)
([AD-390](decisions/ad-390-a-user-run-takes-its-verdict-from-the-core-when-the-core-decides-every-rule.md)).
It carries the contract, the inside contracts, the collector reply, the scan roots and the
namespace, and no trust field. The core uses the pinned standard library for the runtime key in the reply.
For an unversioned key it uses only names shared by all supported versions. A missing version
table leaves the producer unverified. The shell harness and linked scans share this check in
`core/src/scan_trust.rs`. The digest detects a stale build. A caller can forge it. In stage 1 the trust
root is the shell, which starts only bundled binaries with their recorded digests, and Python
decides the same run, so a difference exits 2. That stage and the Python engine are gone: the core
runs the native collectors itself in its own process, so no reply passes through a caller.

Protocol `archkeel-core-check-2` adds `base` for `archkeel check`: the reply of the accepted
commit ([AD-399](decisions/ad-399-archkeel-check-takes-its-rule-verdicts-from-the-core-with-the-base-reply.md)).
The contract of that request is the contract at the baseline commit, which the shell reads from
Git. The core reads the base reply through the same trust function and derives its model itself
(`core/src/base.rs`); a base that it cannot read names the whole contract. A validation baseline
of `report` changes no verdict, so the request has no baseline field.

## The scan request

`archkeel-core scan` is the request kind for which the core runs the collector itself
([AD-406](decisions/ad-406-the-core-runs-the-typescript-collector-in-its-own-process.md)).
It carries the repository root, the configuration file, and the Git head and dirty state of the
shell, and no reply. `archkeel-collect` reads the configuration and the contract and derives the
typed collection request. All collectors run on a bounded thread in the core with a 256 MiB stack.
The TypeScript collector starts Node with the permitted compiler and verifies input digests before admission.
The store validates the typed reply. The core checks the producer identity and code digest.
The frame records the request or refusal under `collect`. A release collector panic aborts the
whole core, including a system scan. The shell reports execution failure without a verdict.

`--self-test` compares what the core read: the rule ids and
kinds of the contract bytes against the verdict map, and the reply that the store accepts. A
part that is not ported answers with the slice that ports it, never with an empty result.

<a id="execution-architecture"></a>

## 1. High-level IS architecture

**STATIC IS · code snapshot `6ca5845abb5caa36b2afbaef5f2be320936bf93b`**, tree `89bd7f7aa15aee150eedcd58797b73b21a2eae69`. Publication is not release acceptance. The status owns finding verdicts.

```mermaid
flowchart LR
    input["Repository and contract"] --> shell["Shell: request"]
    shell --> core["Core: preflight and orchestration"]
    core --> collect["Collector: typed reply"]
    collect --> store["Store: admission"]
    store --> model["Model: facts and relationships"]
    model --> eval["Eval: rule and system decisions"]
    eval --> report["Report: typed result projection"]
    report --> frame["Core: system and frame"]
    report -. "optional topology" .-> topology["Topology: view"]
    topology -. "optional output" .-> frame
    frame --> reader["Shell: check frame"]
    reader --> cli["CLI and gate"]
    reader --> db["Explorer: SQLite"]
    db --> clients["MCP, HTTP and Studio"]
```

**PARTIAL:** Eval supplies rule-level declared-Reach attribution and Report copies it (`src/native/report/src/ruling_rows.rs:176–178` at this candidate). Report copies per-hop declared-only suppliers from Eval (`src/native/report/src/explain_cycles.rs:90–109`). Lead reports three passing focused AD-1057 cases on this candidate. This is bounded evidence, not full D1 acceptance. The owner has not authorized the exact `rust_type_reach` premise; do not infer authorization or weaken Shell admission.

## 2. Low-level IS: core steps

All paths in this section refer to `6ca5845abb5caa36b2afbaef5f2be320936bf93b` unless stated otherwise.

1. **PARTIAL · preflight and collection.** Core prepares a typed request; the linked collector returns its reply on a bounded thread (`src/native/collect/src/run.rs:39–51,162–184`). B's scope change is integrated. The independent TypeScript test-source control remains incomplete; the reviewed fixture excluded its test file.
2. **PARTIAL · admission and model.** Collection calls Store after the reply (`src/native/collect/src/run.rs:77–92`). Core derives Model from admitted input (`src/native/core/src/engine.rs:189–198,206–232`). Python binding validation still needs one producer-owned resolver; D13's current shared type shape is not language-neutral.
3. **PARTIAL · decision and report.** Eval decides; Report copies typed rule-level Reach attribution and per-hop declared-only suppliers (`src/native/eval/src/decide.rs:245–280`; `src/native/report/src/ruling_rows.rs:176–178`; `src/native/report/src/explain_cycles.rs:90–109`). The three-case AD-1057 control passed on this candidate. The owner decision for non-window conditional PASS remains open.
4. **PARTIAL · system and optional topology.** Core checks component and module identities before system aggregation, independent of topology (`src/native/core/src/system.rs:40–51`). Source observation selection no longer cites topology (`src/native/core/src/frame_parts.rs:307–323`; `src/native/core/src/collection_frame.rs:142–175`). Lead centrally ran four topology/HTML flag pairs on this candidate for real overlapping and valid two-part inputs. Completed cases passed schema and unchanged Shell checks. Explorer stayed false. The graph-without-Model case and whole-system acceptance remain UNKNOWN.
5. **PARTIAL · frame and reader.** The integrated Eval correction prevents the tested FAIL premise mismatch. Lead centrally ran the real P-rust-story split fixture through report and Shell to SQLite, MCP and HTTP on earlier candidate `713ecd37f277dd364306a32a7ad007e1bc28c7b4`; it retained FAIL and SITE/evidence (`tests/test_explorer_topology_local.py:123–193`). This is lead execution, not a Terra replay or approval of a conditional PASS.

**EXECUTED · lead reported on this exact tree:** `tests/test_cli_python_trojan_horse_cycle.py::test_cycle_steps_name_suppliers_only_without_observed_support` passed three cases in 90.90 seconds. They cover an observed alternative, two declared suppliers and a missing supplier. The release binary passed `--check-build-tree native`; the existing `flags-probe.py` checked the four topology/HTML combinations on real overlap and valid two-part inputs. **Earlier tree `713ecd37f`:** Core cargo check and binary `--check-build-tree native` passed; the focused Reach supplier test, three CLI Reach tests and three local-asset/Rust-SITE/saved-story tests passed. No full gate or system acceptance is claimed.

## 3. Four execution swimlanes

**STATIC:** Shell and Core are separate processes. The linked collector uses a thread; the collection orchestrator calls Store after the typed reply. Model, Eval and Report run in Core (`src/native/collect/src/run.rs:39–51,77–92,162–184`; `src/native/core/src/engine.rs:189–198,206–232`).

```mermaid
sequenceDiagram
    participant S as Shell
    participant C as Core
    participant L as Collector
    participant U as Client
    U->>S: validate, report, or explore
    S->>C: scan request and options
    C->>C: preflight and prepare scope
    C->>L: typed request on collector thread
    L-->>C: typed reply or collector refusal
    C->>C: orchestrator calls Store admission
    C->>C: Model binds; Eval decides
    C->>C: Report copies typed ruling
    C->>C: system checks identities and aggregates
    opt Topology or HTML requested
        C->>C: publish optional topology
    end
    C-->>S: frame, stopped response, or native failure
    S->>S: validate response or refuse delivery
    alt validate or report
        S-->>U: CLI output and command outcome
    else explore
        S->>S: publish checked SQLite snapshot
        S-->>U: MCP or HTTP query response
    end
```

**UNKNOWN:** B's binding boundary, the #59 effective test-source control, #55 multiple subjects, Studio browser behavior, capped system edge cases and premise approval remain open. The central checks do not prove these paths. No code is identified as removable solely from this diagram.

### Historical trace at `7e8c2e0`

The following preserved trace and the later `324580dcd` trace describe earlier code, not this candidate.

### Historical 7e8 high-level flow

**STATIC IS · integrated pre-freeze `7e8c2e06132c439fafa2677a56f4b0bfcbd87edb`**, tree `bdfe766994f0d043a79d7771fef6a26ccc464ae6`. This is not the published Draft. The diagram shows the traced path, not acceptance. The status table owns finding verdicts.

```mermaid
flowchart LR
    input["Repository and contract"] --> shell["Shell: request"]
    shell --> core["Core: preflight and orchestration"]
    core --> collect["Collect: scope and producer"]
    collect --> store["Store: admission"]
    store --> model["Model: facts and relationships"]
    model --> eval["Eval: rule and run decisions"]
    eval --> report["Report: frame and attribution"]
    report --> frame["Core: frame and system output"]
    report -. "optional topology" .-> topology["Topology: join and cited facts"]
    topology -. "can affect outcome and records" .-> frame
    frame --> reader["Shell: validate"]
    reader --> cli["CLI and gate"]
    reader --> db["Explorer: SQLite"]
    db --> clients["MCP, HTTP and Studio"]
```

**PARTIAL:** Eval decides rules, but Report derives declared-reach FAIL attribution. This is not a second verdict (`src/native/report/src/assumed.rs:99–115,203–225`; `src/native/report/src/ruling.rs:354–355` at this commit). **REFUTED:** an optional view is not isolated from the domain path: collection scope and topology affect work before publication (steps below). No wrong verdict is established by these static traces.

### Historical 7e8 core steps

All paths and line numbers in this section refer to `7e8c2e06132c439fafa2677a56f4b0bfcbd87edb` unless marked otherwise.

1. **PARTIAL · preflight.** Core decodes the scan and turns request errors into a stopped scan (`src/native/core/src/scan.rs:93–110`). A stopped scan is not an architecture verdict.
2. **REFUTED · collection scope.** The Explorer flag changes default test-source exclusion before evaluation when configuration omits it (`src/native/collect/src/lib.rs:308–328`; `src/native/core/src/scan.rs:193–198,219–227`). A four-option execution comparison is **NOT RUN** by the reviewer.
3. **PARTIAL · producer boundary.** Shared collection includes Rust receipt preparation (`src/native/collect/src/rustc_facts_preparation.rs:57–84,95–128`). The common request carries language settings and module-oriented facts (`src/native/facts/src/request.rs:20–43`). Docker/Helm behavior remains **UNKNOWN**.
4. **PARTIAL · admission and model.** Store admits a typed reply and Core builds the model (`src/native/store/src/lib.rs:42–90`; `src/native/core/src/engine.rs:203–243`). Saved Rust `written_sites` need a replay proof; this is not evidence that saved inputs are trusted by default.
5. **PARTIAL · decision.** Eval receives the evidence and holds; Report derives declared-reach attribution (`src/native/eval/src/decide.rs:245–280`; `src/native/report/src/assumed.rs:99–115,203–225`). Eval-to-Report typed attribution remains open. Mixed observed/declared execution is **NOT RUN**.
6. **REFUTED · optional topology.** System calls the topology join only when topology or HTML is requested (`src/native/core/src/scan_system.rs:22–26,54–55`). Duplicate retained IDs can stop that join (`src/native/report/src/topology_join.rs:84–95,119–125`). Separately, topology citations affect which source records the frame publishes (`src/native/core/src/frame_parts.rs:307–325`; `src/native/core/src/collection_frame.rs:142–175`). ON/OFF and cap comparisons are **NOT RUN** independently. An overlap refusal was author-reported; it is not a false PASS.
7. **PARTIAL · frame.** Report copies non-empty applicable premises even for FAIL (`src/native/report/src/ruling_rows.rs:111–138`); the Shell rejects that shape (`src/archkeel/cli/core_trojan_horses.py:99–100`). A real Rust FAIL refusal was author-reported on separate proof `4f8b891e0a75d936dbe55f8f7b0d5e068335f5e0`, not independently replayed.

### Historical 7e8 swimlanes

**STATIC:** the four lanes describe responsibilities, not four operating-system processes. The linked collector runs on a thread. After its typed reply returns, the collection orchestrator calls Store admission in the Core process. Eval is the decision owner; Report attribution is a separate domain judgment (`src/native/collect/src/run.rs:39–51,77–92,162–184`; `src/native/core/src/engine.rs:189–198,206–232` at `7e8c2e06132c439fafa2677a56f4b0bfcbd87edb`).

```mermaid
sequenceDiagram
    participant S as Shell
    participant C as Core
    participant L as Collector
    participant U as Client
    U->>S: validate, report, or explore
    S->>C: scan request and options
    C->>C: preflight contract and inputs
    Note over C: Default test scope can depend on Explorer
    C->>L: typed request on linked collector thread
    L-->>C: typed reply or collector refusal
    C->>C: collection orchestrator calls Store admission
    C->>C: Model binds; Eval decides
    C->>C: Report builds frame and FAIL attribution
    opt Topology or HTML requested
        C->>C: Join topology; cite producer records
        Note over C: Join can stop the run; citations affect published records
    end
    C-->>S: frame, stopped response, or native failure
    S->>S: validate response or refuse delivery
    alt validate or report
        S-->>U: CLI output and command outcome
    else explore
        S->>S: publish checked SQLite snapshot
        S-->>U: MCP or HTTP query response
    end
```

**Later integration, not in this baseline:** A `89923d99d271c83c83cadfe22f2a3b41c78b09e9` restricts FAIL/UNKNOWN passing qualifiers in `src/native/eval/src/decide.rs:132–153,184–193`. Lead cherry-picked it to unpublished `4ef41e9b17cbbd5210e393270d595ced80176440`, tree `e6fcb7f1a46b777acfa900bfa1de9b649463a487`. Terra A reports bounded static removal on A; C reports a real CLI-to-SQLite replay on proof tree `6708b8108c29158b154083336a5cff842d899f12`. Independent execution is **UNKNOWN**. Non-window conditional PASS and approval remain **UNKNOWN**.

**Unintegrated:** A `d4a3c9d3c97b0c94ae8294b95815da134049c199`, tree `1de280359d49b1a047560f7def38e26b7663a7c5`, proposes Eval-owned declared-reach attribution. Terra A retracted the union-algorithm finding: the frame requires the union of supplier IDs after every finding is classified as declaration-only (`schema/archkeel-core-frame-2.schema.json:126–134`; `src/native/report/src/assumed.rs:203–225`; `docs/architecture/decisions/ad-1052-a-contract-declares-a-trojan-horse-site-by-its-name.md:12` at `7e8c2e06132c439fafa2677a56f4b0bfcbd87edb`). The A comment is too strong; an executable two-supplier control is missing. C's copy-only consumer waits for A. The baseline Report attribution is not removed by this claim.

**Unintegrated:** C `d9b2ca117cf8cf9c90f5f0ee63b16c2ef6446992` changes SITE topology and budget totals; Terra C reports bounded static removal, not integrated acceptance (`src/native/report/src/topology_edge_rows.rs:40–56`; `src/native/report/src/topology_join.rs:62–115` at that commit). On B `797848ec1d4c4c8c53ecf6412d67c48544cef73e`, Store reconstructs Python binding semantics separately from the producer (`src/native/store/src/validate.rs:270–395`; `src/native/python/src/survey/call_navigation.rs:54–107,183–274` at that commit). Terra B reports a same-module target swap; execution is **UNKNOWN**. These changes do not describe the baseline or `4ef41e9b`. D's reader is work in progress.

### Historical trace at `324580dcd`

The following preserved trace is historical. Its observations and line numbers are not a claim about `7e8c2e0`.

### Historical high-level flow

**STATIC · frozen at `324580dcd`.** This diagram shows data flow, not imports or a runtime measurement. The owner defines the frame as the authoritative, versioned information contract. The IS path below still makes some decisions before or after that boundary.

```mermaid
flowchart LR
    inputs["Repository and contract"] --> shell["Python shell"]
    shell -->|"scan JSON"| core["Core: preflight and orchestration"]
    inputs --> collect["Linked collector: one per profile"]
    core -->|"typed request"| collect
    cargo["Rust only: Cargo and rustc-facts"] -->|"receipt files"| collect
    collect -->|"typed reply"| store["Store: validate"]
    store --> model["Model: graph and assignment"]
    model --> eval["Eval: verdicts"]
    eval --> report["Report: ruling"]
    report -->|"structured document"| join["Core: join system parts and write"]
    join -->|"one JSON frame"| reader["Shell: check frame"]
    reader --> outputs["CLI, artifacts and gate"]
    reader --> snapshot["Explorer: SQLite projection"]
    snapshot --> clients["MCP, HTTP and Studio"]
```

**STATIC.** The collector runs inside the core. Rust compiler evidence crosses a file boundary. The shell and core cross a process boundary (`src/native/collect/src/run.rs:20–23,41–91,114–134,145–184`; `src/native/collect/src/rustc_facts_preparation.rs:57–84,95–128`; `src/native/core/src/main.rs:117–148,238–267`). The [shell trace](shell.md#2-low-level-is-shell-clients-and-gate) identifies the routes after the frame.

### Historical core steps

| Mark | Step | Input → output and decision |
|---|---|---|
| STATIC | Read request | `scan` reads at most 1 MiB from stdin. `ScanRequest` carries identity and options. The core derives config and contract inputs from disk (`src/native/core/src/main.rs:52–55,117–148`; `src/native/core/src/scan.rs:44–127`). |
| STATIC | Preflight | `Identity` → `PreparedScan` with `Prepared` and one `Usable` tree, or refusal. The parser rejects duplicate keys. The bounded reader follows inside contracts. The system loop finishes preflight before any collector starts. Invalid config is fatal; an unavailable input can yield an undecided part (`src/native/contract/src/json.rs:57–67`; `src/native/core/src/contract.rs:200–215`; `src/native/core/src/scan_contracts.rs:24–58,89–125`; `src/native/core/src/scan.rs:144–178,250–270`). |
| STATIC | Collect | `Request<R>` carries `Snapshot`, `Scope` and one of four settings types. One dispatch selects a bounded thread with a 256 MiB stack. Python uses Ruff, TypeScript uses the embedded tsrs compiler, Dart uses Tree-sitter, and Rust reads syntax and applicable compiler receipts. The reply is typed; Python request version 10 is distinct from the frame version (`src/native/facts/src/request.rs:24–43,245–259`; `src/native/collect/src/run.rs:20–23,41–75,114–184`; `src/native/python/src/parse.rs:111–145`; `src/native/typescript/src/compiler/project.rs`; `src/native/dart/src/parse.rs:30–60`; `src/native/rust/src/collect.rs:34–74,94–106`). |
| STATIC | Measure Rust | Core collect prepares workspace metadata, the check receipts and the compiler analysis receipts (`cargo check --release`, AD-3415). The Rust reader needs verified matching analysis receipts for complete written coverage. Core collect adds indirect calls and adjusts written sites before admission. Missing receipts leave coverage incomplete. A collector panic in a release core aborts the whole response (`src/native/collect/src/rustc_facts_preparation.rs:57–84,95–128`; `src/native/rust/src/type_reach.rs:225–264,299–329`; `src/native/rust/src/builder/written.rs:40–54`; `src/native/collect/src/run.rs:63–91`; `src/native/collect/src/rustc_facts_windowed.rs:12–54`; `src/native/Cargo.toml:61–66`; `src/native/core/src/scan.rs:169–178`). |
| STATIC | Admit and bind | Store admits `Reply` as `Ingested`. Core binds provenance and settings. `Engine` caches `Graph` and `ModelTree`; a producer hold prevents derivation. A baseline budget can change settings after the first derivation (`src/native/store/src/lib.rs:42–90`; `src/native/core/src/scan.rs:312–380`; `src/native/core/src/engine.rs:34–56,203–243,296–330`; `src/native/core/src/dual_run.rs:246–275`). |
| STATIC | Evaluate | `ModelTree` and holds → rule `Outcome`s, UML, built-ins and run verdict. Section rows and ruling share the same rule outcomes. Missing evidence can hold a pass. A linked open window holds an otherwise passing door rule; the inventory rule can fail on the same window (`src/native/core/src/rules.rs:56–133`; `src/native/eval/src/decide.rs:102–150,226–258`; `src/native/eval/src/builtin.rs:24–56,87–126`). |
| STATIC | Assemble and write | Report combines `Ruling` with core `Parts`. System join reads JSON maps, joins part rows and asks eval for the system verdict. It uses a fixed list of keys; absent maps and lists contribute no entries. The core serializes the final document once. Exit 3 means the frame names a gap (`src/native/core/src/dual_run.rs:303–375`; `src/native/core/src/frame_parts.rs:29–60`; `src/native/report/src/engine_frame.rs:73–119`; `src/native/core/src/system.rs:19–83,130–172,274–287`; `src/native/core/src/main.rs:52–55,238–267`). |

**EXECUTABLE · named tests, not run.** Preflight: `the_core_loads_a_nested_contract_tree_once_before_collection`, `a_system_refuses_an_invalid_later_contract_before_any_collection`, `invalid_contracts_do_not_start_a_collector`. Catalog: `catalog_conditions_match_contract_admission` (`src/native/core/src/scan_tests.rs:430`; `src/native/core/src/scan_work_tests.rs:49,158`; `src/native/core/src/rule_catalog.rs:219`). Verdict order: `a_premise_never_softens_a_fail_or_an_unknown`, `the_order_is_fail_unknown_conditional_pass_pass`, `a_run_takes_the_strongest_finding` (`src/native/eval/src/conformity.rs:18,26`; `src/native/eval/src/run.rs:241`).

### Historical execution swimlanes

**STATIC.** Four responsibilities share this path. The collector lane includes linked work and its evidence inputs. A system preflights all parts, then runs the per-part block in order. The shell and client details are in [the shell trace](shell.md#3-client-handoffs).

```mermaid
sequenceDiagram
    participant S as Shell
    participant C as Core
    participant L as Collector
    participant V as Client
    V->>S: validate, report, or explore
    S-->>C: scan request on stdin
    C->>C: preflight config and contract trees
    loop One prepared part at a time
        C->>L: typed request and Rust receipt access when needed
        L->>L: read source and measure facts
        L->>C: typed reply through thread join
        C->>C: store admits, model binds, eval decides, report assembles
    end
    C->>C: join part documents for a system
    C-->>S: one JSON frame, or refusal without frame
    S->>S: check response and bind it to the request
    alt validate or report
        S->>V: CLI output, artifact and command exit
    else explore
        S->>S: project and publish checked snapshot
        S->>V: HTTP or MCP query reply
    end
```

**STATIC.** A warm Explorer session can reuse a pinned snapshot and skip a scan. A cold scan runs through the exchange. A later report request can start a separate scan. Fatal preflight, abnormal native exit and frame rejection stop delivery (`src/native/core/src/scan_contracts.rs:27–58`; `src/archkeel/cli/core_only.py:314–361,372–390`; `src/archkeel/cli/core_frame.py:290–327`; `src/archkeel/cli/core_explorer.py:255–331`).

## 4. Responsibility and interface matrix

**Historical IS:** the matrices and inventories below record `324580dcd` where marked STATIC. DECIDED sections state the target.

| Mark | IS owner | Interface and responsibility |
|---|---|---|
| STATIC | Contract parser | `parse` and the tree loader admit the grammar and references. The catalog reads parser forms and capability limits. The schema tool applies those forms and retains value types from the schema template (`src/native/core/src/contract.rs:200–215`; `src/native/contract/src/catalog.rs:50–85`; `src/native/core/src/rule_catalog.rs:62–103`; `tools/rule_catalog.py:162–216`). |
| STATIC | Collect composition and adapters | `Prepared` → typed `Request<R>` → `Reply`. Adapters select language evidence. Serialization omits live fields, including direct calls and written sites. `GapData.reason` is optional text; a typed reason code and runtime witness can exist on the linked path (`src/native/collect/src/lib.rs:312–365`; `src/native/collect/src/run.rs:41–91,145–184`; `src/native/facts/src/envelope.rs:40–125`; `src/native/facts/src/data/gap_data.rs:17–49`). |
| STATIC | Store and model | Store validates the reply shape, IDs and bindings. Model consumes admitted facts and the contract. It owns module assignment, derives relations, and also checks scope and approval applicability (`src/native/store/src/lib.rs:68–90`; `src/native/model/src/model.rs:125–154,288–299`; `src/native/model/src/gaps.rs:137–174`; `src/native/model/src/scope.rs:49–80`). |
| STATIC | Eval and report | Eval consumes model evidence and returns outcomes. Report encodes the ruling but also classifies hold reasons and computes declared-reach links (`src/native/core/src/rules.rs:79–128`; `src/native/report/src/explain.rs:207–285`; `src/native/report/src/assumed.rs:236–255`). |
| STATIC | Core | Core controls lifecycle, provenance and system join. It also builds bounded Explorer and topology rows. Its topology can label a local target `external` for display, and embeds at most five locations per edge (`src/native/core/src/dual_run.rs:246–275,303–375`; `src/native/core/src/explorer.rs:204–265`; `src/native/core/src/topology_projection.rs:20–25,113–197,333–346,429–449`). For the shell boundary, see [the client matrix](shell.md#4-responsibility-and-interface-matrix). |

## 5. Decision-authority matrix

**STATIC.** This matrix records decision authority at `324580dcd`.

| Decision | IS owner and evidence |
|---|---|
| Grammar, bounds and valid tree | STATIC — Contract parser checks grammar; core owns bounded loading and refusal (`src/native/contract/src/json.rs:57–67`; `src/native/core/src/contract.rs:200–215`; `src/native/core/src/scan_contracts.rs:89–125`). |
| Capability, build permission and available evidence | STATIC — Core `Capability` admits by profile and `rust_facts_configured`; the operator enables builds. Rust prep checks the declared premise and actual toolchain evidence later (`src/native/core/src/capability.rs:53–82,95–158`; `src/native/collect/src/lib.rs:355–365`; `src/native/core/src/scan.rs:264–270`; `src/native/collect/src/rustc_facts_preparation.rs:57–84,104–136`). |
| Evidence class and written or runtime relation | STATIC — Collectors observe and resolve. Python also binds literal loaders, derives closed initialization and annotation sufficiency, and creates direct and constructed-call witnesses. Rust infers handovers. Model classifies gaps as windows (`src/native/python/src/survey/literal.rs:60–117`; `src/native/python/src/survey/mod.rs:154–208,309–350,422–475`; `tools/rustc-facts/src/written_handovers.rs:35–149`; `src/native/model/src/gaps.rs:113–136`). |
| Producer trust, source scope and sufficiency | STATIC — Store validates facts and core controls trust. Collector supplies scope and exclusions; model issues rule-specific `ScopeComplete`. Eval applies holds. UML still uses a global exclusion hold for written completeness (`src/native/store/src/lib.rs:71–90`; `src/native/core/src/engine.rs:203–243`; `src/native/collect/src/lib.rs:326–350`; `src/native/model/src/scope_order.rs:65–132`; `src/native/model/src/scope.rs:49–80`; `src/native/eval/src/lib.rs:134–171`; `src/native/eval/src/uml.rs:64–73`). |
| Human approval and matching | STATIC — Contract stores reviewer metadata and digest. Model matches it to a window, assigns `Window.approval` and can remove a coverage hold. A pattern can contain multiple members; the anchor hashes the ordinal and the matcher hashes the copy count (`src/native/contract/src/window_patterns.rs:131–154,168–224`; `src/native/facts/src/data/gap_data.rs:171–197`; `src/native/model/src/window_patterns.rs:27–130`; `src/native/model/src/gaps.rs:137–171`; `src/native/model/src/gap_effects.rs:192–204`). |
| Premise and allowed effect | STATIC — Model selects rule premises and judges reach and permission. Eval applies them. Report computes `fail_from_declared_reach`. UML applies all graph approvals after its linked-window check (`src/native/model/src/premises.rs:76–151`; `src/native/model/src/door_reach.rs:297–495`; `src/native/model/src/window_effects.rs:16–159`; `src/native/eval/src/decide.rs:102–150,240–247`; `src/native/eval/src/uml.rs:35–61`; `src/native/report/src/assumed.rs:236–255`). |
| Declared-rule verdicts | STATIC — Eval decides and folds findings. Model also makes the `Unused::Fail` judgment. `forbidden_construct` can discard collected violations at the work limit; eval then returns UNKNOWN (`src/native/model/src/published.rs:454–493`; `src/native/eval/src/constructs.rs:15–68`; `src/native/eval/src/decide.rs:226–258`). |
| UML and built-in verdicts | STATIC — Eval decides UML, fixed loads and window inventory. A fixed load can FAIL. An open window FAILs the inventory. Missing evidence can hold other results UNKNOWN. An applicable approval can qualify a pass (`src/native/eval/src/uml.rs:35–73`; `src/native/eval/src/builtin.rs:24–56,87–126`). |
| Run, system and baseline | STATIC — Eval folds FAIL > UNKNOWN > CONDITIONAL PASS > PASS. Core supplies the part summaries and builds a separate baseline comparison (`src/native/eval/src/conformity.rs:26–34`; `src/native/eval/src/run.rs:110–232`; `src/native/core/src/system.rs:35–55,274–287`; `src/native/core/src/dual_run.rs:314–324`; `src/native/core/src/baseline_frame.rs:275–302`). |
| Reason and view classification | STATIC — Report classifies reasons and declared-reach links. Core classifies topology for display; clients classify again in the [shell authority matrix](shell.md#5-decision-authority-matrix) (`src/native/report/src/explain.rs:219–285`; `src/native/report/src/assumed.rs:236–255`; `src/native/core/src/topology_projection.rs:265–292,333–346`). |

## 6. Information contract: frame entities, IDs and fields

**STATIC.** [`archkeel-core-frame-1`](../../schema/archkeel-core-frame-1.schema.json) is generated from `Ruling` and `Parts`. Each client can read a projection. The frame remains the source of domain information (`src/native/core/src/frame_schema.rs:5–12,93–103`; `src/native/report/src/engine_frame.rs:73–119`).

| Mark | Entities and keys | Published reference or missing link |
|---|---|---|
| STATIC | Run, rule result and violation | `rules` uses rule IDs. `details[rule_id][]` and its `evidence[]` connect the rule to locations. The detail has no violation ID, even though eval builds one and the legacy section can serialize it (`src/native/report/src/ruling.rs:90–113`; `src/native/report/src/violation_detail.rs:16–44`; `src/native/eval/src/constructs.rs:42–57`; `src/native/core/src/sections.rs:71–105`). |
| STATIC | Window, approval, pattern and premise | `rule_windows[rule].ids[]` names open linked `Window.id`s. `window_patterns[inventory_rule][pattern_id].accepted.ids[]` names accepted windows. `Window.approval.pattern_id` names that pattern key. `premise_id` is copied into applied `premises[rule][].subject` and `.approval.premise_id`. A general premise row has no `id` (`src/native/model/src/window_approval.rs:12–30`; `src/native/eval/src/decide.rs:102–117`; `src/native/report/src/ruling_rows.rs:46–76,195–216`; `src/native/report/src/assumed.rs:19–44`). |
| STATIC | Coverage gap, window origin and measured fact | A gap-backed window copies the original ID. `collection_gaps` omits it, so there is no keyed join to that list. Explain holds retain some gap IDs. Rust indirect rows have an optional module, and their report anchor supplies the suffix of an indirect window ID. The general window has no `fact_id` or `component_id` (`src/native/model/src/gaps.rs:72–97,195–224,249–272`; `src/native/facts/src/indirect_calls.rs:45–59`; `src/native/core/src/frame_parts.rs:105–133`; `src/native/report/src/explain_audit.rs:99–114,276–303`; `src/native/report/src/ruling.rs:154–175`). |
| STATIC | Site, evidence, definition and owner | `explorer[].{calls,imports,symbols}[].evidence_ids[]`, `Window.evidence[]` and `collection_gaps[].evidence[]` link to `locations` keys. Calls name `source_definition_id` and `target_definition_id` → symbol `id`, when present. `topology.modules[].component` and `components[].parent` link to `components[].id`. A window can carry `file` and `line` instead of evidence IDs (`src/native/core/src/explorer.rs:39–46,123–173,188–201,236–252`; `src/native/core/src/frame_parts.rs:117–131,249–282`; `src/native/model/src/gaps.rs:72–90,215–224,253–268`; `src/native/core/src/topology_projection.rs:55–84,220–230,265–292`). |
| STATIC | Applied reach, system part, interface and baseline | `fail_from_declared_reach[rule_id][]` carries declaration IDs → `trojan_horse_reach[].id`. `system.interfaces[].source/target` link to `system.parts[].id`. `system.parts[].rules[]` names rules. `baseline` stores comparison plus optional output bytes (`src/native/report/src/assumed.rs:72–92,214–255`; `src/native/core/src/frame_parts.rs:368–416`; `src/native/core/src/baseline_frame.rs:55–62`). |

**STATIC.** The table covers every top-level schema field at `324580dcd`. See the [decided projection boundary](#projection-versus-redundancy) for target treatment.

| Frame field | STATIC origin and meaning |
|---|---|
| `protocol`, `engine`, `contract_digest` | Frame version, producer name and contract identity (`src/native/report/src/ruling.rs:306–310`; `src/native/core/src/dual_run.rs:254–257,347–364`). |
| `status`, `rules` | Eval verdict and rule results (`src/native/report/src/ruling.rs:306–311`; `src/native/core/src/rules.rs:79–128`). |
| `details`, `violations` | Violation detail rows and their per-rule counts (`src/native/report/src/ruling.rs:108–116,323–327`; `src/native/report/src/ruling_rows.rs:156–175`). |
| `windows`, `window_inventory` | Model window rows and eval completeness; report adds a count (`src/native/report/src/ruling_rows.rs:156–189,195–216`). |
| `rule_windows`, `window_patterns` | Rule links and expected/accepted pattern coverage (`src/native/report/src/ruling_rows.rs:46–76,195–215`). |
| `premises`, `premise`, `assuming` | Applied rule premises; a collector scope premise; prose about premises (`src/native/report/src/assumed.rs:19–44,74–127`; `src/native/report/src/ruling.rs:265–266,328–332`). |
| `trojan_horse_reach`, `fail_from_declared_reach` | Applied declarations and the basis links for failures (`src/native/report/src/assumed.rs:78–84,197–255`). |
| `rust_indirect_calls`, `platform_coverage` | Rust compiler inventory and coverage for other platforms. The separate indirect report always sets its `approval` field to `None` (`src/native/report/src/ruling.rs:145–177,316–321`). |
| `explained`, `unknown_kinds`, `beyond` | Rule reasons, reason classes and historical comparison context (`src/native/report/src/ruling.rs:108–116,323–327`; `src/native/report/src/ruling_rows.rs:96–102,219–230`). |
| `scope`, `scope_holds`, `excluded_sources` | Run scope, specific holds and excluded paths (`src/native/report/src/ruling.rs:120–130,328–332`). |
| `notes`, `rule_rationales`, `explain` | Run notes, contract rationales, and structured reason and audit rows (`src/native/report/src/assumed.rs:74–79,98–105`; `src/native/core/src/dual_run.rs:310–311,335–346`; `src/native/report/src/explain.rs:207–217,233–258`). |
| `explorer`, `topology` | Selected source and relationship records, and bounded module/component topology (`src/native/core/src/explorer.rs:19–30,216–265`; `src/native/core/src/topology_projection.rs:28–41,113–197`). |
| `measures`, `file_sizes`, `locations` | Measures, file-size inventory and evidence locations keyed by ID (`src/native/core/src/frame_parts.rs:29–47,135–146,249–282`; `src/native/core/src/scan_contracts.rs:61–87`). |
| `collection_gaps`, `gaps`, `unsupported` | Collector limits; rule or command gaps; reasons for unavailable rule, section or report output (`src/native/core/src/frame_parts.rs:43–50,105–133,149–152`; `src/native/core/src/baseline_frame.rs:64–99`; `src/native/report/src/engine_frame.rs:88–105`). |
| `self_test`, `system` | Checked inputs and reply status; system parts, interfaces and status (`src/native/core/src/frame_parts.rs:88–103,154–178,368–416`; `src/native/core/src/dual_run.rs:359–364`). |
| `baseline` | Comparison result and optional `file` bytes (`src/native/core/src/baseline_frame.rs:55–62`). |
| `sections` | Named legacy rows. Live scan requests an empty list; harness can request rows (`src/native/core/src/scan.rs:345–352`; `src/native/core/src/dual_run.rs:105–110,310–313,354–358`). |
| `html` | Optional HTML generated from the frame (`src/native/report/src/engine_frame.rs:99–119`; `src/native/core/src/system.rs:130–136`). |

## 7. Decided target architecture

**DECIDED.** The owner approved D1–D10 at 09:41 UTC and D11–D15 with the D6 precision at 09:45 UTC on 2026-12-03 in `ArchKeel Owner Decisions.md`. The decisions bind round 4. They do not describe the frozen implementation.

ArchQL means ArchKeel and its existing capabilities. It is not a query language or a query engine, and it adds no infrastructure. Discovery, Verification and Intelligence use one architecture.

### Owner decisions

| Decision | DECIDED requirement | Structural cause |
|---|---|---|
| <a id="d1"></a>D1 | Approval, scope, premise, `unused_public` and reach decisions move from model to eval. | [U1](#u1) |
| <a id="d2"></a>D2 | Every eval check returns violations **AND** holds; no either type. | [U2](#u2) |
| <a id="d3"></a>D3 | One approval equals one operation; there is no ordinal, count or group of members in the approval, and ambiguous operations stay unapproved. | [U2](#u2) |
| <a id="d4"></a>D4 | Remove collector value-flow and closed-world proofs; a directly written literal stays a door. | [U1](#u1), [U5](#u5) |
| <a id="d5"></a>D5 | Remove `html` and `assuming` from the frame, put IDs in, link each window to its origin and component or explicit `Unknown`, mark completeness or truncation, and keep derived counts as projections. | [U2](#u2), [U3](#u3), [U4](#u4) |
| <a id="d6"></a>D6 | Client projection is lossless with no client classification; the gate reads status and run outcome, and the CLI semantic check stays a boundary check. | [U1](#u1), [U3](#u3), [U7](#u7) |
| <a id="d6-precision"></a>D6 precision | Studio and MCP consume the same information and domain query semantics; different transport and presentation adapters are allowed, and synthetic display groups never appear as real system components. | [U1](#u1), [U3](#u3), [U4](#u4) |
| <a id="d7"></a>D7 | The publisher builds topology and Explorer projections with truncation markers, clients own labels, and `model::Section` and `Rows` are removed. | [U4](#u4) |
| <a id="d8"></a>D8 | Remove Rust knowledge from core and orchestration; use closed enum registration with no plugins. | [U5](#u5) |
| <a id="d9"></a>D9 | Join system parts by type and remove `_ignored_modules` or make it a collector fact. | [U6](#u6) |
| <a id="d10"></a>D10 | Reviewer identity stays a visible premise, and make gates on the run outcome. | [U7](#u7) |
| <a id="d11"></a>D11 | Discovery runs without a contract and without a verdict; run outcome and architecture verdict are separate, “not evaluated” is not a fifth verdict, and Discovery never replaces requested Verification, which refuses without the required contract. | [U2](#u2), [U7](#u7) |
| <a id="d12"></a>D12 | Observed information, declared intent and domain assignments stay distinguishable; every published relation carries the provenance and evidence needed to interpret it, a Helm chart proves a deployment declaration rather than an executed deployment, and no communication relations are invented. | [U3](#u3), [U6](#u6) |
| <a id="d13"></a>D13 | Shared architecture does not assume every source is a programming language or every entity a module; language collectors are one group of evidence producers, with no generic adapter infrastructure or universal ontology now. | [U5](#u5) |
| <a id="d14"></a>D14 | Collection may follow the use case and needed check scope; not collected, not supported, incompletely collected and completely collected with empty result are different states, with no collect-everything. | [U2](#u2), [U3](#u3) |
| <a id="d15"></a>D15 | Agents may ask and propose contract changes; drafts are neither effective intent nor measured facts, the confirmed contract stays the one persisted source of intended architecture, and a `decided_by` string is no technical identity proof. | [U1](#u1), [U7](#u7) |

### One information model

**DECIDED.** The versioned frame is authoritative for the information it publishes. One authority originates each kind.

| Kind | Authority | Meaning |
|---|---|---|
| Observation | Evidence producer | A measured fact or a stated collection limit. Language collectors form one group of evidence producers. |
| Declaration | Owner, through the confirmed contract | Effective architectural intent. The confirmed contract is its only persisted source. |
| Assignment | Model | A domain relation such as component ownership. Each relation cites its provenance and evidence. |
| Judgment | Eval | A verdict, its basis, and any applied premise. Judgment is optional and present only when Verification is requested and the required contract exists. |
| Proposal | Agent | A draft is a claim. It is never a measured fact or published as intent in the frame. Only human confirmation changes effective intent. |

**DECIDED.** Run outcome and architecture verdict are separate. A completed Discovery run has no architecture verdict. “Not evaluated” is not a fifth verdict. Verification without the required contract is a refusal.

| D14 collection state | DECIDED meaning |
|---|---|
| Not collected | The use case or check did not request that information. |
| Not supported | The evidence producer does not support that information. |
| Incompletely collected | The requested scope was not covered; any observed results remain visible. |
| Completely collected with empty result | The producer covered the requested scope and found no results. Empty requires coverage. |

### Round-4 guardrails

- **DECIDED.** No shared type assumes language is the only source or module is the only entity.
- **DECIDED.** No code reads a missing contract as UNKNOWN.
- **DECIDED.** Every relation published in round 4 carries provenance and the evidence needed to interpret it.
- **DECIDED.** Empty only with coverage.

**DECIDED.** Round 4 does not add Docker, Helm, interview or story features. It establishes the boundaries that keep those features from changing existing authorities.

### Binding round-4 handoffs

**DECIDED · not implemented.** The lane letters identify handoff owners, not new runtime parts.

| Handoff | Required contract |
|---|---|
| B → A and B → C | B owns observations, scoped coverage and witnesses. Carry snapshot, producer, typed fact/site/gap IDs and evidence references. A limit retains measured facts and adds coverage gaps. Distinguish not requested, not supported, partial and complete, including complete with an empty result. Carry publication truncation separately. Source and entity kinds are not limited to languages and modules. Use existing concrete types where possible; no universal ontology. B emits a witness or explicit ambiguity. B emits no approval or ownership. Neither an ordinal nor an occurrence count identifies a witness. |
| A → C | A's model owns assignments and relations to the confirmed contract. These include the window origin and an explicitly unresolved component owner when necessary. A's eval alone decides conformity, scope sufficiency, approval applicability and applied premises. Preserve violations and holds together, including LIMIT after a proven finding. Declaration authority stays with the confirmed, versioned Architecture Contract. |
| C → D | C publishes the authoritative records and references in one versioned frame. C may derive checked projections. It does not invent or reinterpret relationships. D validates and consumes the frame and preserves provenance, IDs and coverage. Studio and MCP share domain query semantics. D never reconstructs missing facts or presents a display node as a real component. |

**DECIDED · D11 end to end.** Bind request mode and run outcome so Discovery cannot satisfy Verification. Completed Discovery requires no contract and has no verdict. Completed Verification has an eval verdict and a confirmed contract binding. Refuse Verification when the required contract is missing. A failed or refused run has no current verdict. No verdict is not UNKNOWN. Transport failure can leave no frame.

**DECIDED · transition.** Use one producer and one consumer path per semantic handoff. Coordinate any breaking contract change. No dual readers, dual writers or temporary compatibility path.

## 8. IS against DECIDED target

### Structural causes

| Cause | STATIC at `324580dcd` | DECIDED correction |
|---|---|---|
| <a id="u1"></a>**U1. Decision authority is distributed.** | Model decides approval, scope, reach and unused-public inputs. Collectors apply value-flow and closed-world proofs. Report interprets holds and reach. Clients classify calls and findings. UML applies every graph approval ([native decisions](#5-decision-authority-matrix), [client decisions](shell.md#5-decision-authority-matrix); `src/native/eval/src/uml.rs:54–60`). | Producers measure, model assigns, eval judges and publisher copies. Clients do not classify. See [D1](#d1), [D4](#d4), [D6](#d6). |
| <a id="u2"></a>**U2. Interfaces cannot carry the domain state.** | Constructs returns `Result<Vec<Violation>, Reason>` and drops proven violations at the row limit. Ordinal/count identify approvals and one pattern can approve several members. Missing HTML fields become empty. `serde(skip)` hides live-only facts from saved replies. The Rust indirect report always emits `approval: None` (`src/native/eval/src/constructs.rs:15–68`; `src/native/facts/src/data/gap_data.rs:171–197`; `src/native/model/src/window_patterns.rs:45–70`; `src/native/contract/src/window_patterns.rs:131–154`; `src/native/report/src/html_frame.rs:17–24`; `src/native/facts/src/envelope.rs:59–94`; `src/native/report/src/ruling.rs:154–175`). | Carry violations and holds together, individual approvals, optional judgment and explicit collection states. Preserve live state in the saved reply. See [D2](#d2), [D3](#d3), [D5](#d5), [D11](#d11), [D14](#d14). |
| <a id="u3"></a>**U3. Known relations and IDs are lost.** | Windows lack general origin and component references; the matcher does not publish candidates and reasons. `collection_gaps` omits the gap ID. SQLite omits approved window objects ([frame references](#6-information-contract-frame-entities-ids-and-fields); `src/native/model/src/window_patterns.rs:45–70,85–130`; `src/native/core/src/frame_parts.rs:105–133`; `src/archkeel/cli/core_explorer.py:122–155`). | Preserve IDs and typed relations, including explicit unknowns. Publish candidate evidence and reasons. Keep the client projection lossless. See [D5](#d5), [D6](#d6), [D12](#d12). |
| <a id="u4"></a>**U4. Presentation is coupled to core and model.** | Core builds view rows and display classes. Model owns `Section` and `Rows`. HTML and premise prose travel in the frame (`src/native/core/src/topology_projection.rs:325–351`; `src/native/model/src/section.rs:33–169`; `src/native/model/src/model.rs:26–30,373–377`; `src/native/report/src/engine_frame.rs:99–119`; `src/native/report/src/assumed.rs:85–92`). | The publisher builds topology and Explorer projections. Clients own labels. Remove `Section` and `Rows` from model. Remove HTML and premise prose from the frame. See [D5](#d5), [D7](#d7). |
| <a id="u5"></a>**U5. Language knowledge leaks into shared parts.** | Core reads the Rust premise and carries Rust report fields. Shared requests name language resolver types. Shared collection orchestration edits Rust evidence (`src/native/core/src/scan.rs:264–270`; `src/native/core/src/system.rs:417–425`; `src/native/facts/src/request.rs:24–43`; `src/native/collect/src/run.rs:63–75`). | Keep Rust knowledge with the producer. Register producers with a closed enum; shared types are not language- or module-only. See [D4](#d4), [D8](#d8), [D13](#d13). |
| <a id="u6"></a>**U6. Assembly uses string keys or facts from outside the frame.** | System join uses a hand-listed set of JSON keys and string scope. Shell `_ignored_modules` derives paths from gap prose and adds Git observations (`src/native/core/src/system.rs:19–83,156–172,274–287`; `src/archkeel/cli/core_only.py:180–208`). | Join typed parts. Remove the shell observation or make it a collector fact with provenance. See [D9](#d9), [D12](#d12). |
| <a id="u7"></a>**U7. Premises are unestablished.** | The digest does not prove reviewer identity. The shared graph uses root declarations, while mounted models use local patterns for page matching. Make accepts exit 2 before checking the saved frame. **UNKNOWN:** the verdict effect of mounted declaration scope and whether that make path can accept a valid frame after a delivery failure (`src/native/contract/src/window_patterns.rs:168–224`; `src/native/core/src/contract.rs:129–164`; `src/native/model/src/model.rs:135–142,173–180`; `Makefile:215–228`; `src/archkeel/cli/core_only.py:389–407`). | Keep reviewer identity as a visible premise and declaration scope explicit. Gate on status and run outcome. Refuse Verification without the required contract. See [D6](#d6), [D10](#d10), [D11](#d11), [D15](#d15). |

### Core component invariants

The invariant column is **DECIDED**. The state applies only to the IS at `324580dcd`.

| ID | DECIDED invariant | IS state and evidence |
|---|---|---|
| C1 | Contract parses each file once. | **holds** — Preflight reads and installs one prepared tree (`src/native/core/src/contract.rs:200–215`; `src/native/core/src/scan_contracts.rs:47–58,89–125`; `src/native/core/src/dual_run.rs:219–235`). |
| C2 | Every declaration has explicit scope: whole scan or mount. | **violated** — Shared reach and pattern inputs come from the root; local page matching uses the mounted contract separately ([U7](#u7)). |
| C3 | One approval equals one operation. | **violated** — One pattern entry and digest cover multiple members ([U2](#u2)). |
| C4 | Draft and confirmed intent are distinct types. | **violated** — Observed-only Explorer writes a draft contract in a temporary copy and scans it through the same contract input (`src/archkeel/cli/core_explorer.py:41–68`; `src/native/core/src/contract.rs:200–215`). |
| A1 | Admission makes one capability decision before collection. | **violated** — Preflight checks the configured flag; the Rust premise that controls legacy eligibility is read later (`src/native/core/src/scan_contracts.rs:47–54`; `src/native/core/src/scan.rs:264–270`; `src/native/collect/src/rustc_facts_preparation.rs:104–128`). |
| A2 | The admission message states the predicate checked. | **violated** — The configured predicate is `rust_type_reach || build_allowed`; the refusal cites build permission and the declared premise (`src/native/collect/src/lib.rs:355–360`; `src/native/core/src/capability.rs:140–157`). |
| A3 | A later failure is missing evidence, not a second admission. | **violated** — Compiler build failures can yield missing receipts, but Rust setup errors can still leave as a collection refusal (`src/native/collect/src/rustc_facts_preparation.rs:68–79,95–97,107–136`; `src/native/collect/src/lib.rs:217–229`; `src/native/core/src/scan.rs:271–299`). |
| K1 | Evidence producers only measure; no value flow or closed-world decision. | **violated** — Python derives closed initialization and annotation sufficiency and builds constructed-call witnesses ([IS decision authority](#5-decision-authority-matrix)). |
| K2 | Empty means covered; use the four D14 states. | **violated** — Live-only fields can disappear in saved replies. The output path can default absent data to empty ([U2](#u2)). |
| K3 | An operation has one unique identity or explicit ambiguity, never an ordinal. | **violated** — The anchor hashes the ordinal; the matcher adds the copy count ([U2](#u2)). |
| K4 | A saved reply equals a linked reply. | **violated** — Serialization omits live-only evidence and limits ([U2](#u2)). |
| S1 | Store admits valid input only and does not judge. | **holds** — Store checks the envelope, records and bindings before returning `Ingested` (`src/native/store/src/lib.rs:68–90`). |
| M1 | Model assigns and does not decide. | **violated** — Model issues scope receipts and makes the approval and unused-public judgments ([U1](#u1)). |
| M2 | Every window has an origin and component, or explicit `Unknown` for a missing relation. | **violated** — The frame lacks general origin and component references ([U3](#u3)). |
| M3 | Model publishes approval candidates and reasons; it does not apply the approval. | **violated** — Model assigns the approval and returns no typed list of candidates with rejection reasons (`src/native/model/src/gaps.rs:137–171`; `src/native/model/src/window_patterns.rs:45–70,85–130`). |
| M4 | Every relation carries its provenance and evidence. | **violated** — Module-to-component topology publishes assignment but no provenance or supporting evidence for that relation (`src/native/core/src/topology_projection.rs:76–84,265–292`). |
| E1 | Eval folds FAIL > UNKNOWN > CONDITIONAL PASS > PASS. | **holds** — The fold and system verdict preserve that order. This does not save findings lost before the fold (`src/native/eval/src/conformity.rs:17–34`; `src/native/eval/src/run.rs:110–119,202–232`). |
| E2 | Every check returns violations AND holds; limits and gaps never erase a proven violation. | **violated** — Constructs can return a limit error after it found violations ([U2](#u2)). |
| E3 | Approval applies only to its unique operation and rules whose read set contains it; ambiguous stays unapproved. | **violated** — UML also applies unrelated approvals; ordinal identity can preserve an old match for a replacement occurrence ([U1](#u1), [U2](#u2)). |
| E4 | One place makes each judgment. | **violated** — Scope and approval decisions are split between model and eval; report interprets decision basis ([U1](#u1)). |
| P1 | Publisher copies decisions without interpretation. | **violated** — Report classifies holds and calculates declared-reach basis ([U1](#u1)). |
| P2 | Publisher keeps stable IDs and resolvable references. | **violated** — `collection_gaps` drops IDs and SQLite changes source reference keys ([U3](#u3), [snapshot projection](shell.md#6-information-contract-snapshot-projection-and-acceptance)). |
| P3 | Every projection declares complete or truncated. | **violated** — Topology has explicit bounds, but `ExplorerPart` has no completeness or truncation marker for the projection (`src/native/core/src/topology_projection.rs:28–41,155–194`; `src/native/core/src/explorer.rs:19–30`). |
| P4 | Only the publisher derives projection values. | **violated** — Core builds view classes and clients compute classification and counts ([U4](#u4), [client decisions](shell.md#5-decision-authority-matrix)). |

## 9. Removal and extension boundaries

### Projection versus redundancy

**DECIDED.** A derived value is allowed when one producer derives it from the source, no consumer treats it as independent truth, and a contradiction is impossible or checked.

| Class | DECIDED treatment |
|---|---|
| Needed projection | Publisher builds topology, Explorer rows and derived counts such as `violations`, `rule_windows.count`, `accepted.count` and `covered_count`. Counts stay projections. An authoritative total and a bounded sample are different information. Keep coverage and truncation explicit. |
| Presentation inside the contract | Remove `html` and `assuming` from the frame. Bind any HTML artifact to its frame. Clients label and visualize published data, including typed display groups. |
| Lossy projection | Replace omission of IDs, approved windows and approval links with lossless publication. Keep the same domain references for all clients; bounded query results identify truncation. |
| Real redundancy | Remove the Rust indirect report's always-empty approval copy, the hand-listed system join and the legacy `model::Section`/`Rows` presentation path. Keep authoritative observations and decisions, including the measured Rust inventory. |
| Boundary case | The CLI semantic check stays a boundary check. It rejects a contradictory or invalid response; it does not produce a verdict. |

### Core removals and preconditions

| DECIDED removal | Required condition |
|---|---|
| Ordinal/count identity and approval groups | Use one unambiguous operation per approval. Keep ambiguous operations unapproved. Do not migrate a group as authorization for its members. |
| Model's scope, approval, premise, reach and unused-public judgments; collector value-flow and closed-world proofs | Eval makes each judgment once from published evidence. A directly written literal stays a door. A limit never discards a violation. |
| `model::Section`, `Rows` and their presentation path; `html` and `assuming` in the frame | Publisher exposes required domain information with stable references. Consumers render labels and prose without model or core presentation dispatch. |
| Rust knowledge in shared orchestration and the string-keyed system join | The Rust producer supplies checked evidence. Typed parts keep identity, outcome, status, scope and coverage before encoding. |

### Extension boundaries

| Extension | STATIC today | DECIDED target boundary |
|---|---|---|
| New evidence source: language, or later Docker or Helm | Shared `Request<R>` names language resolver types; core already carries Rust-specific premise and report paths. The current dispatcher selects a language collector (`src/native/facts/src/request.rs:24–43`; `src/native/collect/src/run.rs:145–184`; [U5](#u5)). | Add a producer and register it with a closed enum. No plugins, generic adapter infrastructure or universal ontology. A later Helm producer reports a deployment declaration, not execution or invented communication. Docker and Helm are outside round 4. |
| New client, MCP query, Studio view, agent story or contract interview | The shell and client boundaries are traced in [Extension boundaries](shell.md#extension-boundaries). | All consume the one information model. An interview agent produces proposals only; the owner confirms the contract. |

**STATIC.** The generated component graph below records imports. Use the diagrams above for execution.

<!-- archkeel-component-graph -->
```mermaid
flowchart LR
    n_41["report"]
    n_42["dart-parse"]
    n_43["pytext"]
    n_41 --> n_5
    n_41 --> n_31
    n_41 --> n_1
    n_41 --> n_4
    n_0["build"]
    n_1["contract"]
    n_2["core"]
    n_3["dart-grammar"]
    n_4["facts"]
    n_5["model"]
    n_6["rs-builder"]
    n_7["rs-edges"]
    n_8["rs-entry"]
    n_9["rs-flow"]
    n_10["rs-modules"]
    n_11["rs-reply"]
    n_12["rs-text"]
    n_13["rs-workspace"]
    n_14["snapshot"]
    n_15["store"]
    n_16["ts-declarations"]
    n_17["ts-discover"]
    n_19["ts-entry"]
    n_20["ts-flow"]
    n_21["ts-input"]
    n_22["ts-parse"]
    n_23["ts-records"]
    n_24["ts-resolve"]
    n_25["ts-script-deps"]
    n_28["ts-tree"]
    n_29["ts-walk"]
    n_30["wire"]
    n_31["eval"]
    n_32["dart-text"]
    n_33["dart-discover"]
    n_34["dart-records"]
    n_35["dart-dump"]
    n_36["dart-entry"]
    n_37["py-text"]
    n_38["py-parse"]
    n_39["py-dump"]
    n_40["py-entry"]
    n_44["py-scope"]
    n_45["py-inputs"]
    n_46["py-survey"]
    n_47["py-reply"]
    n_49["py-tree"]
    n_50["py-unparse"]
    n_10 --> n_12
    n_10 --> n_13
    n_10 --> n_14
    n_11 --> n_10
    n_11 --> n_14
    n_11 --> n_30
    n_11 --> n_4
    n_11 --> n_6
    n_13 --> n_14
    n_15 --> n_4
    n_16 --> n_21
    n_16 --> n_28
    n_17 --> n_14
    n_17 --> n_21
    n_19 --> n_0
    n_19 --> n_14
    n_19 --> n_20
    n_19 --> n_30
    n_19 --> n_4
    n_2 --> n_0
    n_2 --> n_1
    n_2 --> n_15
    n_2 --> n_5
    n_2 --> n_31
    n_53["collect"]
    n_54["dart-survey"]
    n_2 --> n_53
    n_53 --> n_4
    n_53 --> n_15
    n_53 --> n_8
    n_53 --> n_19
    n_53 --> n_40
    n_53 --> n_36
    n_53 --> n_14
    n_53 --> n_43
    n_2 --> n_4
    n_2 --> n_41
    n_36 --> n_30
    n_19 --> n_23
    n_20 --> n_14
    n_20 --> n_17
    n_20 --> n_21
    n_20 --> n_22
    n_20 --> n_23
    n_20 --> n_24
    n_20 --> n_25
    n_20 --> n_29
    n_20 --> n_30
    n_20 --> n_4
    n_22 --> n_16
    n_22 --> n_21
    n_22 --> n_28
    n_22 --> n_29
    n_23 --> n_16
    n_23 --> n_21
    n_23 --> n_22
    n_23 --> n_30
    n_23 --> n_4
    n_24 --> n_14
    n_24 --> n_17
    n_24 --> n_21
    n_25 --> n_21
    n_28 --> n_21
    n_29 --> n_21
    n_29 --> n_28
    n_29 --> n_4
    n_30 --> n_4
    n_5 --> n_1
    n_5 --> n_15
    n_5 --> n_4
    n_6 --> n_10
    n_6 --> n_12
    n_6 --> n_13
    n_6 --> n_4
    n_7 --> n_10
    n_7 --> n_12
    n_7 --> n_13
    n_7 --> n_14
    n_7 --> n_4
    n_7 --> n_6
    n_8 --> n_0
    n_8 --> n_14
    n_8 --> n_30
    n_8 --> n_4
    n_8 --> n_9
    n_8 --> n_11
    n_9 --> n_10
    n_9 --> n_11
    n_9 --> n_13
    n_9 --> n_14
    n_9 --> n_4
    n_9 --> n_6
    n_9 --> n_7
    n_31 --> n_1
    n_31 --> n_4
    n_31 --> n_5
    n_33 --> n_14
    n_33 --> n_4
    n_33 --> n_32
    n_34 --> n_4
    n_34 --> n_33
    n_34 --> n_32
    n_35 --> n_14
    n_35 --> n_32
    n_35 --> n_33
    n_35 --> n_34
    n_36 --> n_4
    n_36 --> n_14
    n_36 --> n_0
    n_36 --> n_35
    n_38 --> n_4
    n_38 --> n_37
    n_39 --> n_14
    n_39 --> n_37
    n_39 --> n_38
    n_40 --> n_4
    n_40 --> n_45
    n_40 --> n_14
    n_40 --> n_30
    n_40 --> n_0
    n_40 --> n_39
    n_32 --> n_43
    n_42 --> n_3
    n_42 --> n_32
    n_34 --> n_43
    n_34 --> n_42
    n_35 --> n_42
    n_36 --> n_43
    n_36 --> n_3
    n_54 --> n_4
    n_54 --> n_14
    n_54 --> n_30
    n_54 --> n_32
    n_54 --> n_33
    n_54 --> n_42
    n_54 --> n_34
    n_35 --> n_54
    n_36 --> n_54
    n_44 --> n_4
    n_44 --> n_14
    n_45 --> n_4
    n_45 --> n_14
    n_39 --> n_4
    n_46 --> n_4
    n_46 --> n_14
    n_46 --> n_37
    n_46 --> n_38
    n_46 --> n_44
    n_46 --> n_45
    n_47 --> n_4
    n_47 --> n_14
    n_47 --> n_30
    n_47 --> n_45
    n_47 --> n_46
    n_40 --> n_46
    n_40 --> n_47
    n_50 --> n_4
    n_50 --> n_49
    n_52["py-module"]
    n_52 --> n_4
    n_52 --> n_37
    n_52 --> n_44
    n_52 --> n_43
    n_46 --> n_52
    n_46 --> n_55
    n_46 --> n_50
    n_55["py-declare"]
    n_55 --> n_4
    n_55 --> n_52
    n_40 --> n_43
    n_56["core-baseline"]
    n_57["core-contract"]
    n_58["core-engine"]
    n_59["core-frame"]
    n_60["core-hygiene"]
    n_61["core-requests"]
    n_78["core-decode"]
    n_62["eval-decide"]
    n_63["eval-rules"]
    n_64["eval-violation"]
    n_65["model-graph"]
    n_66["model-match"]
    n_67["model-proof"]
    n_68["model-run"]
    n_69["model-selection"]
    n_70["model-terms"]
    n_71["model-uml"]
    n_72["report-build"]
    n_73["report-check"]
    n_74["report-frame"]
    n_75["report-page"]
    n_76["report-payload"]
    n_77["report-ruling"]
    n_79["rs-type-reach"]
    n_2 --> n_59
    n_2 --> n_61
    n_56 --> n_1
    n_56 --> n_4
    n_56 --> n_5
    n_56 --> n_65
    n_56 --> n_67
    n_56 --> n_68
    n_56 --> n_41
    n_56 --> n_77
    n_56 --> n_15
    n_56 --> n_73
    n_56 --> n_70
    n_56 --> n_76
    n_57 --> n_1
    n_57 --> n_5
    n_57 --> n_70
    n_78 --> n_57
    n_58 --> n_1
    n_58 --> n_57
    n_58 --> n_31
    n_58 --> n_4
    n_58 --> n_5
    n_58 --> n_68
    n_58 --> n_41
    n_58 --> n_77
    n_58 --> n_15
    n_58 --> n_53
    n_58 --> n_65
    n_58 --> n_70
    n_59 --> n_1
    n_59 --> n_56
    n_59 --> n_57
    n_59 --> n_58
    n_59 --> n_60
    n_59 --> n_78
    n_59 --> n_4
    n_59 --> n_5
    n_59 --> n_41
    n_59 --> n_15
    n_60 --> n_53
    n_60 --> n_1
    n_60 --> n_57
    n_60 --> n_4
    n_60 --> n_5
    n_60 --> n_65
    n_60 --> n_68
    n_60 --> n_70
    n_61 --> n_53
    n_61 --> n_1
    n_61 --> n_56
    n_61 --> n_57
    n_61 --> n_58
    n_61 --> n_59
    n_61 --> n_60
    n_61 --> n_78
    n_61 --> n_4
    n_61 --> n_5
    n_61 --> n_15
    n_61 --> n_65
    n_31 --> n_62
    n_31 --> n_63
    n_31 --> n_64
    n_31 --> n_67
    n_31 --> n_68
    n_62 --> n_1
    n_62 --> n_64
    n_62 --> n_5
    n_62 --> n_67
    n_63 --> n_1
    n_63 --> n_64
    n_63 --> n_4
    n_63 --> n_5
    n_63 --> n_65
    n_63 --> n_68
    n_63 --> n_66
    n_64 --> n_1
    n_64 --> n_4
    n_64 --> n_5
    n_64 --> n_65
    n_5 --> n_65
    n_5 --> n_66
    n_5 --> n_67
    n_5 --> n_68
    n_5 --> n_69
    n_5 --> n_70
    n_5 --> n_71
    n_65 --> n_1
    n_65 --> n_4
    n_65 --> n_70
    n_65 --> n_15
    n_66 --> n_1
    n_66 --> n_4
    n_66 --> n_65
    n_66 --> n_68
    n_66 --> n_69
    n_66 --> n_70
    n_67 --> n_1
    n_67 --> n_4
    n_67 --> n_65
    n_67 --> n_66
    n_67 --> n_68
    n_67 --> n_69
    n_67 --> n_70
    n_68 --> n_1
    n_68 --> n_4
    n_68 --> n_65
    n_68 --> n_69
    n_68 --> n_70
    n_68 --> n_15
    n_69 --> n_1
    n_69 --> n_4
    n_69 --> n_65
    n_69 --> n_70
    n_70 --> n_1
    n_70 --> n_4
    n_71 --> n_1
    n_71 --> n_65
    n_71 --> n_66
    n_71 --> n_67
    n_71 --> n_68
    n_71 --> n_70
    n_41 --> n_72
    n_41 --> n_76
    n_41 --> n_77
    n_72 --> n_1
    n_72 --> n_31
    n_72 --> n_5
    n_72 --> n_73
    n_73 --> n_5
    n_73 --> n_76
    n_74 --> n_75
    n_75 --> n_4
    n_75 --> n_76
    n_77 --> n_1
    n_77 --> n_31
    n_77 --> n_62
    n_77 --> n_5
    n_77 --> n_65
    n_77 --> n_67
    n_77 --> n_68
    n_77 --> n_72
    n_77 --> n_73
    n_77 --> n_74
    n_77 --> n_76
    n_77 --> n_4
    n_61 --> n_41
    n_41 --> n_74
    n_79 --> n_4
    n_6 --> n_79
    n_9 --> n_79
    n_57 --> n_71
    n_58 --> n_64
    n_59 --> n_65
    n_59 --> n_74
    n_59 --> n_77
    n_77 --> n_69
    n_77 --> n_70
    n_77 --> n_71
    n_62 --> n_65
    n_62 --> n_68
    n_62 --> n_70
```
