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
| `archkeel-collect` | Reads the repository configuration and derives the collection request. Starts the installed Rust or TypeScript worker, or runs a linked Python or Dart collector. Gives the store the typed reply (AD-406, AD-896). | `archkeel-store`, `archkeel-wire`, `archkeel-facts`, `archkeel-snapshot`, `archkeel-python-collector`, `archkeel-dart-collector` |
| `archkeel-build-support` | The helper that the `build.rs` of each collector calls: the digest of the sources. | no crate of the workspace |
| `archkeel-pytext` | The text rules of Python `str` that more than one collector repeats, such as `str.splitlines` (AD-327). | no crate of the workspace |
| `archkeel-dart-grammar` | Gives the Dart grammar: the vendored C parser of tree-sitter-dart 0.1.0, the grammar of the Python collector (AD-342). It does not parse; only the Dart collector uses it (`deny.toml`). | no crate of the workspace |
| `archkeel-dart-collector` | Reads Dart source. It holds discovery (AD-365), request decoding (AD-368), syntax and sites (AD-369, AD-376), SDK checks (AD-387), declarations (AD-392) and complete collection assembly from typed resolver answers (AD-400) and the typed import survey of one package with its own resolver (AD-454). `archkeel-collect` links its library. | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-pytext`, `archkeel-dart-grammar`, `archkeel-build-support` |
| `archkeel-typescript-collector` | Reads TypeScript source. Its binary serves the private worker channel and the public collector protocol (AD-896). | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-pytext`, `archkeel-build-support` |
| `archkeel-rust-collector` | Reads Rust source. Its binary serves the private worker channel and the public collector protocol (AD-881). | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-build-support` |
| `archkeel-python-collector` | Reads Python source with `ruff_python_parser`, pinned exactly ([AD-334](decisions/ad-334-the-native-python-collector-reads-the-interpreter-from-the-request.md)). Slice 1c-2d: the reply of the import survey, which the host does not read yet. | `archkeel-wire`, `archkeel-snapshot`, `archkeel-facts`, `archkeel-build-support` |

A collector crate never uses another collector crate. Only a collector crate uses a parser crate.
Only `archkeel-collect` uses a collector crate, and only `archkeel-core` uses `archkeel-collect`.
`archkeel-collect` uses only `facts`, `store`, `wire`, `snapshot` and the collectors, and a collector uses no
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
The public wire reply omits these statements. The private Rust worker frame carries them (AD-881).

Slice S11 decides `forbidden_construct` from construct and typing-signal facts (AD-408).
A known occurrence can FAIL with incomplete coverage. Absence needs the existing scope proof,
a matching receipt and a complete construct capability. A partial capability remains UNKNOWN.
The store still refuses Python replies; recorded-input unit tests do not change that boundary.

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
collection request. For Rust and TypeScript it starts the executable beside the core and reads
one private frame. The component graph shows imports, not these process calls. The store validates
the typed reply. The core checks the producer identity and code digest. The frame has a `collect`
part: the derived request, which the shell compares with
its own request field by field, or the refusal that names the part. Stage 1 stays on.

`--self-test` compares what the core read: the rule ids and
kinds of the contract bytes against the verdict map, and the reply that the store accepts. A
part that is not ported answers with the slice that ports it, never with an empty result.

### Execution architecture at `ccfdb8ca1`

1. **System context.** A person, agent or CI job calls `archkeel validate`. The CLI reads a Git worktree and starts the native core. `archkeel explore` serves Studio over local HTTP. A separate MCP entry can query its store. Report Explorer runs in the report page. The [system contract](architecture-system.json) lists the code parts.
2. **Components.** Use the generated graph below and the component view in the [ArchKeel report](../explorer.md). The component edges show imports, not process calls.
3. **Execution.** The diagrams show a standalone scan for each language. A system scan runs the same part requests in order in one core process. It passes the part results to eval for the system verdict (`native/core/src/scan.rs:127–159`, `native/core/src/system.rs:35–70`, `native/eval/src/run.rs:146–162`).
4. **Data and decisions.** The contract states the rules. Collectors supply facts and limits. The in-memory store checks the typed reply. The model binds facts to the contract. Eval owns the rule, UML, run and system verdicts on this path. Report requests those decisions and writes the frame. The [shell](shell.md#validate-and-explorer-at-runtime) checks and presents it.

**Notation.** A box identifies one OS process per invocation. Repeated Cargo and compiler launches use the same diagram participants. Each participant inside a box names an in-process responsibility. A solid arrow calls an in-process responsibility. A dashed arrow crosses a process or file boundary. File participants name storage, not processes. `[static path:line]` refers to this commit. All arrows are **static only** unless an observation is named. The diagrams group repository inputs under one file participant per scan. Git identity, shell pipes and Explorer storage are expanded on the [shell page](shell.md#validate-and-explorer-at-runtime).

**Shared branches.** Each `prepare` reads the config and root contract and follows the mounted contracts before collection. Retired contract syntax and known capability refusals stop collection. An ordinary `ContractState::Refused`, such as a parse error classified as non-retired, can still reach collection: `prepared_tree` returns no usable contract and the capability check has nothing to check. The engine parses the contract again and records its refusal. A collector parse-work refusal is another path. A syntax error in a source file can instead be a gap in an otherwise valid reply (`native/core/src/contract.rs:149–162`, `native/core/src/scan_contracts.rs:62–79`, `native/core/src/scan.rs:222–244,285–289`, `native/core/src/dual_run.rs:250–261,308–325`).

**Shared verdicts.** Eval folds FAIL > UNKNOWN > CONDITIONAL PASS > PASS. A proved violation or an open window gives FAIL. Missing evidence can give UNKNOWN. A complete, conforming run needs a proof. An applicable approved window qualifies a passing result and carries its premise. An approval does not override a proved violation or unrelated missing evidence. The report writes the result in the frame and can embed HTML when requested. A launch or protocol refusal is separate from a rule verdict (`native/eval/src/builtin.rs:93–137`, `native/eval/src/run.rs:88–132`, `native/report/src/ruling.rs:249–307`, `native/core/src/dual_run.rs:367–372`, `native/core/src/main.rs:248–273`).

#### Four scan paths at a glance

**Static evidence.** Each lane shows one standalone scan. The lanes do not imply concurrent scans.
Boxes with process names group in-process steps. A repeated process name in a lane denotes the
same process. Solid arrows stay in process. Dashed arrows cross a process or file boundary.
Requests across process boundaries use JSON on stdin. Sibling workers return compressed replies on stdout.
Arrows show the flow of data; report calls eval. The Rust compiler group runs before the worker.
It writes JSONL receipts, which the core uses during collection. The numbered tags mark review findings.

```mermaid
%%{init: {"flowchart": {"nodeSpacing": 18, "rankSpacing": 24, "padding": 10}}}%%
flowchart LR
    %% Blank label lines give each step the same height across the four lanes.
    subgraph rust["Rust"]
        direction TB
        subgraph rshell["Python CLI"]
            r1["Validate<br/>2nd decode at delivery [1]"]
        end
        subgraph rcore_in["archkeel-core"]
            direction TB
            r2["Contract and capability<br/>Late refusal [2]"]
            r3["Collection: prepare facts<br/>Cargo metadata ×2 [4]<br/>Receipt copy needed? [4]"]
            r2 --> r3
        end
        subgraph rcomp["Compiler processes"]
            r4["rustup / Cargo<br/>Driver with rustc<br/>Release door rows [6]"]
        end
        subgraph rworker["archkeel-rust-collector"]
            r5["Rust syntax, facts and wire<br/>Worker boundary needed? [5]<br/>Compressed reply"]
        end
        subgraph rcore_out["archkeel-core"]
            direction TB
            r6["Model and store: merged facts<br/>2nd parse and capability check [3]"]
            r7["Eval"]
            r8["Report<br/>Drives eval [11]<br/>2nd verdict field [12]"]
            r6 --> r7 --> r8
        end
        r1 -.-> r2
        r3 -.-> r4
        r4 ~~~ r5
        r3 -.-> r5
        r4 -.-> r6
        r5 -.-> r6
    end

    subgraph python["Python"]
        direction TB
        subgraph pshell["Python CLI"]
            p1["Validate<br/>2nd decode at delivery [1]"]
        end
        subgraph pcore_in["archkeel-core"]
            direction TB
            p2["Contract and capability<br/>Late refusal [2]"]
            p3["Collection: in-process thread<br/>Request JSON round trip [7]<br/>#160;"]
            p2 --> p3
        end
        subgraph pparse["archkeel-core"]
            p4["Ruff parser and resolver<br/>Repeated binding [8]<br/>#160;"]
        end
        subgraph pfacts["archkeel-core"]
            p5["Facts: typed reply<br/>#160;<br/>#160;"]
        end
        subgraph pcore_out["archkeel-core"]
            direction TB
            p6["Model and store<br/>2nd parse and capability check [3]"]
            p7["Eval"]
            p8["Report<br/>Drives eval [11]<br/>#160;"]
            p6 --> p7 --> p8
        end
        p1 -.-> p2
        p3 --> p4 --> p5 --> p6
    end

    subgraph typescript["TypeScript"]
        direction TB
        subgraph tshell["Python CLI"]
            t1["Validate<br/>2nd decode at delivery [1]"]
        end
        subgraph tcore_in["archkeel-core"]
            direction TB
            t2["Contract and capability<br/>Late refusal [2]"]
            t3["Collection: start worker<br/>Worker boundary needed? [5]<br/>#160;"]
            t2 --> t3
        end
        subgraph tparse["archkeel-typescript-collector"]
            t4["Tree-sitter and resolver<br/>Config and script parsed again [9]<br/>#160;"]
        end
        subgraph tfacts["archkeel-typescript-collector"]
            t5["Facts and wire<br/>Page loads and imports<br/>Compressed reply"]
        end
        subgraph tcore_out["archkeel-core"]
            direction TB
            t6["Model and store<br/>2nd parse and capability check [3]"]
            t7["Eval"]
            t8["Report<br/>Drives eval [11]<br/>#160;"]
            t6 --> t7 --> t8
        end
        t1 -.-> t2
        t3 -.-> t4
        t4 --> t5
        t5 -.-> t6
    end

    subgraph dart["Dart"]
        direction TB
        subgraph dshell["Python CLI"]
            d1["Validate<br/>2nd decode at delivery [1]"]
        end
        subgraph dcore_in["archkeel-core"]
            direction TB
            d2["Contract and capability<br/>Late refusal [2]"]
            d3["Collection: in-process thread<br/>Request JSON round trip [7]<br/>#160;"]
            d2 --> d3
        end
        subgraph dparse["archkeel-core"]
            d4["Tree-sitter and Dart C grammar<br/>#160;<br/>#160;"]
        end
        subgraph dfacts["archkeel-core"]
            d5["Facts: typed reply<br/>Test and dump gap index [10]<br/>#160;"]
        end
        subgraph dcore_out["archkeel-core"]
            direction TB
            d6["Model and store<br/>2nd parse and capability check [3]"]
            d7["Eval"]
            d8["Report<br/>Drives eval [11]<br/>#160;"]
            d6 --> d7 --> d8
        end
        d1 -.-> d2
        d3 --> d4 --> d5 --> d6
    end

    %% Link the lanes, not their steps, to preserve their internal direction.
    rust ~~~ python ~~~ typescript ~~~ dart
```

In the table, **Same** means the same operation across all four lanes. Differences name the part
that changes.

| Step | Rust | Python | TypeScript | Dart |
|---|---|---|---|---|
| Validate | Same | Same | Same | Same |
| Contract and capability | Door rules need compiler facts | No kind filter at this check | Rejects symbol-dependent contract items | Rejects symbol-dependent contract items |
| Collection | Compiler receipts when enabled, then sibling worker | Bounded in-process thread | Sibling worker without compiler receipts | Bounded in-process thread |
| Parser or compiler | Compiler driver and worker syntax scan | Ruff parser | TypeScript and JavaScript Tree-sitter grammars | Tree-sitter with linked Dart C grammar |
| Facts and wire | JSONL receipts and compressed worker reply | Typed reply via thread join | Compressed worker reply with page facts | Typed reply via thread join |
| Model | Reads merged written and indirect call evidence | Binds imports, constructs and runtime sites | Binds page loads under a contract premise | Binds directive, package and SDK evidence |
| Eval | Same | Same | Same | Same |
| Report | Also emits the Rust indirect-call comparison verdict | Same frame and optional HTML | Same frame and optional HTML | Same frame and optional HTML |

**Static references for the tags**

1. **Second decode.** The CLI decodes the frame again for delivery. Eval, report and CLI also represent status at separate stages; the delivery decode does not decide a new status (`native/eval/src/run.rs:88–132`, `native/report/src/ruling.rs:249–307`, `src/archkeel/cli/core_only.py:332–381`).
2. **Late refusal.** A non-retired parse refusal can reach collection (`native/core/src/scan_contracts.rs:62–79`, `native/core/src/scan.rs:230–244`).
3. **Second parse and capability check.** The engine reloads the contract and checks capability against the reply (`native/core/src/dual_run.rs:225–264`, `native/core/src/engine.rs:187–199`).
4. **Cargo metadata twice; receipt copy needed?** The two member paths can query the same manifest. The need to copy receipts remains open; the copy separates the reader from the writable cache (`native/collect/src/rustc_facts.rs:424–446`, `native/collect/src/rustc_facts_members.rs:240–292`, `native/collect/src/rustc_facts_cache.rs:153–162`).
5. **Worker boundary needed?** The separate workers isolate aborts. The current need for that separation, its environment and memory limits, and its private frame remains open. Installed worker digest checks depend on this split (`src/archkeel/cli/core_only.py:332–352`, `native/collect/src/worker.rs:46–81`, `native/wire/src/worker.rs:398–445`).
6. **Release door rows.** The indirect reader skips these rows. The Rust worker reads them from the same release receipt when it receives a descriptor and verifies the matching release configuration. It is unproven that the emission is unnecessary on paths without the descriptor (`native/collect/src/rustc_facts_indirect.rs:345–359`, `native/rust/src/type_reach.rs:313–318,353–391`).
7. **Request JSON round trip.** Core serializes the request, then the linked adapter decodes it in the same process (`native/collect/src/lib.rs:319–324`, `native/collect/src/run.rs:154–175`).
8. **Repeated Python binding.** The outside pass repeats binding for an extended set. It does not prove that the application reaches that code (`native/python/src/survey/outside.rs:183–199,295–337,404–437`).
9. **TypeScript parses again.** The config loader reads `tsconfig` for options and again for references. The page scan caches script inspection per page, so another page can parse the same script again (`native/typescript/src/config.rs:66–112`, `native/typescript/src/page_loads.rs:58–180`).
10. **Dart gap index.** The production survey builds a named-gap index for tests and dumps. The typed reply takes the gap records without that index (`native/dart/src/import_survey.rs:86–153`, `native/dart/src/import_survey/reply.rs:45–101`).
11. **Report drives eval.** Report prepares the inputs and calls eval. Eval owns the verdict (`native/report/src/ruling.rs:232–307`).
12. **Second verdict field.** The Rust indirect-call field records a comparison. It does not decide the run or apply approvals (`native/eval/src/builtin.rs:140–177`, `native/report/src/ruling.rs:304–320`).

**Observed evidence.** See the [earlier Rust lock comparison](#rust) below. It does not measure
the costs or scheduling in this overview.

#### Rust

`R` denotes `$ARCHKEEL_FACTS_CACHE`, or `~/.cache/archkeel/rustc-facts`. The work key includes the toolchain, driver source and scan identity. The driver invokes `rustc_driver` in its own process. It does not start another `rustc` to perform the wrapped compilation. It can start a separate `rustc --print sysroot` if no sysroot was supplied (`tools/rustc-facts/src/main.rs:87–106,121–142`, `tools/rustc-facts/src/out.rs:134–147`).

```mermaid
sequenceDiagram
    actor U as CLI caller
    box archkeel shell (Python)
        participant S as CLI (in-process)
    end
    box archkeel-core
        participant C as scan and collect (in-process)
        participant M as store and model (in-process)
        participant E as eval, verdict authority (in-process)
        participant P as report (in-process)
    end
    box rustup
        participant T as toolchain launch (in-process)
    end
    box cargo
        participant A as workspace and build (in-process)
    end
    box archkeel-rustc-facts
        participant D as rustc driver and compiler fact source (in-process)
    end
    box rustc
        participant R as ordinary compiler or sysroot probe (in-process)
    end
    box second archkeel-core
        participant V as same-key waiter (in-process)
    end
    box archkeel-rust-collector
        participant W as worker and syntax collector (in-process)
    end
    participant F as files / config, contract, Cargo.toml, Cargo.lock, .rs
    participant K as cache R/work.lock, R/work.progress, R/driver-target and R/channel-sha/target/release
    participant B as cache R/work-v2/key.lock, key.progress, key/config/{raw,target} and key/indirect-release/target
    participant Q as receipts R/descriptors/pid-id/descriptor.json, config/unit.jsonl and indirect/config/unit.jsonl

    U-->>S: argv archkeel validate --config native/archkeel.toml, caller supplies, CLI parses [static src/archkeel/cli/core_only.py:50]
    S-->>C: argv scan and stdin JSON, shell serializes, core decodes [static src/archkeel/cli/core_only.py:332–352, native/core/src/main.rs:117–137]
    C-->>F: file TOML and JSON, project supplies bytes, prepare and contract decode [static native/collect/src/lib.rs:292–341, native/core/src/scan_contracts.rs:44–99]
    alt Retired contract syntax or known unsupported capability
        C-->>S: stderr refusal JSON and exit code 2, core writes, shell decodes [static native/core/src/main.rs:136–141,250–273, src/archkeel/cli/core_frame.py:163–177]
    else Collection path
        opt Compiler facts requested and operator allows builds
            opt Driver binary not in cache
                C-->>K: file lock, core acquires by handle [static native/collect/src/rustc_facts.rs:96–105]
                activate C
                Note over C,K: Other cold driver builds wait. Acquire facts_lock.rs:48–59. Guard releases by closing its File at scope exit, facts_lock.rs:16–28 and rustc_facts.rs:90–144.
                C-->>K: file driver sources, core writes embedded bytes [static native/collect/src/rustc_facts.rs:110–115]
                C-->>T: argv rustup run channel cargo build, core supplies arguments, rustup reads them [static native/collect/src/rustc_facts.rs:115–129, native/collect/src/rustc_facts_command.rs:29–42]
                T-->>A: argv offline build with target path, rustup forwards, Cargo parses [static native/collect/src/rustc_facts_command.rs:29–42, native/collect/src/rustc_facts.rs:116–129]
                A-->>R: argv driver build, Cargo supplies flags, rustc compiles [static native/collect/src/rustc_facts.rs:115–129]
                R-->>A: compiler exit status, Cargo reads [static native/collect/src/rustc_facts.rs:129–142]
                A-->>K: file driver binary in driver-target, Cargo build writes, core copies and renames [static native/collect/src/rustc_facts.rs:127–135]
                A-->>C: exit code, Cargo process result read by core [static native/collect/src/rustc_facts.rs:129–138]
                deactivate C
            end
            C-->>B: file per-key lock, core acquires by handle [static native/collect/src/rustc_facts.rs:415–420, native/collect/src/rustc_facts_cache.rs:44–47]
            activate C
            Note over C,B: The holder releases at rustc_facts.rs:475 or on error return. Guard drop closes the file, facts_lock.rs:16–28.
            par Holder prepares compiler receipts
            C-->>F: file Cargo.lock bytes, core hashes [static native/collect/src/rustc_facts.rs:421–423]
            C-->>T: argv workspace metadata, core sets manifest, rustup parses [static native/collect/src/rustc_facts.rs:424–437]
            T-->>A: argv Cargo subcommand and config, rustup forwards, Cargo parses [static native/collect/src/rustc_facts_command.rs:29–42]
            A-->>C: stdout metadata JSON and exit code, Cargo writes, core reads member set [static native/collect/src/rustc_facts.rs:433–441]
            loop First the full legacy check pass if enabled, then the full release pass, each in config order
                C-->>B: member list TSV, registry and target and log paths, core prepares, driver and Cargo use [static native/collect/src/rustc_facts_members.rs:186–226, native/collect/src/rustc_facts.rs:319–364, native/collect/src/rustc_facts_indirect.rs:40–85]
                C-->>T: argv clean when required and check or release build, core sets flags and paths, rustup parses [static native/collect/src/rustc_facts.rs:319–367, native/collect/src/rustc_facts_indirect.rs:40–85]
                T-->>A: argv Cargo subcommand and config, rustup forwards, Cargo parses [static native/collect/src/rustc_facts_command.rs:29–42]
                A-->>D: argv rustc path and flags plus wrapper settings for workspace units, Cargo supplies, driver parses [static native/collect/src/rustc_facts.rs:338–364, native/collect/src/rustc_facts_indirect.rs:66–83, tools/rustc-facts/src/main.rs:81–106,121–140]
                opt No sysroot flag, non-probe wrapper call
                    D-->>R: argv --print sysroot, driver supplies, rustc parses [static tools/rustc-facts/src/main.rs:87–103, tools/rustc-facts/src/out.rs:134–140]
                    R-->>D: stdout sysroot path text, rustc writes, driver decodes [static tools/rustc-facts/src/out.rs:134–140]
                end
                D-->>F: file Rust sources, rustc loader reads bytes [static tools/rustc-facts/src/main.rs:47–50,133–140]
                D->>D: after analysis, write binding and site facts or read optimized MIR [static tools/rustc-facts/src/main.rs:59–77, tools/rustc-facts/src/windows.rs:85]
                alt Legacy check
                    D-->>B: file check unit JSONL, driver serializes, core copies selected units [static tools/rustc-facts/src/out.rs:309–336, native/collect/src/rustc_facts.rs:377–393]
                else Release build
                    D-->>Q: file release unit JSONL, driver serializes, core later decodes [static native/collect/src/rustc_facts_indirect.rs:40–43,71–83,272–283, tools/rustc-facts/src/out.rs:309–336]
                end
                D-->>A: exit code and compiler output, rustc writes, Cargo reads [static tools/rustc-facts/src/main.rs:117–142, native/collect/src/rustc_facts_indirect.rs:85–88]
                A-->>C: stdout Cargo JSON and exit code, Cargo writes, core selects units or records failure [static native/collect/src/rustc_facts.rs:366–387, native/collect/src/rustc_facts_indirect.rs:85–88]
                opt Successful legacy check
                    C-->>Q: file copy of check JSONL, core publishes, Rust worker later decodes [static native/collect/src/rustc_facts.rs:390–393, native/collect/src/rustc_facts_cache.rs:153–162]
                end
            end
            and Holder progress thread publishes as work advances
                C-->>B: progress file text PID and step count, holder formats and writes [static native/collect/src/facts_lock.rs:60–70]
            and Same-key contender if present
                V-->>B: file lock, contender waits for the holder [static native/collect/src/facts_lock.rs:48–59]
                activate V
                V-->>B: progress file text, waiter thread reads and compares while lock call blocks [static native/collect/src/facts_lock.rs:52–55,78–87]
                deactivate V
            end
            deactivate C
        end
        opt Descriptor requested
            C-->>Q: file descriptor JSON, core serializes paths, identity or unavailability [static native/collect/src/rustc_facts_preparation.rs:73–113]
        end
        C-->>A: argv metadata and optional outside-member checks, core supplies flags, Cargo parses [static native/collect/src/lib.rs:202–203, native/collect/src/rustc_facts_members.rs:234–292,332–365,412–467]
        A-->>C: stdout Cargo JSON and exit status, Cargo writes, core builds member map [static native/collect/src/rustc_facts_members.rs:251–292,412–467]
        C-->>W: argv --core-worker-v1 and stdin newline-delimited JSON, core serializes, worker decodes, env supplies member JSON and optional receipt path [static native/collect/src/lib.rs:197–210, native/collect/src/worker.rs:46–81, native/wire/src/worker.rs:33–46]
        par Worker scan thread
            W-->>F: file manifests and Rust source, worker reads syntax, layout and digests [static native/rust/src/collect.rs:35–102,159–177]
            opt Legacy written facts descriptor passed to the worker
                W-->>Q: file descriptor JSON and check unit JSONL, worker verifies and decodes [static native/rust/src/type_reach.rs:213–358]
            end
        and Worker watches stdin
            W->>W: cancellation thread waits for stdin read and exits on parent close [static native/wire/src/worker.rs:50–61]
        end
        W-->>C: stdout u32 big-endian size and zlib JSON, worker encodes, core decodes and waits for exit code [static native/wire/src/worker.rs:398–445, native/collect/src/worker.rs:77–96]
        alt Worker launch, frame or exit failed
            C-->>S: stdout refusal frame or stderr typed work refusal, core writes, shell decodes [static native/core/src/scan.rs:285–289,418–423, native/core/src/main.rs:248–273]
        else Reply received
            C-->>Q: if present, read descriptor and release unit JSONL, core verifies and decodes [static native/collect/src/rustc_facts_indirect.rs:149–210,272–283]
            C->>M: merge per-config evidence and ingest typed reply, then bind model [static native/collect/src/run.rs:62–89, native/core/src/dual_run.rs:225–264]
            M->>C: bound model or reason [static native/core/src/engine.rs:162–171]
            C->>P: model or reason and rule inputs [static native/core/src/engine.rs:168–184]
            P->>E: evaluate rules, inventory and UML, fold run [static native/report/src/ruling.rs:249–281]
            E->>P: outcomes and premises, compiler failure can leave typed UNKNOWN [static native/eval/src/run.rs:100–132, native/eval/src/builtin.rs:114–137]
            C->>P: request frame and optional HTML [static native/core/src/dual_run.rs:367–372]
            P->>C: serialized frame bytes [static native/core/src/dual_run.rs:367–372]
            C-->>S: stdout JSON frame and core exit code, core writes, shell decodes and renders [static native/core/src/main.rs:255–269, src/archkeel/cli/core_only.py:332–405]
        end
    end
    S-->>U: stdout text or JSON envelope and CLI exit code, shell renders, caller reads [static src/archkeel/cli/core_only.py:381–409, src/archkeel/cli/core_exit.py:74–98]
```

The descriptor write also runs for a configured facts request without build permission. In that case it records why facts are unavailable. Compiler launch, check or release failure also leaves unavailable or incomplete evidence. No descriptor or no valid unit does not prove that the window inventory is empty. The core deletes the private receipt directory after collection, including on worker failure (`native/collect/src/lib.rs:197–212`, `native/collect/src/rustc_facts_preparation.rs:59–113`, `native/collect/src/rustc_facts_indirect.rs:19–37,149–198`).

The separate workspace member survey runs before the worker, even without a descriptor. It can call `cargo metadata` for each scan root and use Cargo checks to resolve outside members (`native/collect/src/rustc_facts_members.rs:234–292,332–365,412–467`).

Cargo runs the default, no-default and all-features configurations. It also runs each member feature alone without defaults, up to 16 features. Above that limit, the collector reports missing evidence. The matrix does not cover every combination. Check uses `--all-targets` to record written evidence. Release uses optimized MIR for indirect calls. It cleans the workspace members between builds and keeps cached dependencies. Cargo also compiles units outside the wrapper, such as dependencies. The check and release passes run in order; Cargo controls its jobs within each build (`native/facts/src/type_reach.rs:22`, `native/collect/src/rustc_facts_members.rs:153–180`, `native/collect/src/rustc_facts.rs:338–364,464–475`, `native/collect/src/rustc_facts_indirect.rs:19–88`, `tools/rustc-facts/src/main.rs:121–140`).

The global driver lock covers publication of a missing driver. The per-key lock covers shared Cargo targets and the copy of the check receipts. It ends before the Rust worker starts. Different keys can overlap after a cold driver build. Cache pruning and donor reuse take a nonblocking lock on the donor key and skip a busy donor. The donor lock ends at function return (`native/collect/src/rustc_facts.rs:96–144,415–476`, `native/collect/src/rustc_facts_cache.rs:78–85,102–135`).

**Observed, earlier comparison:** O reports two parallel scans at 13.23 s before and 6.99 s after the lock change (lead exchange, `2026-12-03T04:52Z`, references `b1b84af99`). The static test at `tests/test_cli_native_rust_facts_cache.py:66–93` distinguishes same-key waiting from distinct-key overlap. The exchange does not give a new phase timing for the frozen tree.

| Boundary or transformation | Why it exists | Responsibility | Who needs the result | Necessary or historical | Avoidable complexity | Evidence: caller, callee, input, output, consumer |
|---|---|---|---|---|---|---|
| Workspace and compiler launch | Bind actual member identities, selected operations and configuration coverage | Core starts rustup/Cargo; Cargo starts the wrapper; Rust compiler owns the facts | Rust worker and core model | Compiler facts necessary for these rules | Preparation and worker discovery both ask Cargo for workspace metadata; no reason found for repeating an identical manifest query | `lib.rs:197–210` in collect → `rustc_facts.rs:415–474` and `rustc_facts_members.rs:240–292`: roots/manifest → members, build units and options |
| Check unit receipts | Bind written operations and owners with source and configuration evidence | Driver writes; Rust worker decodes and binds | Model door inventory | The records have a consumer; the `rust_type_reach` name survives from the earlier path | Raw check files are copied to private receipts; the copy separates the reader from writable cache data | `tools/rustc-facts/src/out.rs:273–336` → `native/rust/src/type_reach.rs:250–358` → `native/rust/src/builder/written.rs:14–49`, `native/model/src/graph.rs:110–116` |
| Release unit receipts | See indirect call forms from optimized MIR | Driver writes; core verifies, counts and reconciles | Window inventory, gap coverage and diagnostic report | Runtime facts necessary for this implementation | Driver emits door rows into this stream; the core skips them | `tools/rustc-facts/src/main.rs:65–71` → `native/collect/src/rustc_facts_indirect.rs:345–383` → `native/collect/src/run.rs:62–73` |
| Source walk and worker wire | Read source layout and syntax; remove the core's linked path to the Rust collector | Rust collector and private wire | Store, model and presentation | Source facts have consumers; [AD-881](decisions/ad-881-the-core-runs-the-rust-collector-as-a-sibling-process.md) gives the historical scope-proof reason for the process split | Worker reply uses compressed JSON and restores private fields | `native/rust/src/collect.rs:44–130` → `native/wire/src/worker.rs:86–114,389–445` → `native/store/src/lib.rs:71–90` |
| Doors, windows and gaps | Distinguish a written owner from an indirect call or an unmeasured site | Model binds the typed inventory; eval decides from it | Frame and HTML | Necessary | Per-config sites and folded site records coexist before reconciliation | `native/collect/src/rustc_facts_windowed.rs:13–56` → `native/model/src/graph.rs:110–116,415–440`, `native/model/src/model.rs:204–212,249–258` → `native/eval/src/builtin.rs:114–137` |

#### Python

```mermaid
sequenceDiagram
    actor U as CLI caller
    box archkeel shell (Python)
        participant S as CLI (in-process)
    end
    box archkeel-core
        participant C as scan (in-process)
        participant L as linked Python collector thread and fact source (in-process)
        participant M as store and model (in-process)
        participant E as eval, verdict authority (in-process)
        participant P as report (in-process)
    end
    participant F as files / archkeel.toml, contracts, pyproject.toml and Python source

    U-->>S: argv archkeel validate, caller supplies, CLI parses [static src/archkeel/cli/core_only.py:50]
    S-->>C: argv scan and stdin JSON, shell serializes, core decodes [static src/archkeel/cli/core_only.py:332–352, native/core/src/main.rs:117–137]
    C-->>F: file config and contracts, core parses TOML and JSON [static native/collect/src/lib.rs:292–341, native/core/src/scan_contracts.rs:44–99]
    alt Retired contract syntax or known unsupported capability
        C-->>S: stderr refusal JSON and exit code 2, core writes, shell decodes [static native/core/src/scan.rs:222–243, native/core/src/main.rs:136–141,250–273, src/archkeel/cli/core_frame.py:163–177]
    else Collection path
        C->>L: JSON bytes from prepare, linked adapter decodes and core joins thread [static native/collect/src/lib.rs:319–324, native/collect/src/run.rs:53–59,112–132,154–167]
        L-->>F: file source and configuration bytes, snapshot selects roots and collector parses source [static native/python/src/survey/mod.rs:101–135, native/python/src/parse.rs:111–145]
        L-->>F: file outside-root listings and bytes, outside survey reads selected foreign sources [static native/python/src/survey/outside.rs:138–199,404–437]
        L->>L: bind imports and aliases, write publication routes, classify operation evidence and gaps [static native/python/src/survey/mod.rs:138–158,199–243]
        L->>C: typed reply or refusal through thread join, no response serialization [static native/python/src/lib.rs:79–108, native/collect/src/run.rs:53–61,125–132]
        break Collector refuses
            C-->>S: stdout JSON refusal frame or stderr typed parse-work refusal, core writes, shell decodes [static native/core/src/scan.rs:285–289,418–419, native/core/src/main.rs:248–273, src/archkeel/cli/native_scan.py:258–267]
        end
        C-->>F: file input bytes, core rechecks against reply binding [static native/collect/src/lib.rs:213–218, native/collect/src/python.rs:26–51]
        C->>M: validate typed facts and bind model [static native/collect/src/run.rs:77–89, native/core/src/dual_run.rs:225–264]
        M->>C: bound model or reason [static native/core/src/engine.rs:162–171]
        C->>P: model or reason and rule inputs [static native/core/src/engine.rs:168–184]
        P->>E: evaluate with site evidence and coverage, fold run [static native/report/src/ruling.rs:249–281]
        E->>P: result with approved premise when applicable [static native/eval/src/builtin.rs:114–137, native/eval/src/run.rs:100–132]
        C->>P: request frame and optional HTML [static native/core/src/dual_run.rs:367–372]
        P->>C: serialized frame bytes [static native/core/src/dual_run.rs:367–372]
        C-->>S: stdout JSON frame and core exit code, core writes, shell decodes and renders [static native/core/src/main.rs:255–269, src/archkeel/cli/core_only.py:332–405]
    end
    S-->>U: stdout text or JSON envelope and CLI exit code, shell renders, caller reads [static src/archkeel/cli/core_only.py:381–409, src/archkeel/cli/core_exit.py:74–98]
```

The linked library uses the Ruff parser and version-specific checks, not a CPython subprocess for collection. Written and literal relative imports use the same package ascent: `literal::resolve_relative` calls `package_body::resolve`. The outside pass calls the same `imports::collect_all`; it walks and binds again for a different source set. No second package-ascent implementation is on this path. The whole program has not been proved to have only one resolver (`native/python/src/parse.rs:111–145`, `native/python/src/survey/literal.rs:271–297`, `native/python/src/survey/package_body.rs:73–97`, `native/python/src/survey/outside.rs:295–337`).

The survey selects sources from the configured roots and applies the test exclusion. It names
modules from the namespace and roots. It distinguishes selected paths, foreign paths and links.
If the test exclusion removes files, the survey checks whether imports depend on them
(`native/python/src/discover.rs:65–120`, `native/python/src/survey/mod.rs:101–119,199–212`).

The outside walk starts at repository root, not an application entry point. It skips selected files, tests and named directory classes. It checks possible influences on scanned modules. Its import-system fallback names every scanned module; that is not proof of actual application reach. The reply states assumptions about outside code, namespace roots and source rewrites. A cited `exec`, non-fixed loader, or import-system change can make a window. A parse error, ambiguous layout or unresolved binding can leave a coverage gap. The model uses the site and operation fields, not just the record name (`native/python/src/survey/outside.rs:138–199,404–437`, `native/python/src/survey/mod.rs:199–243`, `native/python/src/lib.rs:57–66,88–108`, `native/model/src/gap_class.rs:51–92`).

| Boundary or transformation | Why it exists | Responsibility | Who needs the result | Necessary or historical | Avoidable complexity | Evidence: caller, callee, input, output, consumer |
|---|---|---|---|---|---|---|
| Roots to modules | Select and name package, namespace and script inputs | Python survey | Import collection and coverage | Necessary | Tests can be excluded by config; Explorer has a separate default | `survey::survey` → `discover::scope` and `parse_unshadowed`: roots and source → modules and gaps (`native/python/src/survey/mod.rs:101–119`, `native/collect/src/lib.rs:292–297`) |
| Imports to routes | Account for aliases, local package bindings and re-exports | Python survey | Model import and interface rules | Necessary | No duplicate relative-ascent implementation found | `native/python/src/survey/mod.rs:138–158` → `imports::collect_all` / `routes::written`: AST and binders → imports and publication routes; `native/python/src/survey/imports.rs:290–339,447–464` |
| Outside scan and operation evidence | Retain effects that might change checked bindings | Python survey, then model | Window and coverage rules | Effect evidence needed; repository-wide walk is not an application boundary | Rebinds scanned modules with outside files and filters by text; reads do not prove execution | `native/python/src/survey/outside.rs:138–199,295–337,404–437` and `native/python/src/survey/mod.rs:205–243`: source and name inventory → sites and gaps |
| Linked reply and input binding | Check types and ensure cited sources still match | Core collect and store | Model and eval | Typed validation and binding necessary | Config already serializes JSON for an in-process call; no reason found for that format beyond sharing request decoding | `native/collect/src/run.rs:154–167`, `native/collect/src/python.rs:26–51`, `native/store/src/lib.rs:71–90` |

#### TypeScript

```mermaid
sequenceDiagram
    actor U as CLI caller
    box archkeel shell (Python)
        participant S as CLI (in-process)
    end
    box archkeel-core
        participant C as scan and transport (in-process)
        participant M as store and model (in-process)
        participant E as eval, verdict authority (in-process)
        participant P as report (in-process)
    end
    box archkeel-typescript-collector
        participant W as worker transport (in-process)
        participant L as parser and module resolver, fact source (in-process)
    end
    participant F as files / config, contracts, tsconfig, package.json, TS, JS and HTML

    U-->>S: argv archkeel validate --config studio/archkeel.toml, caller supplies, CLI parses [static src/archkeel/cli/core_only.py:50]
    S-->>C: argv scan and stdin JSON, shell serializes, core decodes [static src/archkeel/cli/core_only.py:332–352, native/core/src/main.rs:117–137]
    C-->>F: file config and contract bytes, core decodes TOML and JSON [static native/collect/src/lib.rs:292–341, native/core/src/scan_contracts.rs:44–99]
    alt Retired syntax or unsupported symbol rule or selector
        C-->>S: stderr refusal JSON and exit code 2, core writes, shell decodes [static native/core/src/scan.rs:230–243, native/core/src/capability.rs:70–81, native/core/src/main.rs:250–273, src/archkeel/cli/core_frame.py:163–177]
    else Collection path
        C-->>W: argv --core-worker-v1 and stdin newline-delimited JSON, core serializes, worker decodes [static native/collect/src/worker.rs:46–81, native/typescript/src/main.rs:38–52, native/wire/src/worker.rs:33–46]
        par Collect on worker scan thread
            W->>L: decoded TypeScript request [static native/wire/src/worker.rs:56–61, native/typescript/src/main.rs:38–52]
            L-->>F: file tsconfig, manifests, sources and HTML, snapshot reads bytes, parser and resolver interpret them [static native/typescript/src/collect.rs:68–105,140–151,175–283, native/typescript/src/page_loads.rs:58–180]
            L->>W: typed import, page-load, write and gap records [static native/typescript/src/lib.rs:65–76, native/typescript/src/records.rs:127–140]
        and Watch parent pipe
            W->>W: cancellation thread waits for stdin read and exits on parent close [static native/wire/src/worker.rs:50–55]
        end
        W-->>C: stdout u32 big-endian size and zlib JSON, worker encodes, core decodes and waits for exit code [static native/wire/src/worker.rs:398–445, native/collect/src/worker.rs:77–96]
        alt Worker launch, frame or exit failed
            C-->>S: stdout refusal frame or stderr typed work refusal, core writes, shell decodes [static native/core/src/scan.rs:285–289,418–423, native/core/src/main.rs:248–273]
        else Reply received
            C->>M: validate records, bind page loads under contract premise [static native/collect/src/run.rs:77–89, native/model/src/model.rs:133–141, native/model/src/page_boundary.rs:31–73]
            M->>C: bound model with import edges, window sites and gaps, or reason [static native/core/src/engine.rs:162–171, native/model/src/page_boundary.rs:31–73]
            C->>P: model or reason and rule inputs [static native/core/src/engine.rs:168–184]
            P->>E: evaluate and fold rule results [static native/report/src/ruling.rs:249–281]
            E->>P: result with applicable premise [static native/eval/src/builtin.rs:114–137, native/eval/src/run.rs:100–132]
            C->>P: request frame and optional HTML [static native/core/src/dual_run.rs:367–372]
            P->>C: serialized frame bytes [static native/core/src/dual_run.rs:367–372]
            C-->>S: stdout JSON frame and core exit code, core writes, shell decodes and renders [static native/core/src/main.rs:255–269, src/archkeel/cli/core_only.py:332–405]
        end
    end
    S-->>U: stdout text or JSON envelope and CLI exit code, shell renders, caller reads [static src/archkeel/cli/core_only.py:381–409, src/archkeel/cli/core_exit.py:74–98]
```

The worker uses linked Tree-sitter grammars and its own file resolver. It reads supported `tsconfig` options, paths, package manifests and supported exports conditions. An unsupported option or target can leave a resolution gap. Syntax can give an import name without proving its whole symbol route. The core refuses contract items that need unavailable symbol facts; it does not claim `tsc` results (`native/typescript/src/syntax.rs:5–50`, `native/typescript/src/config.rs:66–112`, `native/typescript/src/resolve.rs:138–192,207–280`, `native/typescript/src/package.rs:133–217`, `native/core/src/capability.rs:70–81,107–164`).

The page scan starts at HTML script elements and follows supported relative module imports.
An uncertain base, an import map, or code outside the script elements can leave gaps.
The model needs `static_pages_served_from_their_directory` to bind file loads. Inline
scripts can produce a window without that premise. The scan records global writes from
source, including through `window` and `globalThis`. The model can match a site approval
only when it retains a global-name witness. It drops a conflicting witness when the same
file loads as both a classic script and a module
(`native/typescript/src/page_loads.rs:79–115,185–217,220–267`, `native/typescript/src/outside_forms.rs:95–115`,
`native/model/src/page_boundary.rs:21,31–105`).

| Boundary or transformation | Why it exists | Responsibility | Who needs the result | Necessary or historical | Avoidable complexity | Evidence: caller, callee, input, output, consumer |
|---|---|---|---|---|---|---|
| Worker and wire | Return bounded facts without linking the collector into core | Core worker launcher and native wire | Store | [AD-896](decisions/ad-896-the-core-uses-one-private-channel-for-rust-and-typescript-workers.md) gives the historical scope-proof reason | Same private transport as Rust | `native/collect/src/run.rs:47–59` → `worker::read` → `serve_v1`: request → typed reply (`native/wire/src/worker.rs:26–72,398–445`) |
| Project inputs to imports | Apply TypeScript and JavaScript path and package rules | Worker parser and resolver | Model import rules | Necessary | Do not merge resolver modes solely because they share paths | `native/typescript/src/collect.rs:68–105,140–151,175–283` → `resolve.rs:138–192,207–280`: settings and source → observed references and targets |
| HTML to page-load facts | Name reachable scripts and unknown page effects without running the browser | `page_loads` and script parser | Model page boundary | Necessary for this scope | An in-root script can reach the source walk as well as a page inspection; cost and reusable work are UNKNOWN | `native/typescript/src/page_loads.rs:58–180,220–267`: page and script bytes → file, inline and unresolved records |
| Page facts to gaps or windows | Bind static file serving to a contract premise and detect global writers at reached sites | Model; eval decides the result | Window inventory and report | Necessary; typed page facts and contract judgment differ | No file-serving proof without the premise. Unknown names can prevent a typed approval key | `native/model/src/page_boundary.rs:31–73,76–106` → `native/eval/src/builtin.rs:114–137`: `PageLoad` and patterns → window, gap or premise; unresolved loads remain gaps |

#### Dart

```mermaid
sequenceDiagram
    actor U as CLI caller
    box archkeel shell (Python)
        participant S as CLI (in-process)
    end
    box archkeel-core
        participant C as scan (in-process)
        participant L as linked Dart survey thread, fact source (in-process)
        participant G as Tree-sitter and Dart C grammar (in-process)
        participant M as store and model (in-process)
        participant E as eval, verdict authority (in-process)
        participant P as report (in-process)
    end
    participant F as files / archkeel.toml, contracts, Dart sources, pubspec.yaml and package metadata

    U-->>S: argv archkeel validate from Dart project root, caller supplies, CLI parses [static src/archkeel/cli/core_only.py:50,272–304]
    S-->>C: argv scan and stdin JSON, shell serializes, core decodes [static src/archkeel/cli/core_only.py:332–352, native/core/src/main.rs:117–137]
    C-->>F: file config and contract bytes, core decodes TOML and JSON [static native/collect/src/lib.rs:292–341, native/core/src/scan_contracts.rs:44–99]
    alt Retired syntax or unsupported symbol rule or selector
        C-->>S: stderr refusal JSON and exit code 2, core writes, shell decodes [static native/core/src/scan.rs:230–243, native/core/src/capability.rs:70–81, native/core/src/main.rs:250–273, src/archkeel/cli/core_frame.py:163–177]
    else Collection path
        C->>L: in-memory JSON bytes, linked adapter decodes and core joins thread [static native/collect/src/run.rs:53–59,112–132,169–175]
        L-->>F: file package metadata and selected source bytes, discovery and survey read [static native/dart/src/discover.rs:86–172,378–429, native/dart/src/import_survey.rs:86–153]
        L->>G: set vendored language and parse bytes for directives [static native/dart/src/parse.rs:22–91]
        G->>L: tree with syntax evidence, same process [static native/dart/src/parse.rs:64–91]
        L->>L: attach part to library, bind each default and conditional URI, name gaps [static native/dart/src/import_survey/edges.rs:46–81,94–130,145–210]
        L->>C: typed reply or refusal through thread join, no response serialization [static native/dart/src/import_survey/reply.rs:45–101, native/collect/src/run.rs:53–61,125–132]
        break Collector refuses
            C-->>S: stdout JSON refusal frame or stderr typed parse-work refusal, core writes, shell decodes [static native/core/src/scan.rs:285–289,418–419, native/core/src/main.rs:248–273, src/archkeel/cli/native_scan.py:258–267]
        end
        C-->>F: file input bytes, core rechecks against reply binding [static native/collect/src/lib.rs:213–218, native/collect/src/dart.rs:19–27]
        C->>M: validate typed imports and evidence, bind model [static native/collect/src/run.rs:77–89, native/core/src/dual_run.rs:225–264]
        M->>C: bound model or reason [static native/core/src/engine.rs:162–171]
        C->>P: model or reason and rule inputs [static native/core/src/engine.rs:168–184]
        P->>E: evaluate and fold outcomes [static native/report/src/ruling.rs:249–281]
        E->>P: result with evidence and any premise [static native/eval/src/builtin.rs:114–137, native/eval/src/run.rs:100–132]
        C->>P: request frame and optional HTML [static native/core/src/dual_run.rs:367–372]
        P->>C: serialized frame bytes [static native/core/src/dual_run.rs:367–372]
        C-->>S: stdout JSON frame and core exit code, core writes, shell decodes and renders [static native/core/src/main.rs:255–269, src/archkeel/cli/core_only.py:332–405]
    end
    S-->>U: stdout text or JSON envelope and CLI exit code, shell renders, caller reads [static src/archkeel/cli/core_only.py:381–409, src/archkeel/cli/core_exit.py:74–98]
```

The survey reads `pubspec.yaml` at the common nearest package directory when the roots agree.
Otherwise it tries the snapshot root. It checks package identity and origin against package-map
evidence. It binds a relative URI from the importing file. It classifies SDK URIs in the
collector and checks the declared SDK constraint. It does not launch a Dart analyzer.
It visits the default and every distinct conditional URI without selecting a runtime branch.
A part needs an owning library. Missing package proof, unsupported SDK or language version,
unread data and parse limits remain visible. `dart:mirrors` and `dart:isolate` keep their
written edges and can add separate runtime-effect evidence (`native/dart/src/discover.rs:378–431`,
`native/dart/src/import_survey.rs:86–153,167–239`, `native/dart/src/import_survey/edges.rs:46–81,132–210`,
`native/dart/src/records.rs:157–199`, `native/dart/src/parse.rs:207–237`).

| Boundary or transformation | Why it exists | Responsibility | Who needs the result | Necessary or historical | Avoidable complexity | Evidence: caller, callee, input, output, consumer |
|---|---|---|---|---|---|---|
| Grammar to parser | Compile the pinned vendored C and isolate the unsafe language binding | `dart-grammar` supplies `LanguageFn`; Dart collector runs Tree-sitter | Dart directive survey | The separation has a code reason, not a runtime process | No separate parser process | `native/dart-grammar/build.rs:10–24`, `native/dart-grammar/Cargo.toml:13–34`, `native/dart-grammar/src/lib.rs:14–23` → `native/dart/src/parse.rs:29–36`: grammar → parser language |
| Selected files to package model | Give `package:`, relative and `dart:` URIs different meanings; attach parts | Dart discovery and survey | Import rules and SDK scope | Necessary | The collector deliberately checks a limited package scope | `native/dart/src/import_survey.rs:86–153` → `edges.rs:46–81,145–210`: package map, SDK and directives → imports, targets and gaps |
| Conditional alternatives to evidence | Preserve possible dependencies without executing Dart | Directive survey | Model and evaluator | Necessary | No active-branch claim | `native/dart/src/import_survey/edges.rs:94–130,132–143`: URI variants → records |
| Linked reply and binding | Check citations and typed records before evaluation | Core collect and store | Model and evaluator | Necessary | Same in-memory JSON request conversion as Python; no reason found for a serialized linked request | `native/collect/src/run.rs:169–175`, `native/collect/src/dart.rs:19–27`, `native/store/src/lib.rs:71–90` |

#### Compare the scan steps

“Same” means the shared interface or operation. “Different” names the language-specific part and its reason. Reasons are static only unless stated.

| Step | Rust | Python | TypeScript | Dart |
|---|---|---|---|---|
| Contract and capability | **Different:** configured compiler evidence for Rust doors; symbol-level UML refused (`native/core/src/capability.rs:50–68,83–101`) | **Different:** `supports_kind` returns true for Python here. No reason found for the lack of a Python pre-collection kind filter on this path (`capability.rs:21–28,44–102`) | **Different:** import-only profile refuses items needing unavailable symbol facts (`capability.rs:70–81`) | **Same** as TypeScript for symbol-based refusal (`capability.rs:70–81`) |
| Collection start | **Different:** core prepares compiler receipts first because the Rust worker can use check receipts and core needs release receipts (`native/collect/src/lib.rs:197–211`) | **Different:** bounded linked thread; AD-896 retains it. No further reason found for the linked path (`native/collect/src/run.rs:47–59,112–132`) | **Same** private protocol as Rust to remove the linked path; no compiler receipts (`run.rs:48–52`, AD-896) | **Same** linked start as Python; different request decoder (`run.rs:53–59,154–175`) |
| Parser or compiler | **Different:** Rust syntax plus compiler driver; resolved owners, selected calls and MIR need compiler evidence (`native/rust/src/collect.rs:44–102`, `tools/rustc-facts/src/main.rs:59–77`) | **Different:** Ruff tree with Python minor and parser checks for the Python grammar (`native/python/src/parse.rs:111–145`) | **Different:** Tree-sitter grammars for TS and JS syntax (`native/typescript/src/syntax.rs:5–50`) | **Different:** linked Dart grammar for Dart directives (`native/dart/src/parse.rs:22–91`) |
| Module resolution | **Different:** Cargo member identity, Rust syntax layout and compiler binding (`native/rust/src/collect.rs:44–102,304–390`) | **Different:** package roots, namespace packages and package member bindings (`native/python/src/survey/mod.rs:101–158`, `imports.rs:290–339`) | **Different:** TSConfig paths and JS package resolution modes (`native/typescript/src/resolve.rs:138–280`) | **Different:** relative, package and SDK URIs plus library parts (`native/dart/src/import_survey/edges.rs:46–110,145–210`) |
| Facts, wire and store | **Different:** compiler JSONL plus worker packet and per-config merge; **same** store (`native/collect/src/run.rs:47–89`) | **Different:** typed linked reply, then file binding; **same** store (`run.rs:53–59,77–89`, `native/collect/src/lib.rs:213–218`) | **Different:** worker packet with page facts and no compiler receipt merge; **same** store (`run.rs:47–89`, `native/typescript/src/page_loads.rs:58–112`) | **Same** linked reply and binding shape as Python; Dart's directive and SDK facts differ (`native/collect/src/lib.rs:213–218`, `native/dart/src/import_survey/reply.rs:45–101`) |
| Model, eval and report | **Same** rule/run and frame path; Rust supplies written and indirect inventories (`native/model/src/graph.rs:110–116`, `native/model/src/model.rs:249–258`) | **Same** path; imports, constructs and runtime sites give language evidence (`native/python/src/reply.rs:31–58`) | **Same** path; model binds page evidence because collector cannot decide the contract premise (`native/model/src/page_boundary.rs:31–73`) | **Same** path; SDK/package facts and directive gaps feed evaluation (`native/core/src/scan.rs:339–375`) |

### Problems the diagrams show

- **A refusal does not always stop collection.** Known capabilities and retired syntax have an early exit. Other parse refusals can go through collection and a second contract parse. The second parse also runs on the normal non-baseline path. The code does not reuse the prepared `Usable` as the engine input (`native/core/src/scan_contracts.rs:62–79`, `native/core/src/scan.rs:230–244,341–375`, `native/core/src/dual_run.rs:225–264`).
- **Release door rows have a conditional consumer.** The driver uses handovers for the MIR window walk and writes door rows to the release receipt. The indirect reader skips the door rows (`tools/rustc-facts/src/main.rs:65–71`, `native/collect/src/rustc_facts_indirect.rs:345–359`). When the Rust worker receives a descriptor and verifies the matching release configuration, it reads the same receipt and adds the written facts (`native/rust/src/type_reach.rs:313–318,353–391`, `native/rust/src/type_reach_facts.rs:49–58`, `native/rust/src/builder/written.rs:40–53`). It is unproven that the emission is unnecessary on paths without the descriptor.
- **Rust derives workspace inputs twice.** Compiler preparation and worker selection both start from Cargo metadata. Their root choice and output differ. No reason was found for a repeated query when both choose the same manifest (`native/collect/src/rustc_facts.rs:424–446`, `native/collect/src/rustc_facts_members.rs:240–292`). No phase measurement at this commit establishes the cost.
- **Process split and encodings.** AD-881 and AD-896 explain why Rust and TypeScript moved to sibling processes. Whether that reason still applies after the changes to symbol proofs is UNKNOWN. Python and Dart use a bounded thread but still convert their request to and from JSON. No reason found for the conversion beyond reuse of the decoder (`native/collect/src/run.rs:39–89,112–175`, `native/wire/src/worker.rs:86–114,398–445`).
- **The Python outside walk does not prove application reach.** It reuses the import resolver but repeats binding for an extended set. It uses text to select some outside files and a whole-module-set fallback for import-system effects (`native/python/src/survey/outside.rs:183–199,295–337,404–437`). Do not interpret that fallback as a measured target set.
- **Two views of Rust inventory reach the report.** Eval decides `WINDOWS-ACCEPTED` and separately produces `rust_indirect_calls.verdict`. The second view has only PASS, FAIL and UNKNOWN. Do not treat it as the architecture run verdict or as an approval decision (`native/eval/src/builtin.rs:114–137,140–177`, `native/report/src/ruling.rs:304–320`). The need for a second verdict-shaped field is UNKNOWN.
- **Report drives evaluation.** It calls eval and assembles the supplemental inputs and reasons, including the unsupported flag. Eval owns the folds, but the report-to-eval call is present. The component name alone does not establish a passive renderer (`native/report/src/ruling.rs:232–307`).
- **The shell decodes the JSON again for delivery.** The first read checks and binds the frame; a second read supplies a raw document for output. No reason found to require a second decode rather than a shared decoded document (`src/archkeel/cli/core_only.py:332–381`). Explorer also transforms the frame into a SQLite projection; that store has query and freshness consumers, so it is not shown as dead.
- **Limits of this trace.** The exact worker and Cargo scheduling on the frozen candidate is UNKNOWN.
  So are cold build costs, the savings from removing unused release rows, and whether other Rust fact
  rows lack a consumer. The cost and reusable work in the TypeScript page and source overlap are also
  UNKNOWN. No new run was made.

The component graph below shows imports. A process call is not a crate dependency.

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
    n_53 --> n_30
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
