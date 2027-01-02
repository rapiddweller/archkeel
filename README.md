<h1><img src="docs/assets/archkeel-mark.svg" alt="" height="28" align="absmiddle"> ArchKeel</h1>

[![CI](https://github.com/rapiddweller/archkeel/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/rapiddweller/archkeel/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[![Release](https://img.shields.io/github/v/release/rapiddweller/archkeel)](https://github.com/rapiddweller/archkeel/releases)
[![Python](https://img.shields.io/python/required-version-toml?tomlFilePath=https%3A%2F%2Fraw.githubusercontent.com%2Frapiddweller%2Farchkeel%2Fmain%2Fpyproject.toml)](https://github.com/rapiddweller/archkeel/blob/main/pyproject.toml)
[![License](https://img.shields.io/github/license/rapiddweller/archkeel)](https://github.com/rapiddweller/archkeel/blob/main/LICENSE)

**Architecture checks for coding agents.** An architecture contract names owners, boundaries and
interfaces. ArchKeel checks the code against that contract. It shows which line crosses a boundary,
which permission is missing and where the evidence stops.

You can explore the code before you write a contract. Start with the
[product questions](PRODUCT.md) or trace [how evidence reaches a verdict](ARCHITECTURE.md).

**Measure deeply. Govern structurally.** A ship has a general arrangement plan. The engine room can
replace a pump behind the same connections without a new plan. A new pipe through a watertight
bulkhead needs a review, even if the pump works. ArchKeel applies that rule to software:

| Ship | ArchKeel |
| --- | --- |
| General arrangement plan | The contract: components, `responsibilities`, `provides`, `requires` |
| The ship as built | Source code. Collectors read it, and Model derives the relationships. |
| Survey record and inaccessible areas | Evidence: source sites and coverage gaps |
| Inspection decision | Eval decides PASS, CONDITIONAL PASS, FAIL or UNKNOWN. |

<a href="https://archkeel.com/studio/"><img src="docs/assets/archkeel-vessel.webp" alt="A cutaway of a container ship shows orange dependency paths connecting containers on deck to software modules inside the hull." width="100%"></a>

Follow one connection from the [ship’s plan to the code](docs/architecture/boundaries-interfaces-evidence.md).

**[Open the live Studio demo](https://archkeel.com/studio/)** · [Install](#install) · [Example](#httpx-example) · [What an agent can ask](#what-an-agent-can-ask) · [Comparison](#comparison) · [Docs](#documentation)

## Install

Run this in your own Git repository with [uv](https://docs.astral.sh/uv/) and Python 3.11+.
It opens Studio locally with the [prebuilt main wheel](https://github.com/rapiddweller/archkeel/releases/tag/main-build).
No ArchKeel checkout, Rust compiler or Node.js build is needed.

```sh
uvx --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel>=5.0.0.dev0' studio
```

With no contract, Studio opens Discovery. Pick a dependency and follow it to the source.
Discovery gives no verdict. Stop Studio with Ctrl+C.

For repeated use, install the CLI in an isolated tool environment:

```sh
uv tool install --no-build-package archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel>=5.0.0.dev0'
archkeel --version
```

Without uv, use a virtual environment and run `python -m pip install --only-binary=archkeel --find-links https://github.com/rapiddweller/archkeel/releases/expanded_assets/main-build 'archkeel>=5.0.0.dev0'`.
Each successful main build targets Linux x86_64 (manylinux) and Apple silicon.
Check the published assets for your platform. On Windows, use WSL with a supported Linux wheel.
This is a development build. Pin the version you evaluate before adopting it in CI.

<a id="30-second-example"></a>

## HTTPX example

After installation, draft and check a contract in a fresh copy of [HTTPX](https://github.com/encode/httpx).
Use the same revision as the example so a change upstream cannot alter the input.

```sh
git clone https://github.com/encode/httpx
cd httpx
git checkout --detach e347fb5e93b91f7cf63a575f595f33db8d90fe20
archkeel init
archkeel validate --summary
```

On HTTPX `e347fb5e9`, `init` writes the Python setting in `archkeel.toml` from the project manifest.
Keep the generated setting. The development wheel reports this result (shortened):

```text
validate: UNKNOWN -> exit 3
ArchKeel verification: [UNKNOWN]
…
Findings (proven violations): 0
```

The check completed. It found no proven violation, but evidence is missing.
Inspect the coverage gaps in the summary or open `archkeel studio` in the same directory.
Exit 3 means UNKNOWN. Exit 2 means the command could not complete.

### Check your own repository

Start in a committed project without an existing contract. Run `archkeel studio` to explore
a single supported project. If detection is ambiguous, select the project root or supply
`archkeel.toml`. Run `archkeel init` to draft the contract, then `archkeel validate --summary`.
Review responsibilities and permitted dependencies before relying on the result in CI.
See the [onboarding guide](docs/onboarding.md) for a first decision.

## What an agent can ask

Run the MCP server over standard input and output from the project root:

```sh
archkeel mcp --root . --code   # code queries, no contract
archkeel mcp --root .          # code queries and the contract of ./archkeel.toml
```

For a contract tree with several parts, add `--system --config <part>/archkeel.toml`.
ArchKeel checks itself with `archkeel mcp --root . --system --config src/archkeel/archkeel.toml`.

Call `session_info` first. It reports the repository, the session mode and `available_tools`.
[Wait for the first snapshot](docs/explorer.md#wait-for-the-first-snapshot) before you query.

| Ask the agent | MCP tools |
| --- | --- |
| Where is this function defined? | `code_search` finds indexed symbols. `search_code` finds text in project files. |
| Who calls it? | Pass the definition ID and snapshot from `code_search(answer="complete")` to `call_paths`. If calls are unlinked, use `code_search(text="name", scope="calls")` to inspect written calls. A name match does not prove the target. |
| Which modules does this module import? | `query_graph` with an `IMPORTS` pattern. `get_graph_schema` lists the patterns. |
| Which callers and tests does this change affect? | `change_impact` compares static paths on both sides of a Git change. |
| Did the index include this directory? | `check_index_coverage` reports exclusions and missing evidence for each file. |
| Does the contract permit this dependency? | `relationship_review` shows the grant, the observed sites, findings and gaps. `contract_read` shows the contract. |
| Which rules are undecided, and why? | `unknowns` and `verification` |
| Where should I start a review? | `engineering_review` with `view="findings"` or `view="catalog"`. [Reuse the Studio snapshot](docs/explorer.md#review-an-engineering-principle) to reproduce a selection. |

A pinned Studio snapshot supports `search` and `source`, but not `code_search` or `call_paths`.

**Live Studio sync:** Open **Design** on the same worktree and enable automatic refresh.
An agent can use `contract_edit` with the current revision to write a draft. It cannot authorize the change.
Review the edits in Studio. Call `rescan` in the live MCP session to verify the new revision.

See [MCP setup](docs/explorer.md#connect-an-agent) and [compiler requirements](docs/explorer.md#compiler-requirements).

## Comparison
<!-- Refresh with python3 tools/readme_comparison.py -->

Installed wheel `132e0c104` on macOS 27.2 arm64, 2026-12-19. Medians of five runs. Each cold start used an empty store.
The clock starts when the process starts. It excludes installation and builds.

| Verification and navigation | Validate | Base ready | First code search | Restart to first answer | Warm findings | Warm code search | Base / total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ArchKeel `ac8836bdc` | 5.17 s | 7.83 s | 17.90 s | 1.67 s | 6.8 ms | 44.6 ms | 156.22 / 306.61 MB |
| HTTPX `e347fb5e9` | 0.25 s | 1.03 s | 1.87 s | 0.81 s | 2.5 ms | 4.5 ms | 4.72 / 15.93 MB |

Validation ran separately with project builds disabled. The two test revisions returned
FAIL for ArchKeel and UNKNOWN for the HTTPX draft.
The HTTPX code-only run in the full comparison starts without the draft.
Total includes all Explorer stores after the first search. A restart can reuse matching snapshots. A [contract change](ARCHITECTURE.md#the-137-line-counterexample) can trigger collection.

We checked known callers of one function in each of seven projects. The timing columns
below use `locate_core` in ArchKeel. The tools index different scopes.

| MCP server | Callers found in the sample | First answer | Restart | Warm search |
| --- | ---: | ---: | ---: | ---: |
| ArchKeel | 43/43 | 17.90 s | 1.67 s | 44.6 ms |
| [Serena](https://github.com/oraios/serena) 2.1.0 | 43/43 | 2.12 s | 0.92 s | 105.0 ms |
| [Codebase Memory MCP](https://github.com/DeusData/codebase-memory-mcp) 0.12.1 | 40/43 | 3.99 s | 0.16 s | 12.9 ms |

The sample measures caller recall for seven functions. Project-wide coverage is unknown.
ArchKeel reports UNKNOWN if missing evidence can change a rule outcome and no violation is proven for that rule.
See the [seven projects and method](docs/comparison.md) and [commands and data](docs/comparison.json).

## How ArchKeel verifies architecture

An architecture contract states which component owns each module, what it publishes and who may use it.
Permission to use a component does not grant access to its internals.

### Boundaries, interfaces and evidence

The provider publishes a named interface. A consumer selects it in `requires.through`.
Select `interface.operation` to limit the dependency to one operation. Passing a value
does not grant access to its fields. A private refactoring that preserves the interface
and all other commitments needs no contract change.

Use the same evidence for three questions:

- **Enforcement:** Does the dependency cross a boundary without permission?
- **Architecture intelligence:** Which consumers depend on this interface?
- **Engineering quality:** Which implementation choices deserve inspection?

New contracts created with `init_contract` use `contract_mode: structural`. The five automatic
Python construct checks produce observations with coverage. Explicit rules remain binding.
Existing contracts without a mode keep their previous checks.

### Doors and windows

| What the scan finds | Example | What to check |
| --- | --- | --- |
| **Door** — a written dependency | `from store import save` | May this component import `save` from `store`? |
| **Window** — a runtime choice the scan cannot bound | A plugin loader takes a name from user input. | Can you make the target explicit, or does this site need approval? |
| **Evidence gap** | The scan cannot read a required file. | Restore coverage before you rely on the result. |

An unapproved window fails `WINDOWS-ACCEPTED`. Replace the runtime choice with a written dependency
or obtain approval for the specific operation. A verified approval names the premise the result depends on.
It cannot cancel another violation or fill an evidence gap.

<details>
<summary>How to review a window on GitHub</summary>

1. Add a `window_patterns` entry for one operation or [one complete class of receiver writes](docs/rules.md#window-patterns).
   Record the witnesses, rationale, premise ID, author and reviewer roles, and reviewer login.
2. Check out the exact pull request head. Use a clean worktree with a GitHub `origin`.
3. Sign in to the GitHub CLI. Set `ARCHKEEL_GITHUB_PR` to the pull request number.
4. Include one `ArchKeel-Window: <entry_digest>` line per decision in the submitted review.
5. Run `archkeel validate --json` and check the premise ID. Check it again after integration.

**Independent review** is the default. GitHub must report approval for a protected pull request.
An eligible reviewer other than the author must approve the exact head.

**Owner review** applies to a single part. Set `ARCHKEEL_GITHUB_GOVERNANCE=owner` in the trusted
scan or MCP environment. The repository owner or an active organization owner submits a **Comment** review.
The owner can be the author. Organization membership requires read access.
The latest submitted owner review replaces that owner's earlier decision.

Submit a new review instead of editing the old one. An issue comment does not count.
A changed operation or contract entry needs a fresh decision.
Use the same environment for MCP and run `rescan` after review.

</details>

See the [contract rules](docs/rules.md) and the [doors and windows decision](docs/architecture/decisions/ad-2260-doors-and-windows-the-one-model.md).

### What do the four verdicts mean?

Only `eval` in the native Rust core decides the verdict. The CLI, Studio and coding agents report it.
When rules disagree, the first applicable row wins.

| Verdict | Meaning | CLI exit |
| --- | --- | ---: |
| `FAIL` | At least one rule has a proven violation. | 1 |
| `UNKNOWN` | Evidence or coverage is missing for at least one decision. | 3 |
| `CONDITIONAL PASS` | All rules pass, but at least one depends on an approved premise. | 0 |
| `PASS` | All rules pass in the checked scope without an approved premise. | 0 |

Exit code 2 means the command could not complete or deliver its result.
Use `archkeel validate --json` to distinguish the two verdicts that exit with 0.

## ArchKeel Studio

<a href="https://archkeel.com/studio/"><img src="docs/assets/atlas-saleor-strata.png" alt="ArchKeel Atlas shows imports across Saleor’s API, Platform, Integrations and Commerce layers." width="100%"></a>

[Explore Saleor in Studio](https://archkeel.com/studio/) · Rotate the four layers in **Strata** or [inspect imports in **Currents**](https://archkeel.com/studio/#currents). The demo uses a read-only snapshot with partial coverage.

Studio reads a local SQLite snapshot for source evidence and verification results.
**Design** reads the live contract so you can review changes before the next scan.

| View | Question it answers |
| --- | --- |
| **Explore** | Which components depend on this one? Select a relation to inspect its evidence. |
| **Explore → Review** | Start with hotspots by file, module, API or directed pair. Check Q01–Q24, compare definitions and inspect the evidence. |
| **Design** | Which interfaces and dependencies does the contract allow? |
| **Scenarios** | Which steps in a proposed call path have source evidence? |
| **Atlas → Import Currents** | Which components send or receive the most imports? |
| **Atlas → Code Skyline** | Which large files have runtime windows or evidence gaps? |
| **Atlas → Code Fingerprint** | How are modules, windows and gaps distributed across owners? |
| **Atlas → Architectural Strata** | Which imports connect decks? Drag to orbit, scroll to zoom and select a module to inspect it. |

### Play a scenario and inspect the evidence

In **Scenarios**, open **archkeel report — Write an HTML report** (`report-html.story.json`).
Select **Play story**, or select **Full path** and go to step 6 with **Evidence** open.

<img src="docs/assets/studio-story.png" alt="Studio resolves the Python call to exchange at step 5. Step 6 is Unknown because the snapshot does not record the subprocess boundary to Rust main." width="100%">

The Python call to `exchange` resolves. The snapshot also contains the definition of Rust `main`.
That does not prove that the Python process started it. Studio marks the transition **Unknown**
and shows the author's explanation separately.

## Engineering stories

We use ArchKeel to review changes by coding agents in DATAMIMIC, another project we develop.
These first-hand reports describe earlier ArchKeel versions and what still needed human review.

- [What ArchKeel caught in our DATAMIMIC EE refactoring](https://dev.to/ake2l/what-archkeel-caught-in-our-datamimic-ee-refactoring-3i7h) — Three interface violations survived passing tests.
- [Three weeks of agentic refactoring](https://dev.to/ake2l/three-weeks-of-agentic-refactoring-could-we-trust-the-result-586j) — Four imports bypassed a public API. We also had to discard invalid replay results.
- [A 121-file refactoring experiment](https://dev.to/ake2l/archkeel-after-a-121-file-refactoring-experiment-5bb9) — The violation count reached zero, but review still found a public API regression.
- [Tests green, architecture worse](https://dev.to/ake2l/tests-green-architecture-worse-a-deterministic-gate-for-coding-agents-4jhi) — A small dispatch change made two previously resolved calls harder to trace.

## Develop ArchKeel

Use a Git checkout of `main`, Python 3.11+,
[uv](https://docs.astral.sh/uv/), Make, Rust with Cargo, Node.js and npm.
Node.js builds the Studio UI. The installed analyzer does not need it.

```bash
make core
make studio-ui-generate
uv sync --locked
source .venv/bin/activate
archkeel studio --system --config src/archkeel/archkeel.toml
```

Keep the terminal open. In **Explore**, select **Atlas → Currents**.
Select `workspace` on the ring to inspect its inbound and outbound imports.

Stop Studio with Ctrl+C. Run the same system check in the terminal:

```sh
archkeel validate --system --config src/archkeel/archkeel.toml --summary
```

`--config` selects one part. `--system` includes the other parts of the contract tree.
At commit `a25b4ef24`, this check returned `FAIL` with 248 violations. Exit code 1 means the check found violations.
To build a platform wheel from a checkout, run `make build` in the ArchKeel repository.
The wheel in `dist/` includes the native core and Studio.

## FAQ

### How is ArchKeel different from linters or graph RAG tools?

A linter can flag a code pattern. Graph-based retrieval (Graph RAG) can find related code for a model.
ArchKeel checks whether a dependency is allowed by a specific contract and returns a verdict for CI.
An agent can explain the evidence. No language model decides the verdict.

### What languages are supported?

<!-- tiers:start -->
ArchKeel collects source evidence for Rust, TypeScript, Python and Dart.
Rule coverage depends on the language and the available evidence.
Python and Dart support import and interface boundary checks.
Python also checks direct function calls for `call_owner`.
Dart checks cycles when the package map is complete.
Unsupported or unproved cases remain UNKNOWN.
Python and Dart can check named imports against a declared `interface_boundary`.
<!-- tiers:end -->

The [Rust engine](docs/architecture/native.md) collects evidence through the registered language collectors.
Admission validates each collector reply before Model uses its facts. See [known limits](docs/known-limits.md).

### What does UNKNOWN mean?

ArchKeel lacks evidence for a decision. For example, an empty caller list cannot establish that
there are no callers if the index excluded a package. Check coverage and any remaining result pages.

### Does TypeScript analysis need Node.js?

No. ArchKeel embeds a TypeScript compiler written in Rust. Analysis needs neither Node.js nor a local
TypeScript installation. Supply a valid `tsconfig.json`. Missing project dependencies can leave calls unresolved.

## Documentation

[CLI reference](docs/reference.md) · [Studio and MCP](docs/explorer.md) · [Contract rules](docs/rules.md) · [Onboarding](docs/onboarding.md) · [Known limits](docs/known-limits.md) · [Comparison](docs/comparison.md) · [Migrate from 4.x](docs/migration-4-to-5.md) · [Contributing](https://github.com/rapiddweller/archkeel/blob/main/CONTRIBUTING.md)

## Sponsors

<a href="https://macroscope.com/"><img src="docs/assets/sponsor-macroscope.jpg" alt="Sponsored by Macroscope" width="300"></a>

## License

[MIT](https://github.com/rapiddweller/archkeel/blob/main/LICENSE) © 2026 Rapiddweller Asia Co., Ltd. Maintained by [Alexander Kell](https://github.com/ake2l).

<!-- mcp-name: io.github.rapiddweller/archkeel -->
