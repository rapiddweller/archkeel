# AD-4412: Rust navigation with rust-analyzer, without a build

**Status.** Accepted. The architect (Alexander Kell) confirmed these items in the review of
AD-4412 on 17 December 2026:

- the grants `candidate-links`, `Facts.source_call_candidates` and `Record.data` for `native-rust`;
- `RustAnalyzer` in `rust-settings` of `native-facts`;
- `navigate_rust` in `discovery` and `scan-inputs` of `native-runner`;
- the 8 rules `EXTERNAL-RA-*` that limit `ra_ap_*` and `triomphe` to the analyzer module;
- the 4 license exceptions and the 7 duplicate-version skips in `deny.toml`.

The same review decided crash isolation (decision 8) and when the analyzer runs (decision 9).
On the same day the architect confirmed the grants of the worker isolation: `Facts.coverage` for
`native-rust`; `navigation_worker` and `NAVIGATION_MEMORY_BYTES` for `native-runner`;
`source_call_limitations` in `source-files` of `native-facts`; `rust_navigation_worker` and
`RUST_NAVIGATION_WORKER` in `public` of `native-runner`; and the rule `EXTERNAL-CAP` for `cap` 0.1.2.

Applies [AD-4107](ad-4107-govern-structural-boundaries.md),
[AD-3245](ad-3245-evaluate-existing-tools-before-building-generic-capability.md) and the draft
[AD-4407](https://github.com/rapiddweller/archkeel/pull/2859).

## Problem

A Rust code index without a build has no call targets. Every written call site is unresolved,
because rustc receipts need an authorized build ([AD-1130](ad-1130-the-operator-allows-the-build-of-a-scanned-repository.md)).
AD-4407 measured 0 of 404 sampled Rust call lines without a build, and 404 with rust-analyzer.

## Decision

1. **Owner.** The Rust collector. The private module `analyzer` is the only code that imports
   `ra_ap_*`. The root contract has one `external_dependency_scope` rule for each imported crate
   (`EXTERNAL-RA-*`), limited to `native.archkeel_rust_collector.analyzer`.
2. **Library, not a language server.** The core links `ra_ap_ide` 0.0.372 and its sibling crates
   with exact pins. It starts no language server, no Cargo, no build script and no proc-macro
   server.
3. **Crate graph from our manifests.** `analyzer/graph.rs` makes a plan from the workspace that the
   collector already read: the scanned files, each target of each member, the editions, the
   workspace path dependencies, all declared features and `cfg(test)`. The host target sets the
   other `cfg` values. `core`, `alloc` and `std` come from `rust-src` of the pinned toolchain.
   The runner finds that directory with `rustup`. The collector build records Cargo's
   `CARGO_CFG_TARGET_HAS_ATOMIC`. Navigation uses these widths to select atomic or fallback
   implementations. A fixed list could enable an unsupported width. The analyzer coverage
   test compares pointer and 128-bit calls with the build target.
4. **Trust class.** The result is a `SourceCallCandidate` (AD-2491) with the new binding
   `analyzer { producer: "rust-analyzer 0.0.372" }` and `trust: linked`. Admission sets `trust` to
   `unverified` for a decoded reply. The analyzer never sets `compiler_target`, `written_target`
   or a direct-call witness. Eval reads no navigation candidate. rustc receipts stay the only
   compiler evidence, and a rule that needs compiler evidence still needs rustc.
5. **Only written calls without a compiler binding.** One candidate for each scanned function or
   method that rust-analyzer names at the call or method-call name. A site with a compiler
   binding keeps it and gets no candidate.
6. **Each other outcome stays visible.** The reason of the call record adds
   `rust-analyzer 0.0.372: <outcome>`: `no definition`, `definition outside the scanned files`,
   `definition is not one scanned function`, or `several definitions`. Several scanned
   definitions give several candidates for one call. The Explorer query links none of them.
   One scanned definition next to a definition outside the scan or a definition that is not a
   function gives no candidate: one candidate reads as a unique link.
7. **Selectable.** The core request field `rust_navigation` controls the analyzer of a code index.
   `ScanRequest::navigates_rust` is the one place that decides it (decision 9). Without the
   analyzer the collector does no extra work.
8. **Crash isolation.** rust-analyzer runs in a worker process: the core binary with the argument
   `rust-navigation`. The collector writes the plan as JSON to the worker and reads its answers:
   for each written call name, the places of the definitions. The collector builds each candidate
   from its own records and ignores an answer at an unknown place.
   - Limits: 600 s for the worker (`analyzer/worker.rs`), and 4 GiB of heap
     (`NAVIGATION_MEMORY_BYTES`). The core enforces the memory limit with a limited global
     allocator (`cap`). The allocator has no limit outside the worker.
   - The pipes of the worker are read on detached threads. A descendant of the worker that keeps
     a pipe open cannot hold the scan past the time limit.
   - A crash, a panic, a signal, the time limit, the memory limit or an unreadable reply becomes
     `Rust navigation failed: <cause>`. The cause is the exit status and the end of the standard
     error of the worker. A missing `rust-src` becomes `rust-analyzer has no standard library
     sources: calls on its types stay unresolved`.
   - A `rust-src` with `core` but without `alloc` or `std` loads no standard library. The local
     calls still link.
   - These texts go to `coverage.source_call_limitations`, and the part states
     `source_calls: partial`. They are not collection gaps. Eval reads neither, so no verdict
     depends on them. Without a limitation a selected analyzer states `source_calls: complete`.
   - The Explorer stores the texts as `call_coverage_limitations` in the coverage that each answer
     returns.
9. **When it runs.** The selection uses the analysis request, not a contract rule kind
   (AD-4406 amends AD-3426).
   - A Discovery code index (Studio, MCP, Discovery) navigates by default. `rust_navigation: false`
     turns it off.
   - A Discovery scan without a code index indexes no calls, so it does not navigate.
   - A verification scan (CLI `validate`, CI gate) navigates only when a rule requests this
     evidence. No rule kind reads navigation evidence today, so a verification scan does not
     navigate. `rust_navigation: true` without `code_index` is refused. When a rule kind needs the
     evidence, Eval states that need through the analysis request.

### Build or reuse for the memory limit (AD-3245)

1. *Does an established deterministic implementation exist?* Yes: `cap` 0.1.2 (`MIT OR
   Apache-2.0`, 413 lines, about 2.8 million downloads). It wraps the system allocator and
   refuses an allocation over a limit.
2. *Can it remove our own code completely?* Yes. Without it we would need `unsafe` code
   (`setrlimit` in `pre_exec` or our own allocator), which the workspace forbids. `RLIMIT_AS`
   also has no effect on macOS.
3. *Does it keep the guarantees?* Yes. A refused allocation is an error or an abort of the
   worker only. The collector reports the cause. It never guesses an answer.
4. *Is the total cost lower?* Yes: one small crate without dependencies, and no platform code
   of ours.

## Measured cost and recall

Apple M5 Pro, toolchain 1.100.0. The worker rows use the gate profile of the core (opt-level 1,
no LTO). The release rows measured the analyzer in the scan process, before the worker existed.

| Input | Candidates before / after | Time off / on | Peak memory off / on |
| --- | ---: | ---: | ---: |
| fd `d5e53849ce96`, worker | 0 / 778 | 0.11 s / 1.6 s | 35 MB / 309 MB, largest process |
| ArchKeel engine `a3be80095`, worker | 0 / 20,639 | 3.1 s / 15.3 s | 693 MB / 832 MB scan, 1,230 MB worker |
| fd, release profile (LTO), in the scan process | 0 / 778 | 0.6 s / 2.4 s | 37 MB / 332 MB |
| ArchKeel engine, release profile (LTO), in the scan process | 0 / 20,639 | 3.8 s / 22.8 s | 791 MB / 1.89 GB |

- **Same candidates:** the worker gives the same candidates as the analyzer in the scan process,
  on both inputs.
- **Memory:** on the engine, `ps` sampled the scan process and the worker separately.
- **Memory limit:** a worker that reads more than 4 GiB of input stops at 2.0 GB with
  `cannot read the plan: out of memory`.
- **Binary and build:** the release binary of the core is 33.3 MB with the analyzer. A clean
  release build with two jobs takes 26 minutes on this machine.

On fd, the Cargo-loaded rust-analyzer of the same version (offline metadata, all dependencies,
no build scripts, no proc macros) names a scanned function at 250 call sites outside test code.
The analyzer links 242 of them. The 8 others resolve through traits of dependency crates
(`clap`, `From`, `Ord`), which the graph does not load. 533 further links are in `cfg(test)` code.
At 233 of the 234 sites that both name, the targets agree. At `src/filter/time.rs:32` the analyzer
links the `cfg(test)` variant of `now()`, because its graph enables `cfg(test)`.

## Rejected alternatives

- **The rust-analyzer LSP process.** Another executable in six wheels, a protocol and a lifecycle.
- **`ra_ap_load-cargo`.** It runs `cargo metadata` and loads all dependencies: 1.0 GB and 5.4 s
  on fd in the spike, and a child process that the collector does not start.
- **Our own name resolution.** It rebuilds a compiler (owner direction, item 2).
- **The analyzer in the scan process.** The release profile aborts on a panic, so a rust-analyzer
  panic would stop the whole scan.
- **The whole Rust collection in the worker.** A decoded reply loses its written sites and its
  linked trust (Admission). The worker returns only the answers of rust-analyzer.
- **A collection gap for a failure.** A gap holds rules as UNKNOWN. Navigation must not change a
  verdict.

## Limits

- Dependency crates outside the workspace are not loaded. Calls through their types or traits
  stay unresolved with a reason.
- Macro-generated items and proc-macro output are not expanded by a server. `macro_rules!` runs.
- One `cfg` set is active: the host target, all declared features and `cfg(test)`. Code for
  another platform stays unresolved. Where `cfg(test)` and `cfg(not(test))` define the same name,
  the link goes to the test variant.
- A `dyn` or generic call names the trait declaration, not a runtime implementation.
- Each file is read with the edition of its first crate, as `goto_definition` reads it (#2880).
  A file that targets of two editions share follows the first one.
- The dependency adds about 300 crates and a longer clean build.
- The worker gets the text of every scanned file in one message. The scan process holds that
  copy for the life of the worker.

## Tests

- Use the atomic widths of the ArchKeel binary target for `target_has_atomic`.
  Without the pointer flag, navigation can select an inactive local fallback
  for `AtomicUsize::new`. The collector test checks the selected declaration
  without running a compiler on the project.
- `collection/collectors/rust/tests/unit/analyzer_tests.rs`: links across crates and modules,
  a `dyn` call to the trait declaration, no candidate without selection, each outcome reason,
  definition and call evidence, two runs give the same candidates, and the pin of the producer.
  A missing library and a failed worker are limitations: the calls and the gaps stay the same as
  without the analyzer. A partial `rust-src` keeps the local links. One scanned definition next
  to an outside or a non-function definition gives no candidate; the test changes real answers of
  rust-analyzer for this.
- `collection/collectors/rust/tests/unit/analyzer_worker_tests.rs`: the worker gets the plan and
  its answers arrive unchanged. The time limit stops a worker. Each failure names its cause: no
  command, no executable, an unreadable reply, a signal, and an error reply. A descendant that
  keeps the pipes open cannot hold the scan.
- `tests/test_explorer_call_paths.py`: a limitation reaches the stored coverage of the Explorer.
- `core/tests/unit/scan_navigation_tests.rs`: a Rust code index navigates unless the request
  turns it off. A verification scan does not navigate, keeps its verdicts after a navigating code
  index, and refuses an explicit `rust_navigation: true`. In a core unit test the worker is the
  test binary, so the navigation ends as a named limitation.
- `collection/collectors/rust/tests/unit/analyzer_coverage_tests.rs`: walked source text reuse,
  unreadable source limitation, unexamined call site limitation, nested method and closure caller
  anchors, literal `include!` shadowing and missing built-in or non-literal `include!` limitations.
- `tests/test_mcp_code_analysis.py`: `test_rust_navigation_preserves_both_call_sites_without_a_build`
  and `test_rust_closure_callers_round_trip` through SQLite and `call_paths`.

## Amendment: Edition, callers, closures, coverage, include! and macro limits (OD-I)

**Status.** Accepted (Owner Decision OD-I, confirmed on 18 December 2026 after the 100-call-site
oracle check found 0 wrong links). Consolidated from #2896, #2897, #2899, #2898, #2901 and #2902.
No new contract grants or permissions are added. Eval still reads no navigation candidate, closure
symbol of a code index or `source_call_limitations`.

### Behavior changes

1. **Effective Rust edition (#2896), superseded by [AD-4445](ad-4445-select-nested-cargo-manifests-from-git.md).**
   `manifest::read` resolved `Edition` (`2015`, `2018`,
   `2021`, `2024`, `Unknown`) once. An omitted `package.edition` selects `2015`. Only
   `edition.workspace = true` inherits `workspace.package.edition`. Unsupported or missing
   inherited years emit a manifest problem (`Unknown`), stop `modules/walk.rs` with `Unknown`, and
   cause `analyzer/graph.rs` to decline the plan as a navigation limitation.
2. **Written caller anchors (#2897).** In a code index, `scan_calls.rs` records the enclosing
   function or `impl`/`trait` method site on `Call.owner`. `call_sources.rs` attaches
   `source_definition_id` to unresolved calls only when `definition_anchors()` holds a unique
   same-module anchor whose `body_end` contains the call. Nested items and async blocks do not
   borrow the outer caller. Verification `Builder::calls` stays unchanged.
3. **Closure callers (#2899).** When `code_index` is true, `scan_calls.rs` records closures and
   `symbols/declarations.rs` publishes each closure as a private `SymbolFact::Function` with
   `lexical_parent_id` pointing to its enclosing function or closure. `calls_tests.rs` verifies
   that deferred calls stay unresolved during verification.
4. **Walked source reuse and call-site coverage (#2898).** `tree.rs` captures scanned module texts
   and read failures into `Walked.navigation_files` instead of re-reading them in `graph::plan`.
   The `Inputs` wrapper is removed. `analyzer.rs` emits `"File is not valid UTF-8: ..."` for
   unreadable modules and `"{PRODUCER} did not examine N written call sites; first: ..."` when a
   written site receives no `query::Answer`.
5. **Literal `include!` loading (#2901).** When `code_index` is true, `scan_macros.rs` records
   `include!` arguments. `graph::plan` loads literal `include!` paths once through `SourceTree`
   without re-reading walked modules, and `query.rs` checks `sema.expand_allowed_builtins` on
   `include!` calls so rust-analyzer expands included declarations instead of linking a false
   dependency target.

### Named limitations (OD-I)

- **Non-literal or unexpanded `include!` (#2901).** Non-literal `include!` expressions (such as
  `concat!(env!("OUT_DIR"), ...)`), paths outside the root, unreadable included files or failed
  built-in `include!` expansion stop the navigation plan with a named `Rust navigation failed`
  limitation in `source_call_limitations`. ArchKeel adds no own `include!` or `OUT_DIR` heuristic.
- **Procedural macro and derive shadowing (#2902).** An item that only a procedural macro or
  derive expansion can show (including a macro-generated module or function that shadows a glob
  import or extern prelude path) is an accepted named limitation. ArchKeel starts no proc-macro
  server and adds no syntactic shadowing heuristic (`#2902`'s `record_shadowable_calls` heuristic
  is not kept).
- **Existing caller and closure boundaries.** Async blocks, nested items and cross-file inherent
  `impl` methods without a same-module type declaration (AD-351) do not receive a caller
  `SymbolFact` and do not borrow an enclosing caller.

### Measured recall and verdict sweep

- **ArchKeel `src/engine` (`--code --config src/engine/archkeel.toml`, no build):** `call_paths`
  `source_candidates` rose from `0` on `df0d68334` (`2,177` system total, Python only) to
  `19,718` (`21,895` system total; `unlinked_calls` fell from `104,548` to `85,029`).
- **Cargo-loaded `rust-analyzer 1.88.0` oracle on `src/engine` sample (10 symbols):** `13 / 13`
  1-hop `call_paths` sites matched the oracle (`0` wrong links, `ak_only = 0`).
- **Cargo-loaded `rust-analyzer 1.88.0` 100-site oracle (`seed = 20261218`):** `96 / 100` sampled
  call sites matched across `call_paths` (`25` `source_candidate` sites + `25` LSP `outgoingCalls`
  workspace targets per repository; `0` wrong links):
  - `src/engine` (`fb90ce4470eb5c77271e72d08d726d175e5c496d`, `19,718` `source_candidates`,
    `77,039` `unlinked_calls`): `48 / 50` matched (`6` through `#2899` closure callers), `2` missing
    (`macro_generated_item`: `record!` getters `spelling()` and `annotation()` in `model_uml.rs`),
    `0` wrong links.
  - `sharkdp/fd` (`f8d4e0e7de6e502b80b6d77f169e5b4a20f6742d`, `742` `source_candidates`, `1,663`
    `unlinked_calls`): `48 / 50` matched (`1` through `#2899` closure callers), `2` missing
    (`enum_variant_constructor`: `SizeFilter::Min` and `SizeFilter::Max` in `src/filter/size.rs`),
    `0` wrong links.
- **PR #2899 reference counts (prior tree-sitter / Serena oracle runs):** `81 / 81` missing closure
  callers recovered; `fd` `86 -> 108 / 117`; `src/engine` `162 -> 221 / 287`; `0` wrong links.
- **Verdicts unchanged:** `make self-check` passes (`0` violations, `129` unknown gaps, `0`
  cycles); `archkeel validate --system --config src/archkeel/archkeel.toml --json` keeps all
  verdicts, `87` rules, `65` gaps and `0` violations identical to `df0d68334`. `httpx` baseline
  `validate` and `mcp` outputs are equal.

## Amendment: the code index keeps the written links (#3086)

**Status.** Proposed. The owner approved the plan on 24 December 2026.

**Reason.** A scan without a code index resolves the written path of a call. The code index skipped
this step and recorded the same call as unresolved. That row then replaced the linked row of the
project scan. Without rust-analyzer, a session lost each Rust link when the code index was ready.

1. **One resolver.** `written_paths.rs` decides which function a written path names. Both scans use
   it, so both give the same witness for the same source. The code index also reads test code.
2. **The better answer wins.** The code index can see source that the project scan leaves out, for
   example a `#[cfg(test)]` parameter that hides a function. Then its open call replaces the link.
   Report does not protect the replaced link.
3. **A contradiction opens the call.** rust-analyzer sets no written target (decision 4). It can
   contradict one. When it names one other scanned function, Report stores the call without a target,
   as `unknown`, with the reason. Report sees both declarations. When it names a definition outside
   the scan, a definition that is not one scanned function, or several definitions, Report has no
   declaration to compare. Then the collector withdraws the written target and names the cause.
   `no definition` is no contradiction.
4. **Compiler evidence stays first.** A site with a compiler fact or a compiler gap gets no written
   target. Item 5 of [AD-4411](ad-4411-keep-conflicting-rust-compiler-call-candidates.md) now applies
   only to a call without a written target.
5. **A test function is no target of production code.** The code index reads `#[cfg(test)]` items as
   code. A production build does not have them, and another item can have the same name there. So a
   call to such a function gets a written target only when its caller is also in the test build only.
   rust-analyzer can still name the function as a candidate (see Limits).

No verdict changes: a verification scan has no code index, and its resolver is the same code.

**Tests.** `written_paths_tests.rs`, `analyzer_written_tests.rs`, `code_store_conflict_tests.rs` and
`test_the_code_index_keeps_written_links_without_rust_analyzer`.
