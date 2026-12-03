# The native workspace

The Rust workspace in `native/` holds the collectors that read source for Archkeel.
Archkeel checks this workspace with its own Rust collector and the contract in
`native/architecture-contract.json` ([AD-335](decisions/ad-335-archkeel-checks-the-rust-of-native-with-its-own-contract.md)).
Run `make self-check` to check it. The target runs the system check, which scans this workspace as its Rust core part,
which the core decides ([AD-432](decisions/ad-432-the-rust-core-is-the-only-decision-path.md)).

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
| `archkeel-typescript-collector` | Reads TypeScript source and returns typed facts in the core (AD-406). | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-pytext`, `archkeel-build-support` |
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
The three self-contracts use `file_size` to enforce the 500-line limit.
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
collectors (`native/collect/src/run.rs:58–62,79–91,145–163`).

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
  --engine-command 'native/target/debug/archkeel-core dual-run'"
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
  --engine-command 'native/target/debug/archkeel-core dual-run'"
```

The core also decides `external_dependency_scope` and `complete_external_scope`
([AD-372](decisions/ad-372-the-core-projects-the-edges-and-decides-the-external-rule-kinds.md)).
When the request names `dependency_edges`, the frame holds the edge rows without the ranks of S3
in `edges`, and the harness compares them with the Python engine on every case. The S2 run:

```bash
make dual-run DUAL_RUN_ARGS="--sections violations,dependency_edges \
  --families external_dependency_scope,complete_external_scope \
  --engine-command 'native/target/debug/archkeel-core dual-run'"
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
namespace, and no trust field. The core reads the profile from the reply and takes the pinned
standard library of that profile. The `code_digest` of a reply is public text that the caller can
write: `check::stage_one_shell_trust` catches a stale build, not a forgery. In stage 1 the trust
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
The store validates the typed reply. The core checks the producer identity and code digest.
The frame records the request or refusal under `collect`. A release collector panic aborts the
whole core, including a system scan. The shell reports execution failure without a verdict.

`--self-test` compares what the core read: the rule ids and
kinds of the contract bytes against the verdict map, and the reply that the store accepts. A
part that is not ported answers with the slice that ports it, never with an empty result.

<a id="execution-architecture"></a>

## 1. High-level IS architecture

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

**STATIC.** The collector runs inside the core. Rust compiler evidence crosses a file boundary. The shell and core cross a process boundary (`native/collect/src/run.rs:20–23,41–91,114–134,145–184`; `native/collect/src/rustc_facts_preparation.rs:57–84,95–128`; `native/core/src/main.rs:117–148,238–267`). The [shell trace](shell.md#2-low-level-is-shell-clients-and-gate) identifies the routes after the frame.

## 2. Low-level IS: core steps

| Mark | Step | Input → output and decision |
|---|---|---|
| STATIC | Read request | `scan` reads at most 1 MiB from stdin. `ScanRequest` carries identity and options. The core derives config and contract inputs from disk (`native/core/src/main.rs:52–55,117–148`; `native/core/src/scan.rs:44–127`). |
| STATIC | Preflight | `Identity` → `PreparedScan` with `Prepared` and one `Usable` tree, or refusal. The parser rejects duplicate keys. The bounded reader follows inside contracts. The system loop finishes preflight before any collector starts. Invalid config is fatal; an unavailable input can yield an undecided part (`native/contract/src/json.rs:57–67`; `native/core/src/contract.rs:200–215`; `native/core/src/scan_contracts.rs:24–58,89–125`; `native/core/src/scan.rs:144–178,250–270`). |
| STATIC | Collect | `Request<R>` carries `Snapshot`, `Scope` and one of four settings types. One dispatch selects a bounded thread with a 256 MiB stack. Python uses Ruff, TypeScript and Dart use Tree-sitter, and Rust reads syntax and applicable compiler receipts. The reply is typed; Python request version 10 is distinct from the frame version (`native/facts/src/request.rs:24–43,245–259`; `native/collect/src/run.rs:20–23,41–75,114–184`; `native/python/src/parse.rs:111–145`; `native/typescript/src/parse.rs:76–107`; `native/dart/src/parse.rs:30–60`; `native/rust/src/collect.rs:34–74,94–106`). |
| STATIC | Measure Rust | Core collect prepares workspace metadata and check/release receipts. The Rust reader needs verified matching release receipts for complete written coverage. Core collect adds indirect calls and adjusts written sites before admission. Missing receipts leave coverage incomplete. A collector panic in a release core aborts the whole response (`native/collect/src/rustc_facts_preparation.rs:57–84,95–128`; `native/rust/src/type_reach.rs:225–264,299–329`; `native/rust/src/builder/written.rs:40–54`; `native/collect/src/run.rs:63–91`; `native/collect/src/rustc_facts_windowed.rs:12–54`; `native/Cargo.toml:61–66`; `native/core/src/scan.rs:169–178`). |
| STATIC | Admit and bind | Store admits `Reply` as `Ingested`. Core binds provenance and settings. `Engine` caches `Graph` and `ModelTree`; a producer hold prevents derivation. A baseline budget can change settings after the first derivation (`native/store/src/lib.rs:42–90`; `native/core/src/scan.rs:312–380`; `native/core/src/engine.rs:34–56,203–243,296–330`; `native/core/src/dual_run.rs:246–275`). |
| STATIC | Evaluate | `ModelTree` and holds → rule `Outcome`s, UML, built-ins and run verdict. Section rows and ruling share the same rule outcomes. Missing evidence can hold a pass. A linked open window holds an otherwise passing door rule; the inventory rule can fail on the same window (`native/core/src/rules.rs:56–133`; `native/eval/src/decide.rs:102–150,226–258`; `native/eval/src/builtin.rs:24–56,87–126`). |
| STATIC | Assemble and write | Report combines `Ruling` with core `Parts`. System join reads JSON maps, joins part rows and asks eval for the system verdict. It uses a fixed list of keys; absent maps and lists contribute no entries. The core serializes the final document once. Exit 3 means the frame names a gap (`native/core/src/dual_run.rs:303–375`; `native/core/src/frame_parts.rs:29–60`; `native/report/src/engine_frame.rs:73–119`; `native/core/src/system.rs:19–83,130–172,274–287`; `native/core/src/main.rs:52–55,238–267`). |

**EXECUTABLE · named tests, not run.** Preflight: `the_core_loads_a_nested_contract_tree_once_before_collection`, `a_system_refuses_an_invalid_later_contract_before_any_collection`, `invalid_contracts_do_not_start_a_collector`. Catalog: `catalog_conditions_match_contract_admission` (`native/core/src/scan_tests.rs:430`; `native/core/src/scan_work_tests.rs:49,158`; `native/core/src/rule_catalog.rs:219`). Verdict order: `a_premise_never_softens_a_fail_or_an_unknown`, `the_order_is_fail_unknown_conditional_pass_pass`, `a_run_takes_the_strongest_finding` (`native/eval/src/conformity.rs:18,26`; `native/eval/src/run.rs:241`).

## 3. Four execution swimlanes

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

**STATIC.** A warm Explorer session can reuse a pinned snapshot and skip a scan. A cold scan runs through the exchange. A later report request can start a separate scan. Fatal preflight, abnormal native exit and frame rejection stop delivery (`native/core/src/scan_contracts.rs:27–58`; `src/archkeel/cli/core_only.py:314–361,372–390`; `src/archkeel/cli/core_frame.py:290–327`; `src/archkeel/cli/core_explorer.py:255–331`).

## 4. Responsibility and interface matrix

| Mark | IS owner | Interface and responsibility |
|---|---|---|
| STATIC | Contract parser | `parse` and the tree loader admit the grammar and references. The catalog reads parser forms and capability limits. The schema tool applies those forms and retains value types from the schema template (`native/core/src/contract.rs:200–215`; `native/contract/src/catalog.rs:50–85`; `native/core/src/rule_catalog.rs:62–103`; `tools/rule_catalog.py:162–216`). |
| STATIC | Collect composition and adapters | `Prepared` → typed `Request<R>` → `Reply`. Adapters select language evidence. Serialization omits live fields, including direct calls and written sites. `GapData.reason` is optional text; a typed reason code and runtime witness can exist on the linked path (`native/collect/src/lib.rs:312–365`; `native/collect/src/run.rs:41–91,145–184`; `native/facts/src/envelope.rs:40–125`; `native/facts/src/data/gap_data.rs:17–49`). |
| STATIC | Store and model | Store validates the reply shape, IDs and bindings. Model consumes admitted facts and the contract. It owns module assignment, derives relations, and also checks scope and approval applicability (`native/store/src/lib.rs:68–90`; `native/model/src/model.rs:125–154,288–299`; `native/model/src/gaps.rs:137–174`; `native/model/src/scope.rs:49–80`). |
| STATIC | Eval and report | Eval consumes model evidence and returns outcomes. Report encodes the ruling but also classifies hold reasons and computes declared-reach links (`native/core/src/rules.rs:79–128`; `native/report/src/explain.rs:207–285`; `native/report/src/assumed.rs:236–255`). |
| STATIC | Core | Core controls lifecycle, provenance and system join. It also builds bounded Explorer and topology rows. Its topology can label a local target `external` for display, and embeds at most five locations per edge (`native/core/src/dual_run.rs:246–275,303–375`; `native/core/src/explorer.rs:204–265`; `native/core/src/topology_projection.rs:20–25,113–197,333–346,429–449`). For the shell boundary, see [the client matrix](shell.md#4-responsibility-and-interface-matrix). |

## 5. Decision-authority matrix

Every TARGET cell is a **PROPOSED TARGET** for the owner's joint decision.

| Decision | IS owner and evidence | TARGET owner |
|---|---|---|
| Grammar, bounds and valid tree | STATIC — Contract parser checks grammar; core owns bounded loading and refusal (`native/contract/src/json.rs:57–67`; `native/core/src/contract.rs:200–215`; `native/core/src/scan_contracts.rs:89–125`). | Contract owns validity. Core executes the load and reports the result. |
| Capability, build permission and available evidence | STATIC — Core `Capability` admits by profile and `rust_facts_configured`; the operator enables builds. Rust prep checks the declared premise and actual toolchain evidence later (`native/core/src/capability.rs:53–82,95–158`; `native/collect/src/lib.rs:355–365`; `native/core/src/scan.rs:264–270`; `native/collect/src/rustc_facts_preparation.rs:57–84,104–136`). | Adapter reports supported evidence and limits. Contract admission uses one capability interface. Operator retains build permission. Eval judges actual coverage. |
| Evidence class and written or runtime relation | STATIC — Collectors observe and resolve. Python also binds literal loaders, derives closed initialization and annotation sufficiency, and creates direct and constructed-call witnesses. Rust infers handovers. Model classifies gaps as windows (`native/python/src/survey/literal.rs:60–117`; `native/python/src/survey/mod.rs:154–208,309–350,422–475`; `tools/rustc-facts/src/written_handovers.rs:35–149`; `native/model/src/gaps.rs:113–136`). | Collector owns observations and language bindings. Model owns normalized relations and assignment. Eval owns policy conclusions about evidence. |
| Producer trust, source scope and sufficiency | STATIC — Store validates facts and core controls trust. Collector supplies scope and exclusions; model issues rule-specific `ScopeComplete`. Eval applies holds. UML still uses a global exclusion hold for written completeness (`native/store/src/lib.rs:71–90`; `native/core/src/engine.rs:203–243`; `native/collect/src/lib.rs:326–350`; `native/model/src/scope_order.rs:65–132`; `native/model/src/scope.rs:49–80`; `native/eval/src/lib.rs:134–171`; `native/eval/src/uml.rs:64–73`). | Store and core keep admission and trust checks. Model supplies the read set, exclusions and evidence gaps. Eval decides sufficiency for that read set. |
| Human approval and matching | STATIC — Contract stores reviewer metadata and digest. Model matches it to a window, assigns `Window.approval` and can remove a coverage hold. A pattern can contain multiple members; the anchor hashes the ordinal and the matcher hashes the copy count (`native/contract/src/window_patterns.rs:131–154,168–224`; `native/facts/src/data/gap_data.rs:171–197`; `native/model/src/window_patterns.rs:27–130`; `native/model/src/gaps.rs:137–171`; `native/model/src/gap_effects.rs:192–204`). | Independent human reviewer owns the individual decision. Collector supplies a witness. Eval decides applicability and scope effect once. Ambiguity stays unapproved; no ordinal or family approval. |
| Premise and allowed effect | STATIC — Model selects rule premises and judges reach and permission. Eval applies them. Report computes `fail_from_declared_reach`. UML applies all graph approvals after its linked-window check (`native/model/src/premises.rs:76–151`; `native/model/src/door_reach.rs:297–495`; `native/model/src/window_effects.rs:16–159`; `native/eval/src/decide.rs:102–150,240–247`; `native/eval/src/uml.rs:35–61`; `native/report/src/assumed.rs:236–255`). | Contract records declared premises. Model publishes their relations and observed effects. Eval selects premises used by each decision and publishes the declared-reach basis. |
| Declared-rule verdicts | STATIC — Eval decides and folds findings. Model also makes the `Unused::Fail` judgment. `forbidden_construct` can discard collected violations at the work limit; eval then returns UNKNOWN (`native/model/src/published.rs:454–493`; `native/eval/src/constructs.rs:15–68`; `native/eval/src/decide.rs:226–258`). | Eval owns all rule decisions. A known violation survives a work limit; an incomplete search cannot prove absence. |
| UML and built-in verdicts | STATIC — Eval decides UML, fixed loads and window inventory. A fixed load can FAIL. An open window FAILs the inventory. Missing evidence can hold other results UNKNOWN. An applicable approval can qualify a pass (`native/eval/src/uml.rs:35–73`; `native/eval/src/builtin.rs:24–56,87–126`). | Eval retains these verdicts. Use only a linked, applicable approval to qualify a result. |
| Run, system and baseline | STATIC — Eval folds FAIL > UNKNOWN > CONDITIONAL PASS > PASS. Core supplies the part summaries and builds a separate baseline comparison (`native/eval/src/conformity.rs:26–34`; `native/eval/src/run.rs:110–232`; `native/core/src/system.rs:35–55,274–287`; `native/core/src/dual_run.rs:314–324`; `native/core/src/baseline_frame.rs:275–302`). | Eval retains architecture verdicts. The baseline comparator owns its separate result. A typed join supplies complete part status and scope without a second policy. |
| Reason and view classification | STATIC — Report classifies reasons and declared-reach links. Core classifies topology for display; clients classify again in the [shell authority matrix](shell.md#5-decision-authority-matrix) (`native/report/src/explain.rs:219–285`; `native/report/src/assumed.rs:236–255`; `native/core/src/topology_projection.rs:265–292,333–346`). | Eval publishes rule reasons and basis. Model publishes graph semantics. Presentation owns wording and layout only. |

## 6. Information contract: frame entities, IDs and fields

**STATIC.** [`archkeel-core-frame-1`](../../schema/archkeel-core-frame-1.schema.json) is generated from `Ruling` and `Parts`. Each client can read a projection. The frame remains the source of domain information (`native/core/src/frame_schema.rs:5–12,93–103`; `native/report/src/engine_frame.rs:73–119`).

| Mark | Entities and keys | Published reference or missing link |
|---|---|---|
| STATIC | Run, rule result and violation | `rules` uses rule IDs. `details[rule_id][]` and its `evidence[]` connect the rule to locations. The detail has no violation ID, even though eval builds one and the legacy section can serialize it (`native/report/src/ruling.rs:90–113`; `native/report/src/violation_detail.rs:16–44`; `native/eval/src/constructs.rs:42–57`; `native/core/src/sections.rs:71–105`). |
| STATIC | Window, approval, pattern and premise | `rule_windows[rule].ids[]` names open linked `Window.id`s. `window_patterns[inventory_rule][pattern_id].accepted.ids[]` names accepted windows. `Window.approval.pattern_id` names that pattern key. `premise_id` is copied into applied `premises[rule][].subject` and `.approval.premise_id`. A general premise row has no `id` (`native/model/src/window_approval.rs:12–30`; `native/eval/src/decide.rs:102–117`; `native/report/src/ruling_rows.rs:46–76,195–216`; `native/report/src/assumed.rs:19–44`). |
| STATIC | Coverage gap, window origin and measured fact | A gap-backed window copies the original ID. `collection_gaps` omits it, so there is no keyed join to that list. Explain holds retain some gap IDs. Rust indirect rows have an optional module, and their report anchor supplies the suffix of an indirect window ID. The general window has no `fact_id` or `component_id` (`native/model/src/gaps.rs:72–97,195–224,249–272`; `native/facts/src/indirect_calls.rs:45–59`; `native/core/src/frame_parts.rs:105–133`; `native/report/src/explain_audit.rs:99–114,276–303`; `native/report/src/ruling.rs:154–175`). |
| STATIC | Site, evidence, definition and owner | `explorer[].{calls,imports,symbols}[].evidence_ids[]`, `Window.evidence[]` and `collection_gaps[].evidence[]` link to `locations` keys. Calls name `source_definition_id` and `target_definition_id` → symbol `id`, when present. `topology.modules[].component` and `components[].parent` link to `components[].id`. A window can carry `file` and `line` instead of evidence IDs (`native/core/src/explorer.rs:39–46,123–173,188–201,236–252`; `native/core/src/frame_parts.rs:117–131,249–282`; `native/model/src/gaps.rs:72–90,215–224,253–268`; `native/core/src/topology_projection.rs:55–84,220–230,265–292`). |
| STATIC | Applied reach, system part, interface and baseline | `fail_from_declared_reach[rule_id][]` carries declaration IDs → `trojan_horse_reach[].id`. `system.interfaces[].source/target` link to `system.parts[].id`. `system.parts[].rules[]` names rules. `baseline` stores comparison plus optional output bytes (`native/report/src/assumed.rs:72–92,214–255`; `native/core/src/frame_parts.rs:368–416`; `native/core/src/baseline_frame.rs:55–62`). |

The table covers every top-level schema field. An assessment applies to its information. It does not fix a new wire shape. Every keep, projection or removal is a **PROPOSED TARGET** unless marked **UNKNOWN**.

| Frame field | STATIC origin and meaning | Assessment |
|---|---|---|
| `protocol`, `engine`, `contract_digest` | Frame version, producer name and contract identity (`native/report/src/ruling.rs:306–310`; `native/core/src/dual_run.rs:254–257,347–364`). | Keep each. |
| `status`, `rules` | Eval verdict and rule results (`native/report/src/ruling.rs:306–311`; `native/core/src/rules.rs:79–128`). | Keep both. |
| `details`, `violations` | Violation detail rows and their per-rule counts (`native/report/src/ruling.rs:108–116,323–327`; `native/report/src/ruling_rows.rs:156–175`). | Keep `details`. Remove `violations` counts only if details are complete and consumers can count them. |
| `windows`, `window_inventory` | Model window rows and eval completeness; report adds a count (`native/report/src/ruling_rows.rs:156–189,195–216`). | Keep records and explicit completeness. Project the count only from a complete list of findings for that inventory. |
| `rule_windows`, `window_patterns` | Rule links and expected/accepted pattern coverage (`native/report/src/ruling_rows.rs:46–76,195–215`). | Keep rule links, expected counts and accepted IDs while supported. Project `rule_windows.count` and `accepted.count` from complete ID lists. |
| `premises`, `premise`, `assuming` | Applied rule premises; a collector scope premise; prose about premises (`native/report/src/assumed.rs:19–44,74–127`; `native/report/src/ruling.rs:265–266,328–332`). | Keep both structured inputs with stable identity. Render `assuming` in presentation. |
| `trojan_horse_reach`, `fail_from_declared_reach` | Applied declarations and the basis links for failures (`native/report/src/assumed.rs:78–84,197–255`). | Keep both relations with their IDs. Project `covered_count` from the complete `covered` list. |
| `rust_indirect_calls`, `platform_coverage` | Rust compiler inventory and coverage for other platforms. The separate indirect report always sets its `approval` field to `None` (`native/report/src/ruling.rs:145–177,316–321`). | Keep the measured inventory and coverage. Join real approval state by ID; retire the always-empty copy after migration. |
| `explained`, `unknown_kinds`, `beyond` | Rule reasons, reason classes and historical comparison context (`native/report/src/ruling.rs:108–116,323–327`; `native/report/src/ruling_rows.rs:96–102,219–230`). | Keep each meaning. Give the class and reason one owner. |
| `scope`, `scope_holds`, `excluded_sources` | Run scope, specific holds and excluded paths (`native/report/src/ruling.rs:120–130,328–332`). | Keep all three. Distinguish insufficiency from an observed open window. |
| `notes`, `rule_rationales`, `explain` | Run notes, contract rationales, and structured reason and audit rows (`native/report/src/assumed.rs:74–79,98–105`; `native/core/src/dual_run.rs:310–311,335–346`; `native/report/src/explain.rs:207–217,233–258`). | Keep each. Publish reason links from their owners; render prose from those records. |
| `explorer`, `topology` | Selected source and relationship records, and bounded module/component topology (`native/core/src/explorer.rs:19–30,216–265`; `native/core/src/topology_projection.rs:28–41,113–197`). | Keep each domain fact and relation. Move view labels, layout grouping, samples and budgets to an explicit projection. |
| `measures`, `file_sizes`, `locations` | Measures, file-size inventory and evidence locations keyed by ID (`native/core/src/frame_parts.rs:29–47,135–146,249–282`; `native/core/src/scan_contracts.rs:61–87`). | Keep each. Preserve source evidence IDs across projections. |
| `collection_gaps`, `gaps`, `unsupported` | Collector limits; rule or command gaps; reasons for unavailable rule, section or report output (`native/core/src/frame_parts.rs:43–50,105–133,149–152`; `native/core/src/baseline_frame.rs:64–99`; `native/report/src/engine_frame.rs:88–105`). | Keep all meanings. Retain the collector gap ID. Consolidate only overlapping `unsupported.rules` and `gaps` after mapping scope, kind, reason and action. |
| `self_test`, `system` | Checked inputs and reply status; system parts, interfaces and status (`native/core/src/frame_parts.rs:88–103,154–178,368–416`; `native/core/src/dual_run.rs:359–364`). | Keep each. Keep part membership, capability and scope explicit. |
| `baseline` | Comparison result and optional `file` bytes (`native/core/src/baseline_frame.rs:55–62`). | Keep comparison. Send `baseline.file` as an artifact when the write interface can carry it. |
| `sections` | Named legacy rows. Live scan requests an empty list; harness can request rows (`native/core/src/scan.rs:345–352`; `native/core/src/dual_run.rs:105–110,310–313,354–358`). | **UNKNOWN U1.** Keep pending proof of consumer parity before selecting a replacement. |
| `html` | Optional HTML generated from the frame (`native/report/src/engine_frame.rs:99–119`; `native/core/src/system.rs:130–136`). | Send as a separate artifact bound to the same frame. |

## 7. Justified target architecture

1. **PROPOSED TARGET.** Publish a typed frame with stable references. Model publishes assignment and normalized relations. Eval publishes verdict, reason and applied premise links. Keep explicit coverage and missing IDs so a query can return UNKNOWN without inventing a fact.
2. **PROPOSED TARGET.** Match one human approval to one uniquely identified operation and measured effect. Reject ambiguous identity. Report rejected candidates and why. Retain the observation if the approval does not apply.
3. **PROPOSED TARGET.** Keep adapters behind one typed collection interface. Put language settings and Rust syntax/receipt reconciliation with the adapter. Add a language by adding that adapter and registering it at the composition root. Keep contract validity, configured capability and evidence sufficiency distinct.
4. **PROPOSED TARGET.** Join typed system parts before encoding. Retain one versioned frame and explicit additive or versioned migrations. Keep HTML, CLI and Explorer views downstream. New views of published data need no model registry, core dispatch or second scan.

## 8. IS against TARGET: evidence and open decisions

| Mark | IS finding or digest correction | PROPOSED TARGET |
|---|---|---|
| REFUTED | **E1/E2.** Collect is not the only crate that names a language. Core reads the Rust premise and copies the Rust report field. The capability refusal text says permission and premise, but admission reads `rust_type_reach || build_allowed`. Later legacy-check eligibility and actual receipt production are separate predicates, not a second invocation of the same admission check (`native/collect/src/lib.rs:7–13,355–360`; `native/core/src/scan.rs:264–270`; `native/core/src/system.rs:417–425`; `native/core/src/capability.rs:140–157`; `native/collect/src/rustc_facts_preparation.rs:104–136`). | Put language-specific policy behind the capability and adapter interface. Give each refusal the reason for the predicate it actually checked. |
| REFUTED | **E3.** TypeScript and Dart headers name more sections than these replies write. Both write imports and unknowns. Dart also sets live fields. Version 10 identifies the Python request, not the native compressed reply, which uses 11 (`native/typescript/src/collect.rs:5–11`; `native/typescript/src/records.rs:38–48,92–110`; `native/dart/src/import_survey/reply.rs:5–6,53–105`; `native/facts/src/protocol.rs:24–48`). | Generate capability descriptions from the admitted reply contract. Keep live facts explicit. |
| REFUTED | **E4/E5.** Central eval does not give eval sole approval authority. Model matches and changes scope. A pattern can approve several distinct members. B2 rejects duplicate anchors and invalidates a prior match when the copy count changes, but equal count with a replaced occurrence can preserve its ordinal and match. UML can qualify a pass with an unrelated graph approval ([authority evidence](#5-decision-authority-matrix)). | Use individual identity without ordinals. Move applicability and qualification to eval. |
| REFUTED | **E5/E6.** A batch can lose known construct violations and become UNKNOWN. Report is not pure rendering: it interprets holds and declared reach. HTML row decoding defaults missing fields to empty values. The collector gap ID exists upstream and is dropped in the frame. The digest field list also omits `protocol`; it is a schema field (`native/eval/src/constructs.rs:15–68`; `native/eval/src/decide.rs:226–231`; `native/report/src/explain.rs:219–285`; `native/report/src/assumed.rs:236–255`; `native/report/src/html_frame.rs:17–24`; `native/core/src/frame_parts.rs:105–133`; `native/report/src/ruling.rs:83–85`). | Keep observed failures under limits. Publish explicit reason classes, IDs and coverage, then render. |
| STATIC | **E2/E4 clarification.** The shared graph uses root reach and patterns. A mounted model reads its own patterns for page-boundary matching and its own inventory. Some gaps carry module evidence. That does not establish an owner or source fact for every window. The matcher also returns no typed candidate or rejection list (`native/core/src/contract.rs:129–164`; `native/model/src/graph.rs:103–116,140–158`; `native/model/src/model.rs:125–154,173–180`; `native/model/src/gaps.rs:45–65,72–97,232–272`; `native/model/src/window_patterns.rs:45–70,85–130`). | Publish supported owner relations and failed approval matches. Represent missing and ambiguous links explicitly. |

| UNKNOWN | What remains to decide or verify |
|---|---|
| U1 — Legacy sections and compatibility | Which harness and external consumers still need the old rows, and whether the frame replaces their IDs, ordering and semantics. Blocks removal of the section path and affected fields. |
| U2 — Reviewer independence | The digest verifies entry content. The parser checks nonempty `approved_by`, not reviewer identity or independence (`native/contract/src/window_patterns.rs:168–224`). Blocks a decision on approval admission and migration. |
| U3 — Mounted contract effect | Shared graph needs use root reach and patterns; mounted models add local page-pattern and inventory decisions. The verdict effect is unknown. Establish parity before moving those decisions. |
| U4 — Baseline cost | Baseline settings can cause a second derivation. Its runtime cost and the cost of retaining typed relations were not measured (`native/core/src/dual_run.rs:263–275`). The cost of the second derivation blocks a performance-based removal decision. |
| U5 — Identity and ownership coverage | Which non-ordinal witnesses distinguish observations across edits, and which outside, ambiguous or synthetic operations have a unique model owner. Blocks full window-query coverage and automatic approval migration. |
| U6 — Record completeness and compatibility | Whether violation details and retained IDs cover all published counts, and which versioned clients need the old fields or present bounds. Blocks dropping counts or changing the contract. |
| U7 — Collector decision boundary | Which current Python and Rust inference steps can reduce to observations without losing a written relation or making an open one appear closed. Blocks removing those proof paths. |

## 9. Removal candidates and preconditions

| PROPOSED TARGET removal | Precondition |
|---|---|
| Ordinal/count approval identity and multi-member approval entries | An individual witness identifies a unique operation across allowed edits. Tests reject same-item copies and replacement occurrences. Migrate or review old approvals; do not broaden them. |
| Model's verdict-shaped scope, permission and unused-public judgments; report's premise and hold classification | Eval consumes typed evidence and reproduces all justified decisions. Include mounts, open windows, declared effects, incomplete coverage and a found violation under a limit. |
| `model::Section`, uninhabited `Rows`, core section dispatch and JSON-to-typed conversion | Establish U1. Preserve any used records in the frame or version the change. The live scan already asks for no sections (`native/model/src/section.rs:33–169`; `native/model/src/model.rs:26–30,373–377`; `native/core/src/sections.rs:22–105`; `native/core/src/topology.rs:30–165`; `native/core/src/frame_parts.rs:71–85`; `native/core/src/scan.rs:345–352`). |
| Hand-listed JSON join, Rust-specific report keys in core, and shared orchestration rewriting Rust evidence | Typed joining retains part identity, refusals, coverage and every contract field. The Rust adapter produces the same verified evidence, including missing receipt behavior. |
| Inline artifacts, prose, derived counts and duplicate gap shape | Meet the field preconditions in [Information contract](#6-information-contract-frame-entities-ids-and-fields). Bind artifacts to the producing frame. Version the contract and migrate readers first. |
| Saved collector wire paths and legacy inference paths with no owner or consumer | Inventory all uses. Show a supported replacement for any harness or fixture. Prove U7 before removing a path that changes evidence or verdicts. |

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
    n_19 --> n_43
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
