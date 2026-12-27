# AD-4407: Reuse language resolvers for code navigation

**Status.** Owner decision, 17 December 2026. **Owner:** Alexander Kell.
Extends [AD-4107](ad-4107-govern-structural-boundaries.md) for navigation evidence.
The #2714 series stays frozen.

## Decision

**Measure deeply. Govern structurally. Prove selectively.** The contract defines
what we govern. It does not define the limits of what we can observe.

Navigation is category A: evidence acquisition. Exploration, discovery and impact
analysis justify this evidence without a binding rule. Each language collector owns
its resolver. Keep expensive analysis independently selectable. Pin the tool and
its inputs. Run offline and deterministically. Record provenance and locations.
Keep ambiguity, incomplete collection and unsupported capability explicit.

| Language | Authorized producer | Boundary |
| --- | --- | --- |
| Rust | Use rust-analyzer as the navigation producer through pinned `ra_ap_*` crates. | Keep rustc for verification. Respect the operator's build permission. |
| Python | Run packaged Pyrefly 1.5.3 with `--report-scip` for call navigation in Code and Explorer, and in Verification. | Join callable definitions to written calls. In Verification, a target can decide an open call. It adds no import edge. |
| Java | Embed java-analyzer at one exact revision of the reviewed fork ([AD-4465](ad-4465-publish-written-jvm-calls.md)). | Run it in a worker process. Read a JDK as an input. Start no JVM. Keep import edges and verdicts independent. |
| TypeScript | Keep the embedded tsrs compiler. | Fix evidence loss first. Trace missing sites and targets before extending resolution. |
| Dart | Use the analysis server when a compatible Dart SDK is installed. | Otherwise report an explicit capability gap. Do not fetch an SDK during a scan. |

These are decisions, not claims that the integrations have shipped. Navigation
evidence never becomes a binding proof without a separate architect decision.
The owner approved this use of Python call evidence in Verification on 26 December 2026.
An unresolved call keeps its written name. A callable outside the project is known.
Missing or failed resolver evidence leaves the affected calls open.
An unresolved observation alone is not a violation or an UNKNOWN verdict.
Eval decides whether missing evidence affects a binding decision.

### Resolver integration (binding requirements)

1. **Restrict each dependency to its language collector.** Define an
   `external_dependency_scope` rule for each resolver dependency, including
   the Dart server bridge. Allow only the owning collector. An import by any
   other component must FAIL. Follow `EXTERNAL-TSRS-*` in the
   [root contract](../../../.archkeel.json). Schema 6 permits rules only at
   the root. List new permissions under **Architect confirmation needed**.
   Keep each adapter private to its collector crate. Publish only the typed
   FACTS reply. No resolver type may enter FACTS, Model, Eval, Report or the shell.
2. **Preserve the trust class.** Map each result to the existing FACTS call,
   reference, import or symbol record. Keep the location, producer, pinned
   version and trust class. Extend FACTS only when no existing record can
   express the result. Document the missing meaning. Admission must keep
   navigation evidence separate from compiler evidence and binding proof.
3. **Remove 100% of the replaced implementation.** In each language's final
   integration PR, remove all replaced code, duplicate indexes, obsolete
   tests, helpers, parameters, contract entries and documentation. Keep no
   fallback or feature flag for the old path. For each retained part, name
   the case the resolver does not cover and the consumer that needs it.
   List the deleted modules and functions. Include `git grep` results showing
   no remaining references, the self-check and a before-and-after recall
   comparison on the same sites. Show that no evidence was lost.

### Recover existing evidence first

The baseline had 1,349 confirmed call lines. `call_paths` returned 379 with a
resolution and 48 without one. Only `query_graph` returned another 76.
The last two groups need no language resolver. A query-only experiment returned all 503
graph sites with a resolution. It lost no baseline site. **846 call lines still lack
a matching graph link.** A written call can exist without that link.

[PR #2868](https://github.com/rapiddweller/archkeel/pull/2868) raised Immer
call recall from 231/370 (62.4%) to 350/370 (94.6%) with the same tsrs compiler.
The collector kept callers in object literals and targets for `let` functions
whose bindings never change. This comparison uses 370 sites from the TypeScript
5.9.3 checker. The broader sample below uses 242 Immer call lines.

The largest gap is Rust. For navigation without a build, require a reproducible
workspace without executing project code. Do not retry a verification refusal
with navigation evidence.

## What Serena does

In the tested Serena 2.1.0 LSP configuration, the
[symbol tool](https://github.com/oraios/serena/blob/v2.1.0/src/serena/tools/symbol_tools.py#L158)
selects a declaration. [Serena](https://github.com/oraios/serena/blob/v2.1.0/src/serena/symbol.py#L836)
asks [SolidLSP](https://github.com/oraios/serena/blob/v2.1.0/src/solidlsp/ls.py#L2501)
for referencing symbols. SolidLSP sends `textDocument/references`, locates enclosing
symbols and filters results. The language server supplies the semantic locations.
Serena does more than forward messages. It does not implement these four type systems.

| Language | Process from the launch logs |
| --- | --- |
| Python | Pyright 1.1.403 via `uvx`, `pyright-langserver --stdio` |
| Rust | rust-analyzer 1.88.0 for fd and 1.100.0 for the engine, from rustup |
| TypeScript | `typescript-language-server` 5.1.3 with tsserver 5.9.3 |
| Dart | Dart SDK 3.7.1, `dart language-server` |

These are observed choices, not universal defaults. The engine needed `src/engine` as
the workspace. The repository root returned no Serena references for all 100 engine
declarations. The import comparison used `search_for_pattern`, not semantic resolution.

Serena returned 1,348 of 1,349 call lines and all 73 non-call references.
It missed `run_contract` at `src/archkeel/cli/core_only.py:63`. The graph already links
the alias to `contract.py:39`. In TypeScript, 72 further results disagreed with the
selected static declaration. An interface reference can describe a useful relationship
without proving which implementation runs.

## AD-3245 answers

Apply [AD-3245](ad-3245-evaluate-existing-tools-before-building-generic-capability.md)
to **replacement** of a production responsibility. A new navigation producer
can add evidence without replacing a separate proof. The removal requirement
above applies to every responsibility it takes over. The guarantees still
apply. The table evaluates replacement of existing evidence
and proof, not just acquisition of navigation data. “Conditional” requires fixed
inputs and an explicit coverage check.

| Language and candidate | Established, deterministic for this use? | Removes our implementation completely? | Preserves evidence and UNKNOWN? | Lower total cost? | Choice |
| --- | --- | --- | --- | --- | --- |
| Python: ty | Established server; conditional repeatability | No: misses existing sites and lacks binding witnesses | No: a type result does not prove alias safety | Unproven: private Rust API | Navigation producer |
| Python: Pyright | Established; conditional on environment and stubs | No: misses an alias in reverse search | No: no proof for opaque operands | No demonstrated saving with Node | Cross-check ty |
| Python: Jedi | Established; conditional on interpreter and paths | No: loses existing links | No: inference can return alternatives | No demonstrated saving with a Python worker | Benchmark only |
| Rust: rustc facts | Yes, for the validated build and configuration | No: retains written sites and receipt validation | Yes, within the admitted scope | Already in use; builds can be expensive | Verification producer |
| Rust: rust-analyzer | Established; conditional on the loaded crate graph | No: cannot replace compiler receipts | No: no equivalent build or macro coverage | Unproven: workspace loading, size and startup | Navigation producer |
| TypeScript: tsrs | Yes, pinned compiler and host inputs | Yes for compiler semantics; retain evidence mapping | Yes within the existing contract | Yes versus a second runtime | Keep the existing producer |
| TypeScript: tsserver | Established; conditional on project readiness | No: no drop-in snapshot host or admission | No: references include other static targets | No demonstrated saving with Node | Reference oracle |
| TypeScript: tsgo | Tested preview; repeatability unproven | No: still needs the host and admission | No: target conflicts remain | Unproven despite fast queries | Benchmark only |
| Dart: analysis server | Established; conditional on SDK and packages | No: no call resolver to remove; ownership rules remain | No: one SDK configuration cannot cover all directives | Use an installed SDK only | Navigation producer when available |

## Measured coverage

Use the [comparison questions](../../comparison.md) as anchors. The broader sample
uses the same pinned inputs for every resolver. The ArchKeel baseline is `70d3cd638`.
The code review for this decision uses `a3be80095`.

| Input and revision | Declarations | Confirmed calls | ArchKeel with resolution | ArchKeel graph | Serena |
| --- | ---: | ---: | ---: | ---: | ---: |
| HTTPX `e347fb5e93b9` | 100 | 132 | 59 | 66 | 132 |
| ArchKeel Python `f932d290dd14` | 100 | 203 | 9 | 67 | 202 |
| fd `d5e53849ce96` | 100 | 117 | 0 | 0 | 117 |
| ArchKeel engine `f932d290dd14` | 100 | 287 | 0 | 0 | 287 |
| Immer `f7ed8c8f61d4` | 100 | 242 | 136 | 149 | 242 |
| ArchKeel Studio `f932d290dd14` | 100 | 227 | 175 | 221 | 227 |
| args `7a2dfb528768` | 78 | 141 | 0 | 0 | 141 |
| Total | 678 | 1,349 | 379 | 503 | 1,348 |

Select module functions, methods, nested functions, receivers, re-exports, local
imports and anchors where present. Rotate through the groups. Prefer declarations
with uses, then those with at most 80 potential calls. Break ties by the SHA-256
of the path and line tuple. Include all 78 eligible Dart declarations.
Keep the original sample, including two engine test declarations. Exclude test
uses and overload declarations. One Immer type file had a Tree-sitter parse error.
It supplied no sampled declaration. This is a sample, not a completeness claim.

Count one declaration, use file and line. Two calls to that declaration on one
line count once. Identify written uses with Tree-sitter. Require one matching
definition at the identifier. Use Pyright 1.1.401, rust-analyzer 1.88.0, Dart 3.12.2
and TypeScript 5.9.3 compiler symbols and signatures. Map overloads to their
implementation. Exclude ambiguous targets. Reverse references from the same
resolver family measure agreement, not independent proof of correctness.

Query references at each declaration. Intersect returned lines with the fixed
call and non-call sets. A reference is not automatically a call. Count a published
ArchKeel source candidate with its binding as navigation, never as runtime proof.
“Recovered” counts missed typed answers found by the alternative. “Lost” counts
typed answers that the alternative misses. Neither count is a product improvement.

| Direct resolver or current producer | Calls matched / total | Recovered / lost | Non-call references | Import probes | Other static target / unconfirmed |
| --- | ---: | ---: | ---: | ---: | ---: |
| Python current query | 68 / 335 | — | 0 / 25 | 566 / 583 | 0 / 0 |
| ty 1.5.0 | 329 / 335 | 263 / 2 | 25 / 25 | 583 / 583 | 0 / 0 |
| Pyright 1.1.401 | 334 / 335 | 266 / 0 | 25 / 25 | 583 / 583 | 0 / 13 |
| Jedi 0.19.2 | 299 / 335 | 231 / 0 | 24 / 25 | 583 / 583 | 0 / 5 |
| Rust current query, no build | 0 / 404 | — | 0 / 5 | 2,595 / 2,605 | 0 / 0 |
| rust-analyzer 1.88.0 | 404 / 404 | 404 / 0 | 5 / 5 | 2,561 / 2,605 | 0 / 0 |
| TypeScript current query, tsrs | 311 / 469 | — | 0 / 43 | 459 / 474 | 0 / 0 |
| tsserver 5.9.3 via LSP | 469 / 469 | 158 / 0 | 43 / 43 | 459 / 474 | 72 / 18 |
| tsgo 7.0.0-dev.20260707.2 | 469 / 469 | 158 / 0 | 43 / 43 | 459 / 474 | 63 / 18 |
| Dart current query | 0 / 141 | — | 0 / 0 | 28 / 28 | 0 / 0 |
| Dart 3.12.2 | 141 / 141 | 141 / 0 | 0 / 0 | 28 / 28 | 21 / 32 |

The last column counts extra reference lines, not incorrect runtime calls.
It excludes imports. A zero denominator tests nothing. ArchKeel counts import
**statement locations** with a resolution. For the alternatives, probe one
position per first-party statement: the module or first name in Python, the
first Rust use path, or the TypeScript or Dart specifier. Require one target
in a sampled source file outside the statement. This does not verify each
imported member or compare the correctness of all module bindings.

### Which misses the alternatives recover

- **Python.** Of 267 misses, Pyright finds 54 self and 50 other receiver calls,
  49 cross-module and 37 same-module calls, 24 nested targets, three nested
  callers, 20 local imports and 29 calls outside the scan root. It misses the alias.
  ty finds the same groups except one self and two other receiver misses.
  It also loses two existing calls to `_get_content_decoder` in HTTPX
  `_models.py:894,994`. Jedi misses 15 other receivers, 12 cross-module calls,
  eight local imports and the alias. For `locate_core`, ty and Pyright find
  17/17 and Jedi finds 1/17. The 29 calls and 17 imports outside the root
  need a scope decision. A resolver cannot authorize a larger scope.
- **Rust.** rust-analyzer finds 177 other and 92 self receiver calls, 67 cross-module
  and 49 same-module calls, 18 nested targets and one nested caller. It supplies
  targets for the ten missed import probes. It loses 44 others: 32 have two
  locations, six have none and six point outside the sampled files.
  No scanned Cargo build was authorized for this comparison. The zero measures
  default navigation. It says nothing about recall with rustc receipts.
- **TypeScript.** Both servers find 47 cross-module and 40 same-module calls,
  39 nested targets and 32 nested callers. These include all 90 misses in the
  re-export sample group. Both leave 15 CSS imports without an in-sample target.
  The existing graph already has 59 of the 158 calls. An earlier object-method
  experiment with the same tsrs compiler raised graph matches from 370 to 392.
  A missing caller identity can hide a correct compiler target.
- **Dart.** The server finds 120 receiver calls, ten same-module calls, nine
  cross-module calls and two nested targets. The current collector does not
  publish call endpoints. The server also returns references across declarations,
  for example `addFlag` in `lib/command_runner.dart:92`. Keep alternatives distinct.

## Cost and reproducibility

Use one server per input on an Apple M5 Pro, macOS 27.2. Times are seconds from
process launch through the first reference response and through all sampled
reference responses. They exclude import probes. Input order is the order in
the first table for each language. These observations include workspace loading,
shared machine load and filesystem caches. They are not isolated compiler times
or a performance acceptance test.

| Resolver | First / all, first input | First / all, second input | Local footprint and delivery |
| --- | ---: | ---: | --- |
| ty | 0.13 / 3.22 | 0.25 / 5.60 | MIT; 29.5 MiB executable; no Python or Node worker |
| Pyright | 1.88 / 5.27 | 1.93 / 28.35 | MIT; about 29 MiB plus Node (138 MiB here) |
| Jedi | 0.92 / 24.64 | 1.02 / 37.07 | MIT; about 4.4 MiB with Parso 0.8.8 plus a compatible interpreter |
| rust-analyzer | 32.45 / 133.02 | 52.42 / 161.93 | MIT or Apache-2.0; 34 MiB server plus toolchain and crate sources |
| tsserver | 0.63 / 1.50 | 1.67 / 3.22 | Apache-2.0; TypeScript 22.5 MiB, LSP bridge 2.2 MiB, Node and dependencies |
| tsgo | 0.045 / 0.14 | 0.13 / 0.24 | Apache-2.0; 22.6 MiB Go executable plus libraries |
| Dart | 1.03 / 2.69 | — | BSD-3-Clause SDK; about 586 MiB locally, including a 25 MiB AOT server snapshot |

Jedi starts the timer before import and project creation in the same Python
process. The second input reuses the imported package. The other rows use fresh
servers. With ty, a second pair of processes returned identical normalized
reference and import sets for all 200 declarations and 583 probes. The other
pair took 0.62 and 0.15 seconds to the first response. Two runs do not establish
determinism across platforms.

The existing release Core is 23.3 MiB **in total** on this Mac. tsrs adds no
server launch. rustc has a separate toolchain and build cost only when requested
and permitted. Neither the isolated tsrs cost nor a build-enabled rustc time
was measured. Server sizes are not estimates of linked Rust code or wheel deltas.

The [wheel matrix](../../../.github/workflows/native-wheels.yml) covers manylinux
x86-64 and arm64, musllinux x86-64, macOS x86-64 and arm64, and Windows x86-64.
Each bundled binary needs a pinned digest, license notices, compatible platform
floors and an offline installed-wheel check on all six. An external installation
moves that dependency to the operator. Missing tools must leave an explicit gap.
No new wheel was built for this evaluation.

### Binding and deletion boundaries

**Python.** [ty 1.5.0](https://github.com/astral-sh/ty/releases/tag/1.5.0)
publishes all six target families. Archives span 14.2–16.8 MiB. Its Ruff revision
`650cd513d4cb` exposes [references, definitions and call hierarchy](https://github.com/astral-sh/ruff/blob/650cd513d4cb3f50c2694b68a895e2a5e86854f1/crates/ty_ide/src/lib.rs).
But [ty_ide](https://github.com/astral-sh/ruff/blob/650cd513d4cb3f50c2694b68a895e2a5e86854f1/crates/ty_ide/Cargo.toml)
is `0.0.0`, `publish = false`. [ty_python_semantic 0.0.24](https://crates.io/crates/ty_python_semantic/0.0.24)
is an internal crate, not the IDE API. That revision uses Ruff AST 0.0.24;
ArchKeel pins 0.0.21. A Rust binding needs a pinned workspace revision and
compatible AST types. It is not a free extension of our parser.

For offline tests use `ty server`, `pyright-langserver --stdio` or a Python
worker with [Jedi](https://jedi.readthedocs.io/en/latest/docs/api.html)
`get_references` and `goto(follow_imports=True)`. Pin interpreter, platform,
source roots, stubs, configuration and package tree. Disable unsafe extension
loading. Preinstall Pyright and Node. Do not download tools during a scan.
All three can return no locations or several. Neither result proves absence.
ty selected Python 3.10 for HTTPX and 3.11 for ArchKeel on Darwin. It reported
`Unknown` for `enum.property` in the 3.10 stubs. The logs do not establish
whether this affected recall. ty and Pyright agreed on all 583 import probes.

The Python replacement scope includes target selection in `survey/call_navigation.rs` (deleted, see AD-4408),
its private `navigation_exports.rs`, the classification that ty replaces in
`survey/call_count.rs` and duplicate import indexes. A complete replacement must supply
import, star-export and construction witnesses, not only destination files.
Keep site collection, dead-site checks, evidence IDs and candidate admission.
Current [navigation facts](../../../src/engine/facts/src/nested_navigation.rs)
distinguish a checked in-process witness from unverified input.

Counterexample: a forward ty definition query uniquely matched 327/335 calls.
It found the renamed `run_contract` missed by reverse search. Three uses of
`contract_definitions` returned both the declaration and a `functools` stub.
Do not take the first target. Do not union two query results into proof.

**Alias proof is a different question.** Both ty and Pyright flagged `X | Missing`
and `X | X.Missing` in a small check. Neither flagged `tuple[Opaque, ...]`
with `from typing import Any as Opaque` or an alias of it. A valid typing
expression does not supply the proof required by
[AD-2714](ad-2714-prove-python-alias-operands-after-indexing.md).
Keep `declared/values.rs::classify_aliases`, `operands.rs`, `standard.rs`
and the checks for cycles, operand roles and opaque bindings frozen.
The four merged diffs (#2834, #2838, #2847, #2851) total 1,662 insertions
and 656 deletions, including tests and docs. These are not removable line counts.
The [open #2851 review](https://github.com/rapiddweller/archkeel/pull/2851#discussion_r4962463452)
reports a possible false PASS through a shared implementation class. This
evaluation did not reproduce that report or establish a false PASS in each PR.

**Rust.** `rust/src/type_reach.rs` validates the compiler, driver, target,
configuration and lock evidence. `call_sources.rs` binds compiler calls by
location and preserves uncovered written sites. Keep `scan_calls.rs`, the
written import inventory and compiler admission. A no-build location at
`fd/src/main.rs:112` has the reason `no unique compiler call evidence`.
It is not a proven edge to `construct_config` at line 252.

[ra_ap_ide 0.0.372](https://docs.rs/ra_ap_ide/0.0.372/ra_ap_ide/struct.Analysis.html)
offers `find_all_refs`, `goto_definition` and incoming and outgoing calls.
Pin the matching workspace, VFS and project-model crates together. The library
was inspected, not linked or timed. The measured LSP process used offline Cargo,
disabled build scripts, procedural macros and checks on save, and waited for
quiescence. It can still invoke Cargo for metadata. It is **not** an authorized
no-build path under [AD-1130](ad-1130-the-operator-allows-the-build-of-a-scanned-repository.md).
An offline binding needs an admitted crate graph, sysroot, sources, features,
target and configuration. Missing generated code or macro expansion limits
coverage. Empty, multiple or cancelled results do not replace compiler facts.

**TypeScript.** Keep [AD-3632](ad-3632-embed-the-typescript-compiler.md).
The ten direct tsrs crates are pinned to `7.1.0-rc.4` (Apache-2.0).
`compiler/declarations/calls.rs` uses the resolved signature and symbol.
`admission.rs` checks the caller span and records a missing unique target.
Keep `compiler/imports` for written routes, assets and evidence. No second
compiler should retry a failed project. A reference result cannot replace
the source inventory or preserve the caller identity by itself.

For offline tests pin the compiler, libraries, dependencies and project files.
Disable project plugins and automatic type acquisition. Open the full source
set before querying. Opening files only as queried gave tsserver 392/469 calls
instead of 469/469. The same binary can answer differently as the project loads.
The [native preview](https://www.npmjs.com/package/@typescript/native-preview/v/7.0.0-dev.20260707.2)
ran directly over LSP. Both servers can return no result, several declarations
or a wider interface family. Neither removes the existing host and checks.

**Dart.** Use the [SDK language server](https://github.com/dart-lang/sdk/tree/main/pkg/analysis_server)
offline with a pinned SDK, package configuration, source tree and analysis
options. Pin generated inputs. Do not run package resolution during a scan.
Use references and definition locations, including directive URIs. Absent or
competing locations require a gap. Keep `directives.rs`, `import_survey/parts.rs`
and the conditional import inventory. The [Dart contract](../../../src/engine/collection/collectors/dart/.archkeel.json)
at the measured revision does not grant call publication. Implement the decision
through explicit contract permissions before publishing the new facts.

## Acceptance boundary

Measure overlap before removing any existing evidence path. A producer can add
navigation evidence without replacing the proof behind an existing edge.
Do not implement language semantics again to remove an unresolved observation.

1. Keep one producer per question inside the language collector. Preserve the
   source digest, tool and configuration identity, spans, alternatives and causes.
2. Admit only facts with a supported witness. Keep unlinked sites visible.
   Missing inputs, timeouts, partial results and stale snapshots leave gaps.
3. Keep navigation separate from binding decisions. Model derives relationships.
   Eval alone decides. Removing evidence must never strengthen a result.
4. Require the same site sets on repeated offline runs, no lost class or false
   link, the alias counterexamples, six wheel checks and measured startup cost.
   Require a separate owner decision for new permissions or fact kinds.
