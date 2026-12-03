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

### Execution architecture

This section describes `6bbf20b13`. The generated component graph shows imports. The
execution diagrams show how [`validate`](shell.md#validate-and-explorer-at-runtime) produces
one frame. The four lanes use the same process steps and decision owners.

- **Process boundary.** The Python CLI starts the core. All four collectors link into the core
  and run on a bounded thread with a 256 MiB stack. The core passes a typed request and joins
  for a typed reply. There is no collector subprocess, IPC or JSON round trip. Rust compiler
  evidence still uses the external Cargo toolchain and `archkeel-rustc-facts`. The shell and
  core also use Git for repository identity and file selection
  (`src/archkeel/cli/native_scan.py:190–227`, `native/collect/src/run.rs:20–23,41–91,114–134,145–185`,
  `native/collect/src/rustc_facts_command.rs:65–78`, `native/collect/src/git.rs:30–91`).
- **Preflight before collection.** The core completes the preflight loop before it starts
  any system collector. The contract loader parses each reachable tree once. The core
  checks scan capability for each prepared tree.
  An invalid or unreadable contract or an unsupported contract capability refuses the request
  on stderr with exit 2 and no frame. Other unavailable preparation inputs can give a
  collection-refusal frame for that part without starting its collector. Provenance and the
  engine use the already validated tree
  (`native/core/src/scan.rs:144–178,240–270,312–351`, `native/core/src/scan_contracts.rs:22–50,81–117`,
  `native/collect/src/lib.rs:341–356`, `native/core/src/dual_run.rs:219–235`).
- **One rule evaluation per live part.** The core sends an empty sections request, which
  returns without evaluating. The rule pass then evaluates the available model once. Eval
  folds FAIL > UNKNOWN > CONDITIONAL PASS > PASS. Holds preserve proven violations and can
  turn an otherwise passing result into UNKNOWN. An unverified reply cannot supply the
  model. At system level, incomplete or missing part scope cannot support a pass. It does
  not erase a FAIL
  (`native/core/src/scan.rs:345–352`, `native/core/src/engine.rs:137–152,159–192,225–260`,
  `native/core/src/rules.rs:57–121`, `native/eval/src/decide.rs:219–251`,
  `native/eval/src/run.rs:110–119,147–187,202–232`).
- **Failure before publication.** A handled compiler failure can leave incomplete evidence.
  A collector work limit gives a typed refusal. A release panic aborts the core. Even if
  an earlier part finished, the shell gets no verdict and cannot replace a saved report
  (`native/core/src/scan.rs:167–178,295–298`, `native/core/src/main.rs:238–255`,
  `native/Cargo.toml:62–66`, `src/archkeel/cli/core_frame.py:290–307`,
  `src/archkeel/cli/core_only.py:76–84,372–390`).

#### Step owners and frame contract

| Step | Owner | Input | Output and authority |
|---|---|---|---|
| Preflight | Core | Scan identity, config and contract files | Prepared tree and typed collector request, or refusal. Core controls when collection starts (`native/core/src/scan_contracts.rs:25–50`). |
| Prepare Rust evidence | Core | Workspace, toolchain and scan settings | Member metadata and optional compiler receipts or a reason for missing evidence. The compiler driver writes receipt rows (`native/collect/src/rustc_facts_preparation.rs:26–84`, `native/collect/src/rustc_facts.rs:378–445`). |
| Collect | Selected collector | Typed request, source and language evidence | Typed facts, witnesses and gaps. Rust reads verified check and matching release receipts for written sites (`native/collect/src/run.rs:41–62,145–185`, `native/rust/src/type_reach.rs:241–264,299–329`). |
| Reconcile Rust facts | Core collect | Linked Rust reply and release receipts | Checked indirect call inventory and reconciled written sites (`native/collect/src/run.rs:63–75`). |
| Validate facts | Store | Typed reply | Validated reply or reason for refusal. This check does not decide a rule (`native/collect/src/run.rs:79–91`, `native/store/src/lib.rs:71–90`). |
| Bind | Model | Prepared contract and verified facts | Assignments, scope evidence and approval matches for eval. The contract records the human approval. The model checks applicability (`native/core/src/engine.rs:159–192`, `native/model/src/window_patterns.rs:16–58`). |
| Decide | Eval | Model facts, holds and matched approvals | Rule, UML, window, run and system results. Eval alone decides architecture conformity (`native/core/src/rules.rs:78–121`, `native/eval/src/run.rs:147–232`). |
| Render | Report | Evaluated results and core metadata | Structured frame document and optional HTML. The report presents the decisions (`native/report/src/ruling.rs:249–290,305–331`, `native/report/src/engine_frame.rs:71–119`). |
| Join and write | Core | Structured part documents for a system, or one standalone document | Join system parts using eval's system result. Write one JSON response after the run finishes (`native/core/src/system.rs:35–55,80–105,130–136`, `native/core/src/main.rs:238–267`). |
| Check the frame | Shell frame reader | Process exit, response bytes and scan request | Checked frame bound to the request, or an error (`src/archkeel/cli/core_frame.py:290–327,359–379`). |
| Present the frame | CLI | Checked frame and output options | Text, JSON or requested files. The CLI exit maps the frame and delivery result (`src/archkeel/cli/core_only.py:364–417`, `src/archkeel/cli/core_exit.py:74–98`). |
| Publish the Explorer view | Explorer publisher | Checked frame and snapshot identity | A pinned, read-only snapshot for MCP and HTTP. Publish only if the fingerprint still matches (`src/archkeel/cli/core_explorer.py:175–244`). |

**One versioned information contract.** `archkeel-core-frame-1` carries identity, scope,
rule verdicts, findings, gaps, premises and requested views. The core owns its schema.
The report uses the frame document for HTML. The shell checks the wire document once
and reuses it for CLI and saved output. MCP, HTTP and Studio read Explorer projections
of a checked frame. A presentation can change without changes to the core if the
frame already supplies its data. Freshness describes the projection against current
inputs
(`native/core/src/frame_schema.rs:5–12,93–99`, `native/report/src/ruling.rs:305–331`,
`native/report/src/engine_frame.rs:99–119`, `src/archkeel/cli/core_frame.py:245–257,290–327,359–379`,
`src/archkeel/cli/core_explorer.py:185–192,217–244`).
See [the Explorer limits](shell.md#explorer-publish-read-history-and-verify-current-inputs)
for the paths that still need other inputs.

**Notation.** Every arrow below is static evidence. The detail diagrams name its source.
Named process boxes group in-process calls. A solid arrow stays in process. A dashed arrow
crosses a process or file boundary. The overview repeats some process boxes to align steps.
Repeated names in one lane denote the same process. Git and the shell's transport are
detailed on the [shell page](shell.md#validate-and-explorer-at-runtime).

#### Four scan paths at a glance

The lanes are alternatives. Rust can ask Cargo for workspace metadata even when compiler
receipts are off. When enabled, the core prepares receipts before the Rust thread starts.
The shell uses JSON to exchange a request and frame with the core. Within a lane, the
core passes typed facts to the next step.

```mermaid
%%{init: {"flowchart": {"nodeSpacing": 18, "rankSpacing": 24, "padding": 10}}}%%
flowchart LR
    %% Link the lanes, not their steps, to preserve their internal direction.
    subgraph rust["Rust"]
        direction TB
        subgraph rshell["Python CLI"]
            r1["Validate<br/>Decode frame once"]
        end
        subgraph rpre["archkeel-core"]
            direction TB
            r2["Read and validate contract<br/>Check capability [1]"]
            r3["Prepare Rust inputs"]
            r2 --> r3
        end
        subgraph rtools["External compiler tools"]
            r4["Cargo toolchain<br/>rustc-facts driver"]
        end
        subgraph rfacts["archkeel-core"]
            r5["Linked thread: Rust syntax<br/>Typed facts + receipts [2]"]
        end
        subgraph rpost["archkeel-core"]
            direction TB
            r6["Store validates; model binds"]
            r7["Eval decides once"]
            r8["Report: frame document"]
            r6 --> r7 --> r8
        end
        r1 -.-> r2
        r3 -.-> r4
        r4 -.-> r5
        r3 --> r5
        r5 --> r6
    end
    subgraph python["Python"]
        direction TB
        subgraph pshell["Python CLI"]
            p1["Validate<br/>Decode frame once"]
        end
        subgraph ppre["archkeel-core"]
            direction TB
            p2["Read and validate contract<br/>Check capability [1]"]
            p3["Start linked thread"]
            p2 --> p3
        end
        subgraph pparser["archkeel-core"]
            p4["Ruff parser<br/>Python syntax"]
        end
        subgraph pfacts["archkeel-core"]
            p5["Typed imports and effects<br/>Return through thread join"]
        end
        subgraph ppost["archkeel-core"]
            direction TB
            p6["Store validates; model binds"]
            p7["Eval decides once"]
            p8["Report: frame document"]
            p6 --> p7 --> p8
        end
        p1 -.-> p2
        p3 --> p4 --> p5 --> p6
    end
    subgraph typescript["TypeScript"]
        direction TB
        subgraph tshell["Python CLI"]
            t1["Validate<br/>Decode frame once"]
        end
        subgraph tpre["archkeel-core"]
            direction TB
            t2["Read and validate contract<br/>Check capability [1]"]
            t3["Start linked thread"]
            t2 --> t3
        end
        subgraph tparser["archkeel-core"]
            t4["Tree-sitter<br/>Shared file parse cache"]
        end
        subgraph tfacts["archkeel-core"]
            t5["Typed imports and pages<br/>Return through thread join"]
        end
        subgraph tpost["archkeel-core"]
            direction TB
            t6["Store validates; model binds"]
            t7["Eval decides once"]
            t8["Report: frame document"]
            t6 --> t7 --> t8
        end
        t1 -.-> t2
        t3 --> t4 --> t5 --> t6
    end
    subgraph dart["Dart"]
        direction TB
        subgraph dshell["Python CLI"]
            d1["Validate<br/>Decode frame once"]
        end
        subgraph dpre["archkeel-core"]
            direction TB
            d2["Read and validate contract<br/>Check capability [1]"]
            d3["Start linked thread"]
            d2 --> d3
        end
        subgraph dparser["archkeel-core"]
            d4["Tree-sitter<br/>Vendored Dart C grammar"]
        end
        subgraph dfacts["archkeel-core"]
            d5["Typed directives and gaps<br/>Return through thread join"]
        end
        subgraph dpost["archkeel-core"]
            direction TB
            d6["Store validates; model binds"]
            d7["Eval decides once"]
            d8["Report: frame document"]
            d6 --> d7 --> d8
        end
        d1 -.-> d2
        d3 --> d4 --> d5 --> d6
    end
    rust ~~~ python ~~~ typescript ~~~ dart
```

| Step | Rust | Python | TypeScript | Dart |
|---|---|---|---|---|
| Validate | Same | Same | Same | Same |
| Contract and capability | Selected door rules and import UML need configured compiler facts. Symbol UML and forbidden constructs are refused | No profile-specific rule refusal at preflight | Refuses symbol ports, symbol UML, unused public and forbidden constructs | Same capability limits as TypeScript |
| Collection | Prepare workspace members and optional compiler receipts, then start the linked thread | Same bounded thread, no compiler receipts | Same bounded thread, no compiler receipts | Same bounded thread, no compiler receipts |
| Parser or compiler | Rust syntax plus check and optimized compiler evidence when enabled | Ruff with the selected Python minor | Tree-sitter for TypeScript and JavaScript | Tree-sitter with a linked, vendored C grammar |
| Facts and store | Typed reply plus verified compiler receipts | Typed reply and input binding | Typed reply including HTML page loads | Typed reply and input binding |
| Model | Reads reconciled written and indirect call facts | Binds imports, constructs and runtime sites | Binds page loads under a contract premise | Binds directives, library parts, package and SDK evidence |
| Eval | Same authority | Same authority | Same authority | Same authority |
| Report | Same frame protocol and optional HTML | Same frame protocol and optional HTML | Same frame protocol and optional HTML | Same frame protocol and optional HTML |

Capability limits come from `native/core/src/capability.rs:53–82,95–158`.

**Approval input.** Each approval member names one observed operation. A matching kind, covered
path, caller, content anchor, operation witness and count are required. The model attaches
the recorded approval; eval qualifies a pass and preserves the premise. A changed operation
or changed witness no longer matches. Missing coverage remains a gap. For Rust, the witness
includes the compiler-observed call kinds, file digest at the span, owner and expression.
The toolchain and lockfile identify the receipt, not the approval
([AD-2639](decisions/ad-2639-bind-window-approvals-to-the-observed-operation.md);
`native/model/src/window_patterns.rs:16–87`, `native/facts/src/data/gap_data.rs:108–130`,
`native/eval/src/builtin.rs:87–126`, `native/collect/src/rustc_facts_indirect.rs:254–296,343–381`).
Python keeps a writer-specific statement and module witness. Python import-system sites,
TypeScript writes and Dart operations use exact operation witnesses
(`native/python/src/survey/uses_visit.rs:171–194`, `native/python/src/survey/mod.rs:259–278`,
`native/typescript/src/page_loads.rs:250–275`, `native/dart/src/import_survey/names.rs:256–275`).

#### Rust

`R` denotes `$ARCHKEEL_FACTS_CACHE` or `~/.cache/archkeel/rustc-facts`. The driver hosts
`rustc_driver` for workspace compilation. The toolchain also starts ordinary `rustc` for
probes and compilation outside the wrapper. The driver itself reads `rustc -vV` and can
ask `rustc --print sysroot` (`native/collect/src/rustc_facts_preparation.rs:26–36`,
`native/collect/src/rustc_facts.rs:187–213,307–319`, `tools/rustc-facts/src/main.rs:89–105,123–143`,
`tools/rustc-facts/src/out.rs:135–165`).

```mermaid
sequenceDiagram
    box Python CLI
        participant S as validate (in-process)
    end
    box archkeel-core
        participant C as scan and orchestration (in-process)
        participant L as linked Rust thread (in-process)
        participant V as store (in-process)
        participant M as model (in-process)
        participant E as eval (in-process)
        participant P as report (in-process)
    end
    box Rustup
        participant T as pinned toolchain launch (in-process)
    end
    box Cargo
        participant A as metadata and builds (in-process)
    end
    box archkeel-rustc-facts
        participant D as driver and rustc library (in-process)
    end
    box rustc
        participant Q as compiler and probe (in-process)
    end
    box Contending archkeel-core
        participant W as same revision or work key (in-process)
    end
    participant F as project / config, contract tree, Cargo manifests and .rs
    participant K as cache / R/channel-sha/work.lock, work.progress, driver-target
    participant B as cache / R/work-v2/key.lock, key.progress and key/ targets
    participant J as files / R/descriptors/pid-id/{config,indirect/config}/*.jsonl

    S-->>C: argv scan and stdin JSON, shell encodes, core decodes<br/>[static src/archkeel/cli/core_only.py:340–360,<br/>native/core/src/main.rs:117–148,<br/>native/core/src/scan.rs:88–96]
    C-->>F: read config TOML and contract JSON, core validates tree once<br/>[static native/collect/src/lib.rs:299–356,<br/>native/core/src/scan_contracts.rs:25–50,82–117]
    opt System request
        C->>C: preflight every part before collection<br/>[static native/core/src/scan.rs:144–170]
    end
    break Invalid contract tree or unsupported capability
        C-->>S: stderr JSON refusal and exit 2, no frame<br/>[static native/core/src/scan_contracts.rs:25–50,<br/>native/core/src/refusal.rs:43–70,<br/>native/core/src/main.rs:243–267]
    end
    opt Operator permits compiler receipts
        C-->>T: argv toolchain probes for rustc and rustc-dev, core reads text and exit status<br/>[static native/collect/src/rustc_facts.rs:187–213,381–384]
        opt Driver missing for this revision
            C-->>K: acquire this revision's exclusive file lock and recheck binary<br/>[static native/collect/src/rustc_facts.rs:96–107,<br/>native/collect/src/facts_lock.rs:48–59]
            activate C
            opt Another core needs the same cold revision
                W-->>K: contender waits for the file lock<br/>[static native/collect/src/rustc_facts.rs:98–107,<br/>native/collect/src/facts_lock.rs:48–59]
            end
            C-->>T: argv cargo build for embedded driver, using revision's driver-target<br/>[static native/collect/src/rustc_facts.rs:109–128,<br/>native/collect/src/rustc_facts_command.rs:65–78]
            T-->>A: pinned offline Cargo build<br/>[static native/collect/src/rustc_facts_command.rs:65–78]
            A-->>C: stdout JSON and process exit, core checks success<br/>[static native/collect/src/rustc_facts.rs:115–142,<br/>native/collect/src/progress.rs:29–57]
            C-->>K: stage and rename binary on success, then close guard on return<br/>[static native/collect/src/rustc_facts.rs:129–143,<br/>native/collect/src/facts_lock.rs:16–28]
            deactivate C
        end
        C-->>B: acquire exclusive workspace work-key lock<br/>[static native/collect/src/rustc_facts.rs:385–390,<br/>native/collect/src/rustc_facts_cache.rs:44–47]
        activate C
        opt Another core needs the same workspace key
            W-->>B: contender waits while progress thread reads key.progress<br/>[static native/collect/src/facts_lock.rs:48–59,78–87]
        end
        C-->>F: read and hash Cargo.lock<br/>[static native/collect/src/rustc_facts.rs:391–401]
        C-->>T: argv pinned Cargo metadata<br/>[static native/collect/src/rustc_facts.rs:394–397,<br/>native/collect/src/rustc_facts_command.rs:29–49]
        T-->>A: pinned offline Cargo metadata command<br/>[static native/collect/src/rustc_facts_command.rs:39–48,65–78]
        A-->>C: stdout metadata JSON and exit status, core caches answer by manifest<br/>[static native/collect/src/rustc_facts_command.rs:29–61,<br/>native/collect/src/rustc_facts_members.rs:60–70]
        Note over C,B: The holder's progress thread writes PID and step count as work advances.<br/>[static native/collect/src/facts_lock.rs:60–74]
        loop Full legacy check pass if configured, then release pass, in configuration order
            C-->>T: argv Cargo check or release build and paths, core reads stdout JSON and exit status<br/>[static native/collect/src/rustc_facts.rs:307–342,420–430,<br/>native/collect/src/rustc_facts_indirect.rs:53–104]
            T-->>A: pinned offline Cargo command and wrapper settings<br/>[static native/collect/src/rustc_facts_command.rs:65–78,<br/>native/collect/src/rustc_facts.rs:307–332,<br/>native/collect/src/rustc_facts_indirect.rs:78–100]
            A-->>D: Cargo passes rustc path and args for workspace unit, driver reads them<br/>[static native/collect/src/rustc_facts.rs:307–326,<br/>native/collect/src/rustc_facts_indirect.rs:78–100,<br/>tools/rustc-facts/src/main.rs:83–105,123–143]
            D-->>Q: argv rustc -vV, also --print sysroot if needed, driver reads stdout text<br/>[static tools/rustc-facts/src/main.rs:98–105,<br/>tools/rustc-facts/src/out.rs:135–165]
            D->>D: host rustc, record handovers and read optimized MIR in release<br/>[static tools/rustc-facts/src/main.rs:59–78,134–143]
            alt Check
                D-->>B: write unit JSONL under key/config/raw<br/>[static native/collect/src/rustc_facts.rs:321–325,346–350,<br/>tools/rustc-facts/src/out.rs:304–338]
            else Release
                D-->>J: write unit JSONL, include door rows only for the linked reader<br/>[static native/collect/src/rustc_facts.rs:426–430,<br/>native/collect/src/rustc_facts_indirect.rs:53–55,83–100,<br/>tools/rustc-facts/src/main.rs:65–73,<br/>tools/rustc-facts/src/out.rs:311–338]
            end
            A-->>C: stdout Cargo JSON and exit status for the build<br/>[static native/collect/src/rustc_facts.rs:335–342,<br/>native/collect/src/rustc_facts_indirect.rs:101–104]
            opt Successful check
                C-->>J: copy selected check receipts<br/>[static native/collect/src/rustc_facts.rs:346–362,<br/>native/collect/src/rustc_facts_cache.rs:153–165]
            end
        end
        C-->>B: release key lock after publishing receipts, or on error return<br/>[static native/collect/src/rustc_facts.rs:389–397,420–432,<br/>native/collect/src/facts_lock.rs:16–28]
        deactivate C
    end
    C->>C: derive workspace members, reuse manifest answer if present<br/>[static native/collect/src/rustc_facts_preparation.rs:65–84,<br/>native/collect/src/rustc_facts_members.rs:247–267]
    opt Member metadata not yet cached
        C-->>T: argv pinned Cargo metadata for the selected manifest<br/>[static native/collect/src/rustc_facts_members.rs:247–255,<br/>native/collect/src/rustc_facts_command.rs:29–49]
        T-->>A: pinned offline Cargo metadata command<br/>[static native/collect/src/rustc_facts_command.rs:39–48,65–78]
        A-->>C: stdout metadata JSON and exit status, core caches answer<br/>[static native/collect/src/rustc_facts_command.rs:29–61]
    end
    opt Outside-member evidence needs dependency resolution
        C-->>A: argv resolved metadata and optional permitted checks, core reads stdout JSON<br/>[static native/collect/src/rustc_facts_members.rs:355–360,411–442]
    end
    C->>L: typed Rust request, member result and optional legacy receipts or refusal<br/>[static native/collect/src/run.rs:41–61,145–178]
    L-->>F: read source layout, syntax and input hashes<br/>[static native/rust/src/collect.rs:34–74,94–106]
    opt Written compiler receipts requested
        L-->>J: verify check JSONL and read matching release door rows<br/>[static native/rust/src/type_reach.rs:247–264,299–329]
        L->>L: missing or invalid release receipt leaves written coverage incomplete<br/>[static native/rust/src/builder/written.rs:40–54]
    end
    alt Core aborts
        C-->>S: abnormal exit, shell rejects output, no verdict<br/>[static native/Cargo.toml:62–66,<br/>src/archkeel/cli/core_frame.py:290–307,<br/>src/archkeel/cli/core_only.py:76–84]
    else Handled collection refusal
        C-->>S: parse-work refusal on stderr or collection gap frame on stdout<br/>[static native/core/src/scan.rs:260–263,295–298,420–424,<br/>native/core/src/main.rs:243–267]
    else Typed reply
        L->>C: reply through thread join<br/>[static native/collect/src/run.rs:58–62,114–134,172–178,<br/>native/rust/src/lib.rs:79–88]
        C-->>J: verify release JSONL, bind indirect witnesses and reconcile coverage<br/>[static native/collect/src/run.rs:63–74,<br/>native/collect/src/rustc_facts_indirect.rs:165–225,254–296,311–322,384–395]
        C->>V: validate the typed reply<br/>[static native/collect/src/run.rs:63–91]
        V->>C: validated facts or refusal<br/>[static native/store/src/lib.rs:71–90, native/collect/src/run.rs:79–91]
        C->>M: bind facts and prepared contract, match operation witnesses<br/>[static native/core/src/dual_run.rs:219–235,<br/>native/core/src/engine.rs:159–192,249–263,<br/>native/model/src/window_patterns.rs:16–58]
        C->>E: evaluate rules once, decide UML, windows and run with holds<br/>[static native/core/src/engine.rs:145–152,185–192,<br/>native/core/src/rules.rs:78–120]
        E->>C: verdicts, coverage and premises, FAIL survives a hold<br/>[static native/eval/src/decide.rs:219–251,<br/>native/eval/src/run.rs:147–187]
        C->>P: render eval results and assemble frame document<br/>[static native/core/src/rules.rs:109–121,<br/>native/core/src/dual_run.rs:366–375,<br/>native/report/src/engine_frame.rs:71–119]
        P->>C: structured document with optional HTML<br/>[static native/report/src/engine_frame.rs:17–27,99–119]
        opt System request, after all parts finish
            C->>E: decide system from part results and scope<br/>[static native/core/src/scan.rs:167–178,<br/>native/core/src/system.rs:35–52]
            E->>C: system result, core joins part documents<br/>[static native/eval/src/run.rs:202–232,<br/>native/core/src/system.rs:79–105,130–136]
        end
        C-->>S: encode one JSON response to stdout, shell decodes once<br/>[static native/core/src/main.rs:243–267,<br/>src/archkeel/cli/core_frame.py:245–257,299–310]
    end
```

The check and release passes use default, no defaults, all features, and each member feature
alone without defaults. The limit is 16 member features. Check uses `--all-targets`.
Release may clean the prior workspace build and records indirect calls from optimized MIR.
A failed build leaves an unavailable check or incomplete release receipt. Missing receipts
are not proof of an empty inventory. Each required check configuration needs a verified,
matching release receipt for complete written coverage. A missing, incomplete, duplicate
or invalid release receipt leaves rules that need that coverage UNKNOWN unless a violation
is already proved. Verified check facts and other verified configurations still supply doors
(`native/facts/src/type_reach.rs:15`,
`native/collect/src/rustc_facts_members.rs:153–178`, `native/collect/src/rustc_facts.rs:307–319,420–445`,
`native/collect/src/rustc_facts_indirect.rs:23–45,64–104`, `tools/rustc-facts/src/windows.rs:85`,
`native/rust/src/type_reach.rs:241–264,299–329`, `native/rust/src/builder/written.rs:40–54`,
`native/model/src/written_doors.rs:121–153`, `native/eval/src/decide.rs:219–234`).

The revision lock applies only to a cold driver of the same channel and source digest.
The workspace lock key also includes the canonical scan root, manifest and test exclusion.
The key lock ends before the linked thread starts. Pruning and target reuse try another key's
lock without waiting. The core removes private receipts on normal return, including handled
errors. An abort can leave them on disk (`native/collect/src/rustc_facts.rs:90–143,380–392,426–432`,
`native/collect/src/rustc_facts_cache.rs:64–85,102–150`, `native/collect/src/rustc_facts_preparation.rs:39–49,95–106`).

| Boundary or transformation | Why it exists | Responsibility | Consumer | Necessary or historical | Remaining limit | Evidence |
|---|---|---|---|---|---|---|
| Cargo workspace inputs | Prove member identity and bound outside-member dependencies | Core asks Cargo | Compiler preparation and Rust thread | One member query per canonical manifest | Outside dependency resolution asks a separate graph question and can run checks with build permission | `native/collect/src/rustc_facts_command.rs:29–51`, `native/collect/src/rustc_facts_members.rs:247–267,331–360,411–442` |
| Compiler files | Carry resolved written sites and optimized call evidence | Driver writes, core and Rust collector verify | Model and eval | The private check copy outlives the lock | The indirect reader skips release door rows. The written reader needs them for complete coverage | `native/collect/src/rustc_facts.rs:346–362,426–431`, `native/collect/src/rustc_facts_indirect.rs:384–395`, `native/rust/src/type_reach.rs:299–329`, `native/rust/src/builder/written.rs:40–54` |
| Receipt and source facts | Retain typed site, binding and coverage evidence | Rust thread and core | Store, model and eval | Typed request, reply and receipt metadata | Compiler limits can leave UNKNOWN | `native/rust/src/collect.rs:34–74,94–106`, `native/collect/src/run.rs:51–91` |

**Observed, earlier comparison.** The lead Exchange entry at `2026-12-03T04:52Z`
records 13.23 s before and 6.99 s after `b1b84af99` for two parallel scans. This is
an earlier lock measurement. Runtime cost at `6bbf20b13` remains unmeasured here.

#### Python

```mermaid
sequenceDiagram
    box Python CLI
        participant S as validate (in-process)
    end
    box archkeel-core
        participant C as scan and orchestration (in-process)
        participant L as linked Python thread and Ruff (in-process)
        participant V as store (in-process)
        participant M as model (in-process)
        participant E as eval (in-process)
        participant P as report (in-process)
    end
    participant F as project / config, contract tree, pyproject.toml and .py

    S-->>C: argv scan and stdin JSON, shell encodes, core decodes<br/>[static src/archkeel/cli/core_only.py:340–360,<br/>native/core/src/main.rs:117–148,<br/>native/core/src/scan.rs:88–96]
    C-->>F: read config TOML and contract JSON, core validates tree once<br/>[static native/collect/src/lib.rs:299–356,<br/>native/core/src/scan_contracts.rs:25–50,82–117]
    opt System request
        C->>C: preflight every part before collection<br/>[static native/core/src/scan.rs:144–170]
    end
    break Invalid contract tree or unsupported capability
        C-->>S: stderr JSON refusal and exit 2, no frame<br/>[static native/core/src/scan_contracts.rs:25–50,<br/>native/core/src/refusal.rs:43–70,<br/>native/core/src/main.rs:243–267]
    end
    C->>L: start thread with typed Python request<br/>[static native/collect/src/run.rs:58–61,114–134,145–163]
    L-->>F: read selected and outside sources, parse with Ruff<br/>[static native/python/src/survey/mod.rs:102–132,<br/>native/python/src/survey/outside.rs:186–218,<br/>native/python/src/parse.rs:111–145]
    L->>L: bind parsed imports and inspect runtime evidence<br/>[static native/python/src/survey/mod.rs:138–180]
    alt Core aborts
        C-->>S: abnormal exit, shell rejects output, no verdict<br/>[static native/Cargo.toml:62–66,<br/>src/archkeel/cli/core_frame.py:290–307,<br/>src/archkeel/cli/core_only.py:76–84]
    else Handled collection refusal
        C-->>S: parse-work refusal on stderr or collection gap frame on stdout<br/>[static native/core/src/scan.rs:260–263,295–298,420–424,<br/>native/core/src/main.rs:243–267]
    else Typed reply
        L->>C: return typed facts and gaps through join<br/>[static native/python/src/lib.rs:79–108,<br/>native/collect/src/run.rs:58–62,114–134]
        C->>V: validate the typed reply<br/>[static native/collect/src/run.rs:63–91]
        V->>C: validated facts or refusal<br/>[static native/store/src/lib.rs:71–90, native/collect/src/run.rs:79–91]
        C->>M: bind facts and prepared contract, match operation witnesses<br/>[static native/core/src/dual_run.rs:219–235,<br/>native/core/src/engine.rs:159–192,249–263,<br/>native/model/src/window_patterns.rs:16–58]
        C->>E: evaluate rules once, decide UML, windows and run with holds<br/>[static native/core/src/engine.rs:145–152,185–192,<br/>native/core/src/rules.rs:78–120]
        E->>C: verdicts, coverage and premises, FAIL survives a hold<br/>[static native/eval/src/decide.rs:219–251,<br/>native/eval/src/run.rs:147–187]
        C->>P: render eval results and assemble frame document<br/>[static native/core/src/rules.rs:109–121,<br/>native/core/src/dual_run.rs:366–375,<br/>native/report/src/engine_frame.rs:71–119]
        P->>C: structured document with optional HTML<br/>[static native/report/src/engine_frame.rs:17–27,99–119]
        opt System request, after all parts finish
            C->>E: decide system from part results and scope<br/>[static native/core/src/scan.rs:167–178,<br/>native/core/src/system.rs:35–52]
            E->>C: system result, core joins part documents<br/>[static native/eval/src/run.rs:202–232,<br/>native/core/src/system.rs:79–105,130–136]
        end
        C-->>S: encode one JSON response to stdout, shell decodes once<br/>[static native/core/src/main.rs:243–267,<br/>src/archkeel/cli/core_frame.py:245–257,299–310]
    end
```

| Boundary or transformation | Why it exists | Responsibility | Consumer | Necessary or historical | Remaining limit | Evidence |
|---|---|---|---|---|---|---|
| Source to modules and imports | Name packages, namespace packages and literal imports | Python survey | Import and interface rules | Routes, targets and loader analysis reuse the selected import facts | A computed `import_module(name)` target remains open | `native/python/src/survey/mod.rs:138–180`, `native/python/src/survey/literal.rs:97–116,213–229` |
| Outside source to effects | Keep possible writes and loader changes visible | Python survey | Model and window rules | Parsed imports inform outside evidence | A whole-scope import-system hold is not a set of observed targets. Unread files become gaps | `native/python/src/survey/mod.rs:152–169`, `native/python/src/survey/outside.rs:186–244` |
| Reply and binding | Check types and input identity | Core and store | Model and eval | Typed ingest and reread | Stronger coverage needs evidence for the missing inputs | `native/collect/src/run.rs:79–109`, `native/collect/src/lib.rs:226–232`, `native/python/src/lib.rs:98–107` |

#### TypeScript

```mermaid
sequenceDiagram
    box Python CLI
        participant S as validate (in-process)
    end
    box archkeel-core
        participant C as scan and orchestration (in-process)
        participant L as linked TypeScript thread and Tree-sitter (in-process)
        participant V as store (in-process)
        participant M as model (in-process)
        participant E as eval (in-process)
        participant P as report (in-process)
    end
    participant F as project / config, contract tree, tsconfig, package.json, TS, JS and HTML

    S-->>C: argv scan and stdin JSON, shell encodes, core decodes<br/>[static src/archkeel/cli/core_only.py:340–360,<br/>native/core/src/main.rs:117–148,<br/>native/core/src/scan.rs:88–96]
    C-->>F: read config TOML and contract JSON, core validates tree once<br/>[static native/collect/src/lib.rs:299–356,<br/>native/core/src/scan_contracts.rs:25–50,82–117]
    opt System request
        C->>C: preflight every part before collection<br/>[static native/core/src/scan.rs:144–170]
    end
    break Invalid contract tree or symbol-dependent capability
        C-->>S: stderr JSON refusal and exit 2, no frame<br/>[static native/core/src/scan_contracts.rs:25–50,<br/>native/core/src/capability.rs:53–82,95–102,<br/>native/core/src/main.rs:243–267]
    end
    C->>L: start thread with typed TypeScript request<br/>[static native/collect/src/run.rs:58–61,114–134,179–183]
    L-->>F: read TSConfig, manifests, sources and HTML scripts<br/>[static native/typescript/src/collect.rs:68–106,143–150,<br/>native/typescript/src/config.rs:67–90,231–242,329–338,<br/>native/typescript/src/page_loads.rs:142–179]
    L->>L: share the external file parse, check page mode and measure each write<br/>[static native/typescript/src/syntax.rs:81–102,<br/>native/typescript/src/parse.rs:55–71,<br/>native/typescript/src/page_loads.rs:156–179,219–275]
    alt Core aborts
        C-->>S: abnormal exit, shell rejects output, no verdict<br/>[static native/Cargo.toml:62–66,<br/>src/archkeel/cli/core_frame.py:290–307,<br/>src/archkeel/cli/core_only.py:76–84]
    else Handled collection refusal
        C-->>S: parse-work refusal on stderr or collection gap frame on stdout<br/>[static native/core/src/scan.rs:260–263,295–298,420–424,<br/>native/core/src/main.rs:243–267]
    else Typed reply
        L->>C: return typed imports, page loads and gaps through join<br/>[static native/typescript/src/lib.rs:63–73,<br/>native/collect/src/run.rs:58–62,114–134]
        C->>V: validate the typed reply<br/>[static native/collect/src/run.rs:63–91]
        V->>C: validated facts or refusal<br/>[static native/store/src/lib.rs:71–90, native/collect/src/run.rs:79–91]
        C->>M: bind facts and prepared contract, match operation witnesses<br/>[static native/core/src/dual_run.rs:219–235,<br/>native/core/src/engine.rs:159–192,249–263,<br/>native/model/src/window_patterns.rs:16–58]
        C->>E: evaluate rules once, decide UML, windows and run with holds<br/>[static native/core/src/engine.rs:145–152,185–192,<br/>native/core/src/rules.rs:78–120]
        E->>C: verdicts, coverage and premises, FAIL survives a hold<br/>[static native/eval/src/decide.rs:219–251,<br/>native/eval/src/run.rs:147–187]
        C->>P: render eval results and assemble frame document<br/>[static native/core/src/rules.rs:109–121,<br/>native/core/src/dual_run.rs:366–375,<br/>native/report/src/engine_frame.rs:71–119]
        P->>C: structured document with optional HTML<br/>[static native/report/src/engine_frame.rs:17–27,99–119]
        opt System request, after all parts finish
            C->>E: decide system from part results and scope<br/>[static native/core/src/scan.rs:167–178,<br/>native/core/src/system.rs:35–52]
            E->>C: system result, core joins part documents<br/>[static native/eval/src/run.rs:202–232,<br/>native/core/src/system.rs:79–105,130–136]
        end
        C-->>S: encode one JSON response to stdout, shell decodes once<br/>[static native/core/src/main.rs:243–267,<br/>src/archkeel/cli/core_frame.py:245–257,299–310]
    end
```

| Boundary or transformation | Why it exists | Responsibility | Consumer | Necessary or historical | Remaining limit | Evidence |
|---|---|---|---|---|---|---|
| Project inputs to imports | Apply TypeScript and JavaScript settings and path rules | Linked collector | Model import rules | Cache parsed root and inherited TSConfig documents by path | An unsupported option or target can leave a gap | `native/typescript/src/config.rs:67–90,231–242,329–338` |
| Source and page scripts | Reuse trees across source and page analysis | Linked collector | Import and page-load facts | Cache the tree by path and require matching bytes. Mode-specific page analysis uses the same tree | Inline scripts parse separately. Unmeasured writes leave gaps | `native/typescript/src/syntax.rs:81–102`, `native/typescript/src/parse.rs:55–71`, `native/typescript/src/page_loads.rs:156–179,219–275` |
| Page facts to gaps or windows | Bind file serving to a contract premise | Model supplies evidence; eval decides | Report and run result | One observed global operation per site; approvals match that operation | Missing serving premise or unresolved load leaves a gap | `native/model/src/page_boundary.rs:31–110`, `native/eval/src/builtin.rs:87–126` |

#### Dart

```mermaid
sequenceDiagram
    box Python CLI
        participant S as validate (in-process)
    end
    box archkeel-core
        participant C as scan and orchestration (in-process)
        participant L as linked Dart thread (in-process)
        participant G as Tree-sitter and Dart C grammar (in-process)
        participant V as store (in-process)
        participant M as model (in-process)
        participant E as eval (in-process)
        participant P as report (in-process)
    end
    participant F as project / config, contract tree, pubspec.yaml, package metadata and .dart

    S-->>C: argv scan and stdin JSON, shell encodes, core decodes<br/>[static src/archkeel/cli/core_only.py:340–360,<br/>native/core/src/main.rs:117–148,<br/>native/core/src/scan.rs:88–96]
    C-->>F: read config TOML and contract JSON, core validates tree once<br/>[static native/collect/src/lib.rs:299–356,<br/>native/core/src/scan_contracts.rs:25–50,82–117]
    opt System request
        C->>C: preflight every part before collection<br/>[static native/core/src/scan.rs:144–170]
    end
    break Invalid contract tree or symbol-dependent capability
        C-->>S: stderr JSON refusal and exit 2, no frame<br/>[static native/core/src/scan_contracts.rs:25–50,<br/>native/core/src/capability.rs:53–82,95–102,<br/>native/core/src/main.rs:243–267]
    end
    C->>L: start thread with typed Dart request<br/>[static native/collect/src/run.rs:58–61,114–134,164–171]
    L-->>F: read selected sources and package metadata<br/>[static native/dart/src/discover.rs:87–172,381–431,<br/>native/dart/src/import_survey.rs:87–118]
    L->>G: parse bytes with linked language grammar<br/>[static native/dart/src/parse.rs:30–52,64–82]
    G->>L: syntax tree for directives and observed operations<br/>[static native/dart/src/parse.rs:44–60,75–87]
    L->>L: bind package and SDK URIs, library parts and conditional alternatives<br/>[static native/dart/src/import_survey.rs:108–126,<br/>native/dart/src/import_survey/edges.rs:94–143,145–210]
    alt Core aborts
        C-->>S: abnormal exit, shell rejects output, no verdict<br/>[static native/Cargo.toml:62–66,<br/>src/archkeel/cli/core_frame.py:290–307,<br/>src/archkeel/cli/core_only.py:76–84]
    else Handled collection refusal
        C-->>S: parse-work refusal on stderr or collection gap frame on stdout<br/>[static native/core/src/scan.rs:260–263,295–298,420–424,<br/>native/core/src/main.rs:243–267]
    else Typed reply
        L->>C: return typed imports, parts and gaps through join<br/>[static native/dart/src/import_survey/reply.rs:45–101,<br/>native/collect/src/run.rs:58–62,114–134]
        C->>V: validate the typed reply<br/>[static native/collect/src/run.rs:63–91]
        V->>C: validated facts or refusal<br/>[static native/store/src/lib.rs:71–90, native/collect/src/run.rs:79–91]
        C->>M: bind facts and prepared contract, match operation witnesses<br/>[static native/core/src/dual_run.rs:219–235,<br/>native/core/src/engine.rs:159–192,249–263,<br/>native/model/src/window_patterns.rs:16–58]
        C->>E: evaluate rules once, decide UML, windows and run with holds<br/>[static native/core/src/engine.rs:145–152,185–192,<br/>native/core/src/rules.rs:78–120]
        E->>C: verdicts, coverage and premises, FAIL survives a hold<br/>[static native/eval/src/decide.rs:219–251,<br/>native/eval/src/run.rs:147–187]
        C->>P: render eval results and assemble frame document<br/>[static native/core/src/rules.rs:109–121,<br/>native/core/src/dual_run.rs:366–375,<br/>native/report/src/engine_frame.rs:71–119]
        P->>C: structured document with optional HTML<br/>[static native/report/src/engine_frame.rs:17–27,99–119]
        opt System request, after all parts finish
            C->>E: decide system from part results and scope<br/>[static native/core/src/scan.rs:167–178,<br/>native/core/src/system.rs:35–52]
            E->>C: system result, core joins part documents<br/>[static native/eval/src/run.rs:202–232,<br/>native/core/src/system.rs:79–105,130–136]
        end
        C-->>S: encode one JSON response to stdout, shell decodes once<br/>[static native/core/src/main.rs:243–267,<br/>src/archkeel/cli/core_frame.py:245–257,299–310]
    end
```

| Boundary or transformation | Why it exists | Responsibility | Consumer | Necessary or historical | Remaining limit | Evidence |
|---|---|---|---|---|---|---|
| Grammar to parser | Compile the vendored C grammar and isolate the unsafe binding | `dart-grammar` supplies the language; the collector runs Tree-sitter | Dart directive survey | The grammar crate is a build boundary | No Dart analyzer process | `native/dart-grammar/build.rs:10–24`, `native/dart-grammar/src/lib.rs:14–23`, `native/dart/src/parse.rs:30–39` |
| Directives to package facts | Resolve relative, package and SDK URIs and assign parts | Dart discovery and survey | Model import rules | Default and distinct conditional URIs all supply possible edges | Collection does not choose the runtime branch | `native/dart/src/import_survey.rs:87–126`, `native/dart/src/import_survey/edges.rs:94–143,145–210` |
| Reply and binding | Check facts and input identity | Core and store | Model and eval | Typed ingest; named gap index only for tests or dump | Missing input or package evidence stays visible | `native/dart/src/import_survey.rs:127–157`, `native/dart/src/import_survey/reply.rs:67–101`, `native/collect/src/lib.rs:226–232` |

#### Removed since ec4c063e9

| Previous process, serialization, lock or data flow | Removal in the candidate |
|---|---|
| Rust and TypeScript sibling workers, private compressed frame, field restoration, worker digests and wheel members; Python and Dart request JSON round trip | `931fd6f98` links all four collectors and passes typed requests and replies. See [AD-406](decisions/ad-406-the-core-runs-the-typescript-collector-in-its-own-process.md). |
| Duplicate contract checks; collection before system contract checks | `1718111fb` reuses each tree. `f6a49e71c` preflights the system ([AD-2622](decisions/ad-2622-preflight-system-contracts-and-publish-capability-limits.md)). See [1] for deferred config refusals. |
| Separate Rust indirect verdict, duplicate scope calculation, holds suppressing rules | `bfa7493f8` leaves decisions with eval ([AD-2610](decisions/ad-2610-eval-owns-rule-verdicts.md)). `261b2c8be` preserves proved failures and prevents incomplete system scope from supporting a pass. |
| Rule evaluation for empty scan sections; encoding and decoding each part; decoding the shell frame again for output and Explorer | `6bbf20b13` skips empty sections, joins structured part documents, encodes the final response once and reuses the checked shell document. |
| Global Rust driver lock, repeat member query and check-only written coverage | `449b28cdd` locks by driver revision. `33487e1ef` shares member metadata and gates release door emission. `3ba64615b` requires matching release receipts ([AD-2634](decisions/ad-2634-release-receipts-hold-written-coverage.md)). |
| Repeated Python import walks and TypeScript parses; Dart test index in production | `cf7d72518` shares Python import evidence. `313efb249` gates the Dart index. `9333a7abc` caches TSConfig files and shares external source trees. |
| Grouped global writes and weaker approval witnesses | `44922545f` records each TypeScript write and strengthens Rust, Python import-system and Dart isolate witnesses ([AD-2639](decisions/ad-2639-bind-window-approvals-to-the-observed-operation.md)). See [2] for the remaining witness limits. |
| Name-based Explorer call binding, SQLite direction inference and historical exit used for verification | `313efb249` requires call IDs and adds MCP freshness. `9333a7abc` adds HTTP `verify` and labels Studio history. `05e00f481` removes the unused SQLite inference. |

#### Limits still visible

- **[1] Deferred configuration refusals.** An unsupported preparation result can be
  stored as a part refusal instead of stopping preflight. An earlier prepared part can
  then collect. A contract refusal takes the fatal path
  (`native/core/src/scan_contracts.rs:25–50`, `native/core/src/scan.rs:150–178,250–270`).
- **[2] Approval witness limits.** The Rust digest includes call kinds and the source file
  digest. It does not include the compiler's function-pointer signature or virtual receiver
  and method. A change to those facts elsewhere can keep an old match. Position or
  source digest changes can also reopen an approval after an edit
  that does not change the operation (`native/collect/src/rustc_facts_indirect.rs:254–296`,
  `native/typescript/src/page_loads.rs:270–275`, `native/facts/src/data/gap_data.rs:117–131`).
- **Rust test registry rows.** The fixture checks that `test_registry` is absent in its
  excluded case. It does not read the record. The written reader skips test unit bodies
  (`tests/test_collector_false_pass_rust_registration_scope.py:116–120`,
  `native/rust/src/type_reach_facts.rs:28–41`, `tools/rustc-facts/src/out.rs:274–291`).
- **Hold and evaluation scope.** Implicit test exclusion holds an otherwise passing
  non-file-size rule. It prevents an unused-public check that needs the omitted users.
  A non-empty harness sections request can still run its own evaluation. A live scan
  does not take that path (`native/eval/src/lib.rs:124–159`, `native/core/src/engine.rs:145–152,185–192`,
  `native/core/src/scan.rs:345–352`).

The diagrams do not measure scheduling or build cost.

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
